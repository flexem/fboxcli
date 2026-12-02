use clap::Subcommand;
use anyhow::{Context, Result};
use std::{fs::File, io::Write, path::PathBuf};
use crate::api::FBoxClient;
use crate::models::box_model::*;
use crate::models::enums::BoxConnectionState;
use crate::output::{OutputFormat, print_list, print_single, print_success};
use crate::t;

fn non_empty_box_no(value: &str) -> Result<String, String> {
    let value = value.trim();
    if value.is_empty() {
        return Err(t!("FBox serial number cannot be empty", "设备序列号不能为空"));
    }
    Ok(value.to_string())
}

#[derive(Subcommand)]
pub enum BoxCmd {
    /// List FBox devices
    List {
        /// Show all devices (default: online only)
        #[arg(short, long)]
        all: bool,
    },
    /// Get FBox by serial number
    Get {
        /// FBox serial number
        box_no: String,
    },
    /// Add a new FBox
    Add {
        /// FBox serial number
        box_no: String,
        /// FBox password
        password: String,
        /// Alias name
        #[arg(long)]
        alias: Option<String>,
        /// Group name
        #[arg(long)]
        group: Option<String>,
    },
    /// Rename an FBox
    Rename {
        /// FBox ID
        box_id: i64,
        /// New alias
        alias: String,
    },
    /// Delete an FBox
    Delete {
        /// FBox ID
        box_id: i64,
    },
    /// Get FBox detailed info
    Info {
        /// FBox ID
        box_id: i64,
    },
    /// Read an online FBox's detailed diagnostic log
    DiagnosticLog {
        /// FBox ID (provide either BOX_ID or --box-no)
        #[arg(required_unless_present = "box_no", conflicts_with = "box_no")]
        box_id: Option<i64>,
        /// FBox serial number (provide either --box-no or BOX_ID)
        #[arg(
            long,
            value_name = "BOX_NO",
            value_parser = non_empty_box_no,
            required_unless_present = "box_id",
            conflicts_with = "box_id"
        )]
        box_no: Option<String>,
        /// Diagnostic log type
        #[arg(long, value_enum, default_value = "vpn")]
        log_type: DiagnosticLogType,
        /// Save raw log bytes to a new file
        #[arg(long, value_name = "PATH")]
        output: Option<PathBuf>,
    },
    /// Set FBox memo/note
    Memo {
        /// FBox ID
        box_id: i64,
        /// Memo content
        content: String,
    },
}

pub async fn handle(cmd: BoxCmd, client: &mut FBoxClient, format: OutputFormat) -> Result<()> {
    match cmd {
        BoxCmd::List { all } => {
            let groups = crate::api::box_api::list_grouped(client).await?;
            match format {
                OutputFormat::Json => {
                    if all {
                        crate::output::print_json(&groups)?;
                    } else {
                        let filtered: Vec<&BoxReg> = groups.iter()
                            .flat_map(|g| g.box_regs.iter())
                            .filter(|b| b.conn_state == Some(BoxConnectionState::Connected))
                            .collect();
                        crate::output::print_json(&filtered)?;
                    }
                }
                OutputFormat::Table => {
                    let mut all_boxes: Vec<BoxReg> = Vec::new();
                    for g in &groups {
                        let gname = g.name.as_deref();
                        for b in &g.box_regs {
                            if !all && b.conn_state != Some(BoxConnectionState::Connected) {
                                continue;
                            }
                            let mut b = b.clone();
                            b.group_name = gname.map(|s| s.to_string());
                            all_boxes.push(b);
                        }
                    }
                    print_list(&all_boxes, format)?;
                }
            }
        }
        BoxCmd::Get { box_no } => {
            let reg = crate::api::box_api::get_by_box_no(client, &box_no).await?;
            print_single(&reg, format)?;
        }
        BoxCmd::Add { box_no, password, alias, group } => {
            let req = AddBoxRequest {
                alias: alias.unwrap_or_else(|| box_no.clone()),
                box_no,
                box_password: password,
                group_id: None,
                group_name: group,
            };
            let result = crate::api::box_api::add_box(client, &req).await?;
            print_single(&result, format)?;
        }
        BoxCmd::Rename { box_id, alias } => {
            crate::api::box_api::rename_box(client, box_id, &alias).await?;
            print_success(&t!("Box renamed.", "FBox 已重命名。"), format)?;
        }
        BoxCmd::Delete { box_id } => {
            crate::api::box_api::delete_box(client, box_id).await?;
            print_success(&t!("Box deleted.", "FBox 已删除。"), format)?;
        }
        BoxCmd::Info { box_id } => {
            let info = crate::api::box_api::get_info(client, box_id).await?;
            print_single(&info, format)?;
        }
        BoxCmd::DiagnosticLog { box_id, box_no, log_type, output } => {
            let content = crate::api::box_api::get_diagnostic_log(client, box_id, box_no.as_deref(), log_type).await?;
            if let Some(path) = output {
                let mut file = File::create_new(&path).with_context(|| {
                    t!("Failed to create log file: {}", "创建日志文件失败: {}", path.display())
                })?;
                if let Err(error) = file.write_all(&content) {
                    drop(file);
                    let _ = std::fs::remove_file(&path);
                    return Err(error).with_context(|| {
                        t!("Failed to write log file: {}", "写入日志文件失败: {}", path.display())
                    });
                }
                if matches!(format, OutputFormat::Json) {
                    crate::output::print_json(&serde_json::json!({
                        "path": path.to_string_lossy(),
                        "bytesWritten": content.len(),
                    }))?;
                }
                return Ok(());
            }
            match format {
                OutputFormat::Json => {
                    let text = std::str::from_utf8(&content)
                        .context(t!("Invalid UTF-8 in diagnostic log", "诊断日志不是有效的 UTF-8"))?;
                    crate::output::print_json(&serde_json::json!({ "content": text }))?;
                }
                OutputFormat::Table => std::io::stdout().lock().write_all(&content)?,
            }
        }
        BoxCmd::Memo { box_id, content } => {
            crate::api::box_api::set_memo(client, box_id, &content).await?;
            print_success(&t!("Memo updated.", "备注已更新。"), format)?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use clap::Parser;

    use crate::cli::Cli;

    #[test]
    fn diagnostic_log_rejects_blank_serial_numbers() {
        for serial in ["", " ", "\t", "\u{3000}"] {
            assert!(Cli::try_parse_from(["fboxcli", "box", "diagnostic-log", "--box-no", serial]).is_err());
        }
    }

    #[test]
    fn diagnostic_log_requires_exactly_one_device_identifier() {
        assert!(Cli::try_parse_from(["fboxcli", "box", "diagnostic-log"]).is_err());
        assert!(Cli::try_parse_from([
            "fboxcli", "box", "diagnostic-log", "42", "--box-no", "FB-42",
        ])
        .is_err());
        assert!(Cli::try_parse_from(["fboxcli", "box", "diagnostic-log", "42"]).is_ok());
        assert!(Cli::try_parse_from([
            "fboxcli", "box", "diagnostic-log", "--box-no", "FB-42",
        ])
        .is_ok());
    }
}
