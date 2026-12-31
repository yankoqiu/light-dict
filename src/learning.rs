use crate::{Result, translator::Action};

const INVALID: &str = "AI 讲解格式不完整，可手动重试";

#[derive(Debug)]
pub enum Reply {
    Translation(String),
    Analysis(Analysis),
}

#[derive(Debug)]
pub enum Analysis {
    Lesson {
        phrase: Option<Point>,
        grammar: Point,
        example_en: String,
        example_zh: String,
    },
    Sense {
        meaning: String,
        part_of_speech: String,
        reason: String,
    },
}

#[derive(Debug)]
pub struct Point {
    pub title: String,
    pub detail: String,
}

impl Reply {
    pub fn parse(action: Action, body: String) -> Result<Self> {
        if action == Action::Translate {
            return Ok(Self::Translation(body));
        }
        let body = body.trim();
        // Some chat services wrap their JSON object in a Markdown code block.
        let json = body
            .split_once('\n')
            .filter(|(first, _)| matches!(first.trim(), "```" | "```json" | "```JSON"))
            .and_then(|(_, rest)| rest.strip_suffix("```"))
            .unwrap_or(body);
        let data: serde_json::Value = serde_json::from_str(json).map_err(|_| INVALID)?;
        let field = |key: &str| {
            data[key]
                .as_str()
                .map(str::trim)
                .filter(|v| (key == "phrase" || !v.is_empty()) && v.len() < 4096)
                .ok_or(INVALID)
        };
        if action == Action::WordSense {
            return Ok(Self::Analysis(Analysis::Sense {
                meaning: field("meaning")?.into(),
                part_of_speech: field("partOfSpeech")?.into(),
                reason: field("reason")?.into(),
            }));
        }
        // Older replies have only the detail fields. Keep them readable as-is.
        let point = |key: &str, detail: &str| Point {
            title: field(key)
                .ok()
                .filter(|s| s.chars().count() <= 64 && !s.contains(['\r', '\n']))
                .unwrap_or_default()
                .into(),
            detail: detail.into(),
        };
        let phrase = field("phrase")?;
        Ok(Self::Analysis(Analysis::Lesson {
            phrase: (!phrase.is_empty()).then(|| point("phraseEn", phrase)),
            grammar: point("grammarTitle", field("grammar")?),
            example_en: field("exampleEn")?.into(),
            example_zh: field("exampleZh")?.into(),
        }))
    }

    pub fn into_text(self) -> String {
        match self {
            Self::Translation(text) => text,
            Self::Analysis(Analysis::Sense {
                meaning,
                part_of_speech,
                reason,
            }) => {
                format!("{part_of_speech} · {meaning}\n{reason}")
            }
            Self::Analysis(Analysis::Lesson {
                phrase,
                grammar,
                example_en,
                example_zh,
            }) => {
                let mut lines = Vec::new();
                for point in phrase.into_iter().chain([grammar]) {
                    lines.push(if point.title.is_empty() {
                        point.detail
                    } else {
                        format!("{}：{}", point.title, point.detail)
                    });
                }
                lines.extend([example_en, example_zh]);
                lines.join("\n")
            }
        }
    }
}

pub fn render(action: Action, body: &str) -> Result<String> {
    Reply::parse(action, body.to_owned()).map(Reply::into_text)
}
