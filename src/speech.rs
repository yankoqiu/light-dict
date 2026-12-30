use serde::{Deserialize, Serialize};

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
