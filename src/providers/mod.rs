mod azure;
mod baidu;
mod chat;
mod deepl;
mod google;
use crate::{Result, http, settings::*, translator::*};
use reqwest::RequestBuilder;
use serde_json::Value;

pub fn build(p: &Profile, r: &Request, key: &str) -> Result<reqwest::Request> {
    p.validate()?;
    crate::query::check_text(&r.text)?;
    if key.trim().is_empty() && !(p.kind == Kind::Chat && loopback(&p.endpoint()?)) {
        return Err("请填写密钥");
    }
    if r.action != Action::Translate && p.kind != Kind::Chat {
        return Err("讲解需要 Chat 服务");
    }
    let post = http::client()?.post(p.endpoint()?);
    let en = r.direction == Direction::EnZh;
    let builder = match p.kind {
        Kind::Azure => azure::build(post, p, key, &r.text, en),
        Kind::Baidu => baidu::build(post, p, key, &r.text, en),
        Kind::Google => google::build(post, key, &r.text, en),
        Kind::DeepL => deepl::build(post, key, &r.text, en),
        Kind::Chat => chat::build(post, p, key, r)?,
    };
    builder
        .build()
        .map_err(|_| "请求配置无效，请检查密钥和地址")
}
pub fn parse(kind: Kind, v: &Value) -> Result<String> {
    if !v["error"].is_null() {
        return Err(http::status(
            v["error"]["code"].as_u64().unwrap_or(400) as u16
        ));
    }
    let text = match kind {
        Kind::Baidu => return baidu::parse(v),
        Kind::Google => &v["data"]["translations"][0]["translatedText"],
        Kind::DeepL => &v["translations"][0]["text"],
        Kind::Azure => &v[0]["translations"][0]["text"],
        Kind::Chat => {
            let choice = &v["choices"][0];
            if choice["finish_reason"]
                .as_str()
                .is_some_and(|r| r != "stop")
            {
                return Err("回答未完整结束");
            }
            &choice["message"]["content"]
        }
    };
    text.as_str()
        .filter(|s| !s.trim().is_empty())
        .map(str::to_string)
        .ok_or("未收到有效译文")
}
