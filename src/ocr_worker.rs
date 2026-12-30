pub fn checked_len(width: u32, height: u32, stride: u32) -> crate::Result<usize> {
    let len = stride
        .checked_mul(height)
        .filter(|&n| n > 0 && n <= 64 * 1024 * 1024);
    if width > 8192 || height > 8192 || width.checked_mul(4) != Some(stride) {
        return Err("选区尺寸无效，请重新选择");
    }
    len.map(|n| n as usize).ok_or("选区太大或为空，请重新选择")
}
