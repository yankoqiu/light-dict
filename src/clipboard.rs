pub fn read_text_once(
    read: impl FnOnce() -> crate::Result<Option<String>>,
) -> crate::Result<String> {
    read()?
        .filter(|s| !s.trim().is_empty())
        .ok_or("剪贴板中没有可用的纯文本")
}
