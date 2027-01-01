use crate::speech::{Accent, AccentDisplay};
use crate::{Result, budget::Limit, translator::Action};
use reqwest::Url;
use serde::{Deserialize, Serialize};
use std::{fs, io::Write, path::Path};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Kind {
    Azure,
    Baidu,
    Google,
    DeepL,
    Chat,
}
pub mod chat {
    pub type Preset = (&'static str, &'static str);
    pub const DEEPSEEK: Preset = ("DeepSeek", "https://api.deepseek.com");
    pub const CHATGPT: Preset = ("ChatGPT", "https://api.openai.com/v1");
    pub const CLAUDE: Preset = ("Claude", "https://api.anthropic.com/v1");
    pub const GEMINI: Preset = (
        "Gemini",
        "https://generativelanguage.googleapis.com/v1beta/openai",
    );
    pub const QWEN: Preset = (
        "通义千问",
        "https://dashscope.aliyuncs.com/compatible-mode/v1",
    );
    pub const MAGPIE: Preset = ("Magpie", "http://127.0.0.1:3425/v1");
    pub const OLLAMA: Preset = ("Ollama", "http://127.0.0.1:11434/v1");
    pub const LM_STUDIO: Preset = ("LM Studio", "http://127.0.0.1:1234/v1");
    pub const CUSTOM: Preset = ("自定义", "");
}
pub const CHAT_PRESETS: [chat::Preset; 9] = [
    chat::DEEPSEEK,
    chat::CHATGPT,
    chat::CLAUDE,
    chat::GEMINI,
    chat::QWEN,
    chat::MAGPIE,
    chat::OLLAMA,
    chat::LM_STUDIO,
    chat::CUSTOM,
];
impl Kind {
    pub fn name(self) -> &'static str {
        match self {
            Self::Azure => "Azure",
            Self::Baidu => "百度",
            Self::Google => "Google",
            Self::DeepL => "DeepL",
            Self::Chat => "Chat",
        }
    }
    pub fn url(self) -> &'static str {
        match self {
            Self::Azure => "https://api.cognitive.microsofttranslator.com/translate",
            Self::Baidu => "https://fanyi-api.baidu.com/api/trans/vip/translate",
            Self::Google => "https://translation.googleapis.com/language/translate/v2",
            Self::DeepL => "https://api-free.deepl.com/v2/translate",
            Self::Chat => chat::DEEPSEEK.1,
        }
    }
}
pub const DEEPL_PRO: &str = "https://api.deepl.com/v2/translate";
#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Profile {
    pub id: String,
    #[serde(rename = "type")]
    pub kind: Kind,
    pub base_url: String,
    #[serde(default)]
    pub app_id: String,
    #[serde(default)]
    pub model: String,
    #[serde(default)]
    pub stream: bool,
    pub credential_ref: Option<String>,
    pub limit: Option<Limit>,
}
impl Profile {
    pub fn chat_preset(&self) -> chat::Preset {
        let url = self.base_url.trim_end_matches('/');
        let base = url.strip_suffix("/chat/completions").unwrap_or(url);
        CHAT_PRESETS
            .into_iter()
            .find(|(_, address)| base == *address)
            .unwrap_or(chat::CUSTOM)
    }
    pub fn preset(kind: Kind) -> Self {
        Self {
            id: uuid::Uuid::new_v4().to_string(),
            kind,
            base_url: kind.url().into(),
            app_id: String::new(),
            model: String::new(),
            stream: false,
            credential_ref: None,
            limit: None,
        }
    }
    pub fn endpoint(&self) -> Result<Url> {
        let base = self.base_url.trim_end_matches('/');
        if self.kind != Kind::Chat
            && base != self.kind.url()
            && !(self.kind == Kind::DeepL && base == DEEPL_PRO)
        {
            return Err("传统翻译只允许官方地址");
        }
        let mut url = Url::parse(base).map_err(|_| "服务地址无效")?;
        if url.host_str().is_none()
            || !url.username().is_empty()
            || url.password().is_some()
            || url.fragment().is_some()
            || url.query().is_some()
            || !(url.scheme() == "https" || (url.scheme() == "http" && loopback(&url)))
        {
            return Err("仅支持 HTTPS 或本机 HTTP，地址不能含凭据、查询参数或片段");
        }
        if self.kind == Kind::Chat && !url.path().ends_with("/chat/completions") {
            url.set_path(&format!(
                "{}/chat/completions",
                url.path().trim_end_matches('/')
            ));
        }
        Ok(url)
    }
    /// Resolve the list endpoint beside chat/completions, retaining any
    /// version segment or reverse-proxy prefix in the configured base URL.
    pub fn models_endpoint(&self) -> Result<Url> {
        if self.kind != Kind::Chat {
            return Err("此服务不支持选择模型");
        }
        self.endpoint()?
            .join("../models")
            .map_err(|_| "模型列表地址无效")
    }

