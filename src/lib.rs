//! Shared LightDict logic.
pub mod budget;
pub mod catalog;
pub mod clipboard;
pub mod credentials;
pub mod dictionary;
pub mod hotkeys;
pub mod http;
pub mod learning;
pub mod ocr_worker;
pub mod pick;
pub mod platform;
pub mod prompts;
pub mod providers;
pub mod query;
pub mod region;
pub mod settings;
pub mod speech;
pub mod stream;
pub mod translator;
pub mod update;
pub type Result<T> = std::result::Result<T, &'static str>;
pub fn data_dir() -> Result<std::path::PathBuf> {
    let base = directories::BaseDirs::new().ok_or("无法定位用户目录")?;
    let dir = base.data_local_dir().join("LightDict");
    std::fs::create_dir_all(&dir).map_err(|_| "无法创建轻词数据目录")?;
    Ok(dir)
}
