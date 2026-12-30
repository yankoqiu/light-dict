use crate::{
    Result,
    dictionary::{Dictionary, Entry},
    translator::*,
};

pub enum Route {
    Found(Vec<Entry>),
    Manual,
    Translate(Direction),
}
pub fn is_han(c: char) -> bool {
    matches!(c,'㐀'..='䶿'|'一'..='鿿'|'𠀀'..='𯨟')
}
pub fn direction(text: &str) -> Direction {
    let zh = text.chars().filter(|&c| is_han(c)).count();
    let en = text.chars().filter(char::is_ascii_alphabetic).count();
    if zh > 0 && zh * 2 >= en {
        Direction::ZhEn
    } else {
        Direction::EnZh
    }
}
pub fn check_text(text: &str) -> Result<()> {
    if text.trim().is_empty() {
        Err("请输入需要查询的文本")
    } else if text.chars().count() > 5000 {
        Err("请将输入缩短至 5000 字以内")
    } else {
        Ok(())
    }
}
pub fn query(db: &Dictionary, text: &str, source: Source) -> Result<Route> {
    check_text(text)?;
    Ok(route(db.lookup(text)?, text, source))
}
pub(crate) fn route(entries: Vec<Entry>, text: &str, source: Source) -> Route {
    if !entries.is_empty() {
        return Route::Found(entries);
    }
    if source == Source::Pick || !is_sentence(text) {
        return Route::Manual;
    }
    Route::Translate(direction(text))
}

/// A local dictionary hit still takes precedence over this fallback.
fn is_sentence(text: &str) -> bool {
    text.chars().filter(|&c| is_han(c)).nth(5).is_some()
        || text
            .split_whitespace()
            .filter(|s| s.chars().any(|c| c.is_ascii_alphabetic()))
            .nth(1)
            .is_some()
}
