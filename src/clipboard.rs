pub fn read_text_once(
    read: impl FnOnce() -> crate::Result<Option<String>>,
) -> crate::Result<String> {
    read()?
        .filter(|s| !s.trim().is_empty())
        .ok_or("剪贴板中没有可用的纯文本")
}

/// A missing or unsupported selection must not submit stale clipboard text.
pub fn selected_text(selection: crate::Result<Option<String>>) -> crate::Result<String> {
    let text = selection?.ok_or("未读取到选区，请先选中文字，或改用复制后查询剪贴板、框选识别")?;
    if text.trim().is_empty() {
        return Err("请先选中要查询的文字");
    }
    crate::query::check_text(&text)?;
    Ok(text.trim().to_owned())
}
