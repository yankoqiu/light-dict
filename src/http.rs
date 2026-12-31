use crate::{
    Result, budget::*, credentials::*, learning::Reply, providers, settings::*, stream::Sse,
    translator::*,
};
use reqwest::Client;
use std::{sync::OnceLock, time::Duration};
use tokio::{
    sync::watch,
    time::{Instant, timeout_at},
};
pub fn client() -> Result<&'static Client> {
    static CLIENT: OnceLock<Result<Client>> = OnceLock::new();
    CLIENT
        .get_or_init(|| {
            Client::builder()
                .connect_timeout(Duration::from_secs(5))
                .timeout(Duration::from_secs(90))
                .redirect(reqwest::redirect::Policy::none())
                .retry(reqwest::retry::never())
                .no_proxy()
                .build()
                .map_err(|_| "无法初始化 HTTPS")
        })
        .as_ref()
        .map_err(|e| *e)
}
pub fn status(code: u16) -> &'static str {
    match code {
        401 => "凭据无效，请检查密钥",
        403 => "服务未授权",
        402 | 456 => "余额或配额不足",
        429 => "请求过于频繁，请稍后重试",
        500..=599 => "服务暂时不可用",
        _ => "服务拒绝了请求，请核对配置",
    }
}
/// Only called by the explicit settings action. No chat text, translation
/// quota, or persistent credentials are written by discovery.
pub async fn list_models(
    p: &Profile,
    typed_key: &str,
    secrets: &impl Secrets,
    mut cancel: watch::Receiver<bool>,
) -> Result<Vec<String>> {
    if *cancel.borrow() {
        return Err("已取消");
    }
    let url = p.models_endpoint()?;
    let key = draft_key(p, typed_key, secrets)?;
    if key.is_empty() && !loopback(&url) {
        return Err("请先填写服务密钥");
    }
    let mut req = client()?.get(url).timeout(Duration::from_secs(12));
    if p.chat_preset() == chat::CLAUDE {
        // Claude's model list uses the native API even for compatible chat.
        req = req
            .header("x-api-key", key)
            .header("anthropic-version", "2023-06-01");
    } else if !key.is_empty() {
        req = req.bearer_auth(key);
    }
    let fetch = async {
        let mut response = req.send().await.map_err(network)?;
        if !response.status().is_success() {
            return Err(match response.status().as_u16() {
                404 | 405 | 501 => "服务不支持获取模型，请手动填写",
                code => status(code),
            });
        }
        let mut body = Vec::new();
        while let Some(chunk) = response.chunk().await.map_err(network)? {
            if body.len() + chunk.len() > 2 * 1024 * 1024 {
                return Err("模型列表过大，请手动填写");
            }
            body.extend_from_slice(&chunk);
        }
        model_ids(&body)
    };
    tokio::select! {
        biased;
        _ = cancel.changed() => Err("已取消"),
        result = fetch => result,
    }
}

fn model_ids(body: &[u8]) -> Result<Vec<String>> {
    const INVALID: &str = "无法解析模型列表，请手动填写";
    let response: serde_json::Value = serde_json::from_slice(body).map_err(|_| INVALID)?;
    let items = response["data"].as_array().ok_or(INVALID)?;
    let mut models: Vec<_> = items
        .iter()
        .filter_map(|item| item["id"].as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty() && s.len() <= 512 && !s.contains(char::is_control))
        .map(str::to_owned)
        .collect();
    models.sort_unstable();
    models.dedup();
    if models.is_empty() {
        return Err("没有可用模型，请检查服务或手动填写");
    }
    Ok(models)
}

pub async fn execute(
    p: &Profile,
    r: &Request,
    secrets: &impl Secrets,
    ledger: &Ledger,
    cancel: watch::Receiver<bool>,
    delta: impl Fn(String),
) -> Result<String> {
    execute_structured(p, r, secrets, ledger, cancel, delta)
        .await
        .map(Reply::into_text)
}

pub async fn execute_structured(
    p: &Profile,
    r: &Request,
    secrets: &impl Secrets,
    ledger: &Ledger,
    cancel: watch::Receiver<bool>,
    delta: impl Fn(String),
) -> Result<Reply> {
    if *cancel.borrow() {
        return Err("已取消");
    }
    let key = load_key(secrets, p)?;
    send(p, r, &key, ledger, cancel, delta).await
}

fn draft_key(p: &Profile, typed: &str, secrets: &impl Secrets) -> Result<String> {
    if typed.trim().is_empty() {
        load_key(secrets, p)
    } else {
        Ok(typed.trim().to_owned())
    }
}

/// Exercise the configured translation protocol without altering credentials
/// or sending any part of the user's current query.
pub async fn test_service(
    p: &Profile,
    typed_key: &str,
    secrets: &impl Secrets,
    ledger: &Ledger,
    cancel: watch::Receiver<bool>,
) -> Result<()> {
    if *cancel.borrow() {
        return Err("已取消");
    }
    let key = draft_key(p, typed_key, secrets)?;
    let request = Request::translation("Hello.".into(), Direction::EnZh);
    send(p, &request, &key, ledger, cancel, |_| {})
        .await
        .map(|_| ())
}

async fn send(
    p: &Profile,
    r: &Request,
    key: &str,
    ledger: &Ledger,
    mut cancel: watch::Receiver<bool>,
    delta: impl Fn(String),
) -> Result<Reply> {
    let req = providers::build(p, r, key)?;
    let streaming = p.kind == Kind::Chat && p.stream && r.action == Action::Translate;
    let count =
        r.text.chars().count() + r.focus_word.as_deref().unwrap_or_default().chars().count();
    let client = client()?;
    let fetch = async {
        let receipt = ledger.reserve(p, &month(), count as u64)?;
        let deadline = Instant::now() + Duration::from_secs(30);
        let mut res = timeout_at(deadline, client.execute(req))
            .await
            .map_err(|_| "等待响应超时")?
            .map_err(network)?;
        if !res.status().is_success() {
            return Err(status(res.status().as_u16()));
        }
        let mut bytes = vec![];
        let mut sse = Sse::default();
        let mut size = 0usize;
        let mut first = true;
        loop {
            let next = if first {
                timeout_at(deadline, res.chunk())
                    .await
                    .map_err(|_| "等待首字超时")?
            } else {
                res.chunk().await
            };
            let Some(chunk) = next.map_err(network)? else {
                break;
            };
            size += chunk.len();
            if size > 2 * 1024 * 1024 {
                return Err("响应过大");
            }
            if streaming {
                let part = sse.push(&chunk)?;
                if !part.is_empty() {
                    delta(part);
                    first = false
                }
                if sse.done() {
                    break;
                }
            } else {
                bytes.extend_from_slice(&chunk);
                first = false;
            }
        }
        let (text, tokens) = if streaming {
            let n = sse.tokens;
            (sse.finish()?, n)
        } else {
            let v: serde_json::Value =
                serde_json::from_slice(&bytes).map_err(|_| "响应格式错误")?;
            (
                providers::parse(p.kind, &v)?,
                v["usage"]["total_tokens"].as_u64().unwrap_or(0),
            )
        };
        ledger.complete(receipt, tokens)?;
        Reply::parse(r.action, text)
    };
    tokio::select! {
        biased;
        _ = cancel.changed() => Err("已取消"),
        result = fetch => result,
    }
}
fn network(e: reqwest::Error) -> &'static str {
    if e.is_timeout() {
        "请求超时"
    } else {
        "连接失败，请检查网络或本机服务"
    }
}
