//! Explicitly selected OpenAI-compatible speech endpoints. Translation credentials
//! are never reused, even if both services belong to the same host.
use super::Voice;
use crate::{Result, credentials::Secrets, http, settings::loopback};
use reqwest::Url;
use serde::{Deserialize, Serialize};
use std::{
    sync::atomic::{AtomicBool, Ordering},
    time::Duration,
};

#[derive(Clone, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Config {
    pub base_url: String,
    pub model: String,
    pub voices: [String; 3],
    pub credential_ref: Option<String>,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            base_url: "http://127.0.0.1:8880/v1".into(),
            model: "kokoro".into(),
            voices: ["af_heart".into(), "bf_emma".into(), "zf_xiaoxiao".into()],
            credential_ref: None,
        }
    }
}

impl Config {
    pub fn endpoint(&self) -> Result<Url> {
        let mut url = Url::parse(self.base_url.trim().trim_end_matches('/'))
            .map_err(|_| "请填写正确的语音服务地址")?;
        if url.host_str().is_none()
            || !url.username().is_empty()
            || url.password().is_some()
            || url.query().is_some()
            || url.fragment().is_some()
            || !(url.scheme() == "https" || (url.scheme() == "http" && loopback(&url)))
        {
            return Err("仅允许 HTTPS 或本机 HTTP，地址不能包含凭据、查询参数或片段");
        }
        if !url.path().ends_with("/audio/speech") {
            url.set_path(&format!(
                "{}/audio/speech",
                url.path().trim_end_matches('/')
            ));
        }
        Ok(url)
    }

    fn account(&self) -> Result<String> {
        Ok(format!("speech|{}", self.endpoint()?))
    }

    fn validate(&self) -> Result<()> {
        self.endpoint()?;
        if self.model.trim().is_empty() || self.voices.iter().any(|v| v.trim().is_empty()) {
            return Err("请填写模型和三种语音的音色 ID，可使用相同 ID");
        }
        Ok(())
    }

    fn key(&self, store: &impl Secrets, typed: &str) -> Result<String> {
        self.validate()?;
        if !typed.trim().is_empty() {
            return Ok(typed.trim().to_owned());
        }
        if let Some(id) = &self.credential_ref {
            if *id != self.account()? {
                return Err("语音服务地址已更改，请重新填写密钥");
            }
            let key = store.get(id)?;
            if !key.is_empty() {
                return Ok(key);
            }
        }
        if loopback(&self.endpoint()?) {
            return Ok(String::new());
        }
        Err("请填写语音服务的 API 密钥")
    }

    pub fn save_key(&mut self, store: &mut impl Secrets, typed: &str) -> Result<()> {
        self.validate()?;
        if !typed.trim().is_empty() {
            let id = self.account()?;
            store.put(&id, typed.trim())?;
            self.credential_ref = Some(id);
        } else {
            self.key(store, "")?;
        }
        Ok(())
    }

    pub fn forget_key(&mut self, store: &mut impl Secrets) -> Result<()> {
        if let Some(key) = &self.credential_ref
            && *key == self.account()?
        {
            store.delete(key)?;
        }
        self.credential_ref = None;
        Ok(())
    }

    pub async fn synthesize(
        &self,
        text: &str,
        voice: Voice,
        store: &impl Secrets,
        typed: &str,
        stop: &AtomicBool,
    ) -> Result<Vec<u8>> {
        const ERROR: &str = "语音服务连接失败，请检查地址和网络";
        const INVALID: &str = "语音服务未返回有效 WAV 音频";
        if text.trim().is_empty() || text.chars().count() > 4096 {
            return Err("语音 API 单次最多朗读 4096 个字符");
        }
        if stop.load(Ordering::Relaxed) {
            return Err("已停止朗读");
        }
        let key = self.key(store, typed)?;
        let mut request = http::client()?.post(self.endpoint()?).timeout(Duration::from_secs(45))
            .json(&serde_json::json!({"input":text, "model": self.model, "voice":self.voices[voice.index()], "response_format":"wav"}));
        if !key.is_empty() {
            request = request.bearer_auth(key);
        }
        let fetch = async {
            let mut response = request.send().await.map_err(|_| ERROR)?;
            if !response.status().is_success() {
                return Err(http::status(response.status().as_u16()));
            }
            let mut bytes = Vec::new();
            while let Some(chunk) = response.chunk().await.map_err(|_| ERROR)? {
                if bytes.len() + chunk.len() > 64 * 1024 * 1024 {
                    return Err("语音数据过大，请缩短朗读内容");
                }
                bytes.extend_from_slice(&chunk);
            }
            if bytes.len() <= 44 || !bytes.starts_with(b"RIFF") || &bytes[8..12] != b"WAVE" {
                return Err(INVALID);
            }
            Ok(bytes)
        };
        tokio::select! {
            biased;
            _ = async {while !stop.load(Ordering::Relaxed) {tokio::time::sleep(Duration::from_millis(50)).await;}} => Err("已停止朗读"),
            result = fetch => result,
        }
    }
}
