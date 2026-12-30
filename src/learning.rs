use crate::{Result, translator::Action};
pub fn render(action: Action, body: &str) -> Result<String> {
    if action == Action::Translate {
        return Ok(body.to_owned());
    }
    let err = "AI 讲解格式不完整，可手动重试";
    let data: serde_json::Value = serde_json::from_str(body).map_err(|_| err)?;
    let field = |k: &str| {
        data[k]
            .as_str()
            .map(str::trim)
            .filter(|v| (k == "phrase" || !v.is_empty()) && v.len() < 4096)
            .ok_or(err)
    };
    if action == Action::WordSense {
        Ok(format!(
            "{} · {}\n{}",
            field("partOfSpeech")?,
            field("meaning")?,
            field("reason")?
        ))
    } else {
        Ok(format!(
            "{}\n{}\n{}\n{}",
            field("phrase")?,
            field("grammar")?,
            field("exampleEn")?,
            field("exampleZh")?
        )
        .trim()
        .into())
    }
}
