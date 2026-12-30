use crate::{
    Result, budget::*, credentials::*, providers, settings::*, stream::Sse, translator::*,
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
pub async fn execute(
    p: &Profile,
    r: &Request,
    secrets: &impl Secrets,
    ledger: &Ledger,
    mut cancel: watch::Receiver<bool>,
    delta: impl Fn(String),
) -> Result<String> {
    if *cancel.borrow() {
        return Err("已取消");
    }
    let key = load_key(secrets, p)?;
    let req = providers::build(p, r, &key)?;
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
        crate::learning::render(r.action, &text)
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
