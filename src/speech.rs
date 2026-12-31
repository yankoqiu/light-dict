use crate::translator::Direction;
use serde::{Deserialize, Serialize};

pub mod api;
#[cfg(feature = "desktop")]
pub mod engine;
pub mod offline;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Provider {
    #[default]
    System,
    Kokoro,
    Api,
}

impl Provider {
    pub fn label(self) -> &'static str {
        match self {
            Self::System => "系统语音",
            Self::Kokoro => "Kokoro 离线",
            Self::Api => "语音 API",
        }
    }
}

#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct SpeechSettings {
    pub provider: Provider,
    pub male: [bool; 3],
    pub api: api::Config,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum AccentDisplay {
    #[default]
    Both,
    Uk,
    Us,
}

#[derive(Clone, Debug, Copy, PartialEq, Eq)]
pub enum Accent {
    Us,
    Uk,
}
impl Accent {
    pub fn locale(self) -> &'static str {
        match self {
            Self::Us => "en-US",
            Self::Uk => "en-GB",
        }
    }
    pub fn available(self, installed: &[Self]) -> bool {
        installed.contains(&self)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Voice {
    English(Accent),
    Mandarin,
}

impl Voice {
    pub fn index(self) -> usize {
        match self {
            Self::English(Accent::Us) => 0,
            Self::English(Accent::Uk) => 1,
            Self::Mandarin => 2,
        }
    }

    pub fn speaker(self, male: bool) -> (i32, &'static str) {
        match (self, male) {
            (Self::English(Accent::Us), false) => (3, "Heart"),
            (Self::English(Accent::Us), true) => (16, "Michael"),
            (Self::English(Accent::Uk), false) => (21, "Emma"),
            (Self::English(Accent::Uk), true) => (26, "George"),
            (Self::Mandarin, false) => (47, "晓晓"),
            (Self::Mandarin, true) => (50, "云希"),
        }
    }

    pub const ALL: [Self; 3] = [
        Self::English(Accent::Us),
        Self::English(Accent::Uk),
        Self::Mandarin,
    ];

    pub fn locale(self) -> &'static str {
        match self {
            Self::English(accent) => accent.locale(),
            Self::Mandarin => "zh-CN",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::English(Accent::Us) => "美式",
            Self::English(Accent::Uk) => "英式",
            Self::Mandarin => "普通话",
        }
    }

    pub fn missing(self) -> &'static str {
        match self {
            Self::English(Accent::Us) => "请在系统语音设置中添加英语（美国）",
            Self::English(Accent::Uk) => "请在系统语音设置中添加英语（英国）",
            Self::Mandarin => "请在系统语音设置中添加中文（简体）",
        }
    }

    /// Respect the chosen direction, including short and mixed-language text.
    pub fn sentence(
        direction: Direction,
        translated: bool,
        preferences: &[Accent],
        installed: &[Self],
    ) -> Self {
        if (direction == Direction::EnZh) == translated {
            return Self::Mandarin;
        }
        let preferred = preferences.first().copied().unwrap_or(Accent::Us);
        preferences
            .iter()
            .copied()
            .map(Self::English)
            .find(|voice| installed.contains(voice))
            .unwrap_or(Self::English(preferred))
    }
}
