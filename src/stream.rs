use crate::Result;
#[derive(Default)]
pub struct Sse {
    line: Vec<u8>,
    data: Vec<String>,
    text: String,
    done: bool,
    stopped: bool,
    pub tokens: u64,
}
const ERR: &str = "流式响应异常，可关闭流式后重试";
impl Sse {
    pub fn push(&mut self, bytes: &[u8]) -> Result<String> {
        let before = self.text.len();
        for &b in bytes {
            if self.done {
                break;
            }
            if b != b'\n' {
                self.line.push(b);
                continue;
            }
            let line = std::str::from_utf8(&self.line)
                .map_err(|_| ERR)?
                .trim_end_matches('\r');
            if line.is_empty() {
                self.event()?
            } else if let Some(body) = line.strip_prefix("data:") {
                self.data.push(body.trim_start().into());
            }
            self.line.clear();
        }
        Ok(self.text[before..].to_owned())
    }
    fn event(&mut self) -> Result<()> {
        if self.data.is_empty() {
            return Ok(());
        }
        let data = self.data.join("\n");
        self.data.clear();
        if data.trim() == "[DONE]" {
            self.done = true;
            return Ok(());
        }
        let v: serde_json::Value = serde_json::from_str(&data).map_err(|_| ERR)?;
        if !v["error"].is_null() || !v["choices"].is_array() {
            return Err(ERR);
        }
        if let Some(n) = v["usage"]["total_tokens"].as_u64() {
            self.tokens = n
        }
        let c = &v["choices"][0];
        if let Some(s) = c["delta"]["content"].as_str() {
            if self.stopped && !s.is_empty() {
                return Err(ERR);
            }
            self.text.push_str(s)
        }
        if let Some(f) = c["finish_reason"].as_str() {
            if f != "stop" {
                return Err(ERR);
            }
            self.stopped = true;
        }
        Ok(())
    }
    pub fn done(&self) -> bool {
        self.done
    }
    pub fn finish(self) -> Result<String> {
        if (!self.done && (!self.stopped || !self.line.is_empty() || !self.data.is_empty()))
            || self.text.trim().is_empty()
        {
            return Err("译文不完整，请重试");
        }
        Ok(self.text)
    }
}
