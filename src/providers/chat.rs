use super::*;
pub fn build(
    mut post: RequestBuilder,
    p: &Profile,
    key: &str,
    r: &Request,
) -> Result<RequestBuilder> {
    if !key.is_empty() {
        post = post.bearer_auth(key);
    }
    Ok(post.json(&serde_json::json!({"model":p.model,"messages":crate::prompts::messages(r)?,"stream":p.stream&&r.action==Action::Translate})))
}
