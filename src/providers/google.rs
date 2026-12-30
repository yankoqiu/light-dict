use super::*;
pub fn build(post: RequestBuilder, key: &str, text: &str, en: bool) -> RequestBuilder {
    let (source, target) = if en { ("en", "zh-CN") } else { ("zh-CN", "en") };
    post.header("X-Goog-Api-Key", key)
        .json(&serde_json::json!({"q":text,"source":source,"target":target,"format":"text"}))
}
