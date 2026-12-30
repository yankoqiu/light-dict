use super::*;
pub fn build(post: RequestBuilder, key: &str, text: &str, en: bool) -> RequestBuilder {
    let (source, target) = if en {
        ("EN", "ZH-HANS")
    } else {
        ("ZH", "EN-US")
    };
    post.header("Authorization", format!("DeepL-Auth-Key {key}"))
        .json(&serde_json::json!({"text":[text],"source_lang":source,"target_lang":target}))
}
