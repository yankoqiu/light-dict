use super::*;
pub fn build(post: RequestBuilder, p: &Profile, key: &str, text: &str, en: bool) -> RequestBuilder {
    let (from, to) = if en { ("en", "zh") } else { ("zh", "en") };
    let salt = uuid::Uuid::new_v4().as_u128().to_string();
    let sign = format!(
        "{:x}",
        md5::compute(format!("{}{text}{salt}{key}", p.app_id))
    );
    post.form(&[
        ("q", text),
        ("from", from),
        ("to", to),
        ("appid", &p.app_id),
        ("salt", &salt),
        ("sign", &sign),
    ])
}
pub fn parse(v: &Value) -> Result<String> {
    if !v["error_code"].is_null() {
        return Err(match v["error_code"].to_string().trim_matches('"') {
            "52003" | "54001" => "请检查 APP ID 和密钥",
            "54003" | "54005" => "请求过于频繁",
            "54004" => "账户余额不足",
            "58000" | "58002" => "服务未授权",
            _ => "百度翻译调用失败",
        });
    }
    let lines = v["trans_result"]
        .as_array()
        .ok_or("返回格式错误")?
        .iter()
        .map(|row| row["dst"].as_str().ok_or("缺少译文"))
        .collect::<Result<Vec<_>>>()?
        .join("\n");
    if lines.trim().is_empty() {
        return Err("未收到有效译文");
    }
    Ok(lines)
}
