use anyhow::{bail, Context, Result};
use crate::api::{check_response, FBoxClient};
use crate::models::box_model::*;
use crate::t;

pub async fn list_grouped(client: &mut FBoxClient) -> Result<Vec<BoxGroupList>> {
    let resp = client.get("/api/client/v2/box/grouped?lite=true").await
        .context(t!("Failed to get FBox group list", "获取 FBox 分组列表失败"))?;
    let groups: Vec<BoxGroupList> = resp.json().await
        .context(t!("Failed to parse FBox group list response", "解析 FBox 分组列表响应失败"))?;
    Ok(groups)
}

pub async fn get_by_box_no(client: &mut FBoxClient, box_no: &str) -> Result<BoxReg> {
    let resp = client.get(&format!("/api/client/box/reg/boxno/{}", box_no)).await
        .context(t!("Failed to get FBox(BoxNo: {})", "获取 FBox(序列号: {}) 失败", box_no))?;
    let reg: BoxReg = resp.json().await
        .context(t!("Failed to parse FBox info response", "解析 FBox 信息响应失败"))?;
    Ok(reg)
}

pub async fn add_box(client: &mut FBoxClient, req: &AddBoxRequest) -> Result<serde_json::Value> {
    let resp = client.post_json("/api/client/box/reg", req).await
        .context(t!("Failed to add FBox", "添加 FBox 失败"))?;
    let val: serde_json::Value = resp.json().await
        .context(t!("Failed to parse add FBox response", "解析添加 FBox 响应失败"))?;
    Ok(val)
}

pub async fn rename_box(client: &mut FBoxClient, box_id: i64, alias: &str) -> Result<()> {
    let body = serde_json::json!({ "alias": alias });
    client.post_json(&format!("/api/client/v2/box/{}/alias", box_id), &body).await
        .context(t!("Failed to rename FBox(ID: {})", "重命名 FBox(ID: {}) 失败", box_id))?;
    Ok(())
}

pub async fn delete_box(client: &mut FBoxClient, box_id: i64) -> Result<()> {
    client.delete(&format!("/api/client/v2/box/{}", box_id)).await
        .context(t!("Failed to delete FBox(ID: {})", "删除 FBox(ID: {}) 失败", box_id))?;
    Ok(())
}

pub async fn get_info(client: &mut FBoxClient, box_id: i64) -> Result<BoxInfo> {
    let resp = client.get(&format!("/api/v2/box/{}/info", box_id)).await
        .context(t!("Failed to get FBox info(ID: {})", "获取 FBox(ID: {}) 详情失败", box_id))?;
    let info: BoxInfo = resp.json().await
        .context(t!("Failed to parse FBox info response", "解析 FBox 详情响应失败"))?;
    Ok(info)
}

pub async fn get_diagnostic_log(
    client: &mut FBoxClient,
    box_id: Option<i64>,
    box_no: Option<&str>,
    log_type: DiagnosticLogType,
) -> Result<Vec<u8>> {
    let path = match (box_id, box_no) {
        (Some(box_id), None) => format!("/api/v2/box/{box_id}/diagnostic/log"),
        (None, Some(_)) => "/api/v2/box/diagnostic/log".to_string(),
        _ => bail!("{}", t!("Provide either a box ID or serial number", "请提供设备 ID 或序列号，且只能提供一个")),
    };
    let mut request = client.request(reqwest::Method::GET, &path).await?;
    request = request.query(&[("logType", log_type as u8)]);
    if let Some(box_no) = box_no {
        request = request.query(&[("boxNo", box_no)]);
    }
    let response = check_response(request.send().await?)
        .await
        .context(match box_id {
            Some(id) => t!("Failed to get FBox diagnostic log (ID: {})", "获取 FBox(ID: {}) 诊断日志失败", id),
            None => t!("Failed to get FBox diagnostic log (serial: {})", "获取 FBox(序列号: {}) 诊断日志失败", box_no.unwrap_or_default()),
        })?;
    let media_type = response.headers()
        .get(reqwest::header::CONTENT_TYPE)
        .and_then(|value| value.to_str().ok())
        .and_then(|value| value.split(';').next());
    anyhow::ensure!(
        media_type.is_some_and(|value| value.trim().eq_ignore_ascii_case("text/plain")),
        "{}", t!("Expected a plain-text diagnostic log", "诊断日志接口未返回纯文本")
    );
    let content = response.bytes().await
        .context(t!("Failed to read FBox diagnostic log", "读取 FBox 诊断日志失败"))?;
    Ok(content.to_vec())
}

pub async fn set_memo(client: &mut FBoxClient, box_id: i64, content: &str) -> Result<()> {
    let body = serde_json::json!({ "content": content });
    client.post_json(&format!("/api/client/box/{}/memo", box_id), &body).await
        .context(t!("Failed to set FBox memo(ID: {})", "设置 FBox(ID: {}) 备注失败", box_id))?;
    Ok(())
}
