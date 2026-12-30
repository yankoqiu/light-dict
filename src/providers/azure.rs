use super::*;
pub fn build(post: RequestBuilder, p: &Profile, key: &str, text: &str, en: bool) -> RequestBuilder {
    let (from, to) = if en {
        ("en", "zh-Hans")
    } else {
        ("zh-Hans", "en")
    };
    let mut req = post
        .query(&[("api-version", "3.0"), ("from", from), ("to", to)])
        .header("Ocp-Apim-Subscription-Key", key);
    if !p.app_id.is_empty() {
        req = req.header("Ocp-Apim-Subscription-Region", &p.app_id);
    }
    req.json(&[serde_json::json!({"Text":text})])
}