    pub fn validate(&self) -> Result<()> {
        self.endpoint()?;
        if self.kind == Kind::Chat && self.model.trim().is_empty() {
            return Err("请填写模型名");
        }
        if self.kind == Kind::Baidu && self.app_id.trim().is_empty() {
            return Err("请填写百度 APP ID");
        }
        if self.id.is_empty()
            || self
                .limit
                .is_some_and(|l| l.max == 0 || l.max > i64::MAX as u64)
        {
            return Err("无效的配置或用量上限");
        }
        Ok(())
    }
}
pub fn loopback(url: &Url) -> bool {
    url.host_str().is_some_and(|h| {
        h == "localhost"
            || h.trim_matches(['[', ']'])
                .parse::<std::net::IpAddr>()
                .is_ok_and(|a| a.is_loopback())
    })
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Appearance {
    #[default]
    System,
    Light,
    Dark,
}

pub const OCEAN_BLUE: u32 = 0x1669df;

#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Settings {
    pub version: u32,
    pub translation_profile: Option<String>,
    pub learning_profile: Option<String>,
    pub default_accent: String,
    pub speech: crate::speech::SpeechSettings,
    pub accent_display: AccentDisplay,
    pub appearance: Appearance,
    /// User-selected sRGB color, stored as 0xRRGGBB.
    pub theme_color: u32,
    pub motion: bool,
    pub auto_check_updates: bool,
    pub profiles: Vec<Profile>,
    // Keep the original three slots readable by earlier versions.
    pub shortcuts: [String; 3],
    pub selection_shortcut: String,
}
impl Default for Settings {
    fn default() -> Self {
        let prefix = if cfg!(target_os = "macos") {
            "Ctrl+Shift"
        } else {
            "Alt"
        };
        Self {
            version: 1,
            translation_profile: None,
            learning_profile: None,
            default_accent: "en-US".into(),
            speech: Default::default(),
            accent_display: AccentDisplay::Both,
            appearance: Appearance::System,
            theme_color: OCEAN_BLUE,
            motion: true,
            auto_check_updates: false,
            profiles: vec![],
            shortcuts: ["Q", "A", "C"].map(|k| format!("{prefix}+{k}")),
            selection_shortcut: if cfg!(target_os = "macos") {
                "Ctrl+Shift+S"
            } else {
                "Alt+Shift+Q"
            }
            .into(),
        }
    }
}
impl Settings {
    pub fn bindings(&self) -> [String; 4] {
        let [search, region, clipboard] = self.shortcuts.clone();
        [search, region, clipboard, self.selection_shortcut.clone()]
    }

    pub fn set_bindings(&mut self, [search, region, clipboard, selection]: [String; 4]) {
        self.shortcuts = [search, region, clipboard];
        self.selection_shortcut = selection;
    }

    // Migrate copy bindings and give the new action an unused shortcut.
    // Don't reset a user's unrelated keys or write their file during startup.
    fn repair_shortcuts(&mut self) {
        use crate::hotkeys::{reserved_copy, validate};
        let defaults = Self::default().bindings();
        let mut keys = self.bindings();
        for index in 0..keys.len() {
            let occupied = |candidate: &str| {
                keys.iter().enumerate().any(|(i, key)| {
                    i != index && !reserved_copy(key) && validate(&[key, candidate]).is_err()
                })
            };
            if reserved_copy(&keys[index]) || (index == 3 && occupied(&keys[index])) {
                let candidates = [
                    defaults[index].as_str(),
                    "Alt+Shift+C",
                    "Ctrl+Alt+Q",
                    "Ctrl+Alt+S",
                    "Ctrl+Alt+L",
                ];
                if let Some(free) = candidates.into_iter().find(|k| !occupied(k)) {
                    keys[index] = free.into();
                }
            }
        }
        self.set_bindings(keys);
    }

    pub fn accents(&self) -> &'static [Accent] {
        match self.accent_display {
            AccentDisplay::Uk => &[Accent::Uk],
            AccentDisplay::Us => &[Accent::Us],
            AccentDisplay::Both if self.default_accent == "en-GB" => &[Accent::Uk, Accent::Us],
            AccentDisplay::Both => &[Accent::Us, Accent::Uk],
        }
    }
    pub fn selected(&self, action: Action) -> Result<&Profile> {
        let translate = action == Action::Translate;
        let selected = if translate {
            &self.translation_profile
        } else {
            &self.learning_profile
        };
        self.profiles
            .iter()
            .find(|p| Some(&p.id) == selected.as_ref() && (translate || p.kind == Kind::Chat))
            .ok_or(if translate {
                "未启用整句翻译，可在设置中选择服务"
            } else {
                "请先在设置中启用 AI 讲解"
            })
    }
    pub fn remove(&mut self, id: &str) {
        self.profiles.retain(|p| p.id != id);
        for selector in [&mut self.translation_profile, &mut self.learning_profile] {
            if selector.as_deref() == Some(id) {
                *selector = None
            }
        }
    }
    pub fn load(dir: &Path) -> Result<Self> {
        match fs::read(dir.join("settings.json")) {
            Ok(b) => {
                let mut s: Self = serde_json::from_slice(&b).map_err(|_| "配置格式错误")?;
                if s.version != 1 {
                    return Err("不支持此版本的配置");
                }
                s.repair_shortcuts();
                Ok(s)
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Self::default()),
            _ => Err("无法读取配置"),
        }
    }
    pub fn save(&self, dir: &Path) -> Result<()> {
        let err = "配置写入失败";
        let mut tmp = tempfile::NamedTempFile::new_in(dir).map_err(|_| err)?;
        tmp.write_all(&serde_json::to_vec_pretty(self).map_err(|_| err)?)
            .map_err(|_| err)?;
        tmp.as_file().sync_all().map_err(|_| err)?;
        tmp.persist(dir.join("settings.json")).map_err(|_| err)?;
        Ok(())
    }
}
