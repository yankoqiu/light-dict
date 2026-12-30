use crate::{
    Result,
    pick::{Point, Rect},
    platform::Gesture,
    speech::Accent,
};
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use std::{
    ffi::{CStr, CString, c_char, c_void},
    sync::OnceLock,
};
unsafe extern "C" {
    fn ld_watch(send: extern "C" fn(i32, i32, i32, i32, i32));
    fn ld_stop();
    fn ld_authorize() -> bool;
    fn ld_select(on: bool);
    fn ld_card(view: *mut c_void, x: i32, y: i32);
    fn ld_read() -> *mut c_char;
    fn ld_free(value: *mut c_char);
    fn ld_voice(word: *const c_char, us: bool) -> bool;
    fn ld_recognize(x: i32, y: i32, w: i32, h: i32, pick: bool) -> *mut c_char;
}
static TX: OnceLock<async_channel::Sender<Gesture>> = OnceLock::new();
extern "C" fn forward(kind: i32, x: i32, y: i32, a: i32, b: i32) {
    if let Some(tx) = TX.get() {
        let _ = tx.try_send(match kind {
            1 => Gesture::Pick(Point { x, y }),
            2 => Gesture::Region(Rect::new(x, y, a, b)),
            _ => Gesture::Dismiss,
        });
    }
}
pub struct Hook;
impl Drop for Hook {
    fn drop(&mut self) {
        unsafe { ld_stop() }
    }
}
pub fn watch(tx: async_channel::Sender<Gesture>) -> Result<Hook> {
    TX.set(tx).map_err(|_| "重复注册")?;
    // AppKit objects and the event tap stay on the GPUI thread.
    unsafe { ld_watch(forward) };
    Ok(Hook)
}
pub fn authorize() -> bool {
    unsafe { ld_authorize() }
}
pub fn select(active: bool) -> Result<()> {
    unsafe { ld_select(active) };
    Ok(())
}
pub fn card(window: &gpui::Window, p: Point) {
    if let Ok(handle) = HasWindowHandle::window_handle(window)
        && let RawWindowHandle::AppKit(h) = handle.as_raw()
    {
        unsafe { ld_card(h.ns_view.as_ptr(), p.x, p.y) }
    }
}
pub fn forget_card() {
    unsafe { ld_card(std::ptr::null_mut(), 0, 0) }
}
unsafe fn take(ptr: *mut c_char) -> Option<String> {
    if ptr.is_null() {
        return None;
    }
    // Only accepts the strdup buffers returned by the Objective-C adapter.
    unsafe {
        let s = CStr::from_ptr(ptr).to_string_lossy().into_owned();
        ld_free(ptr);
        Some(s)
    }
}
pub fn clipboard() -> Result<Option<String>> {
    Ok(unsafe { take(ld_read()) })
}
pub fn voices() -> Vec<Accent> {
    [Accent::Us, Accent::Uk]
        .into_iter()
        .filter(|a| unsafe { ld_voice(std::ptr::null(), *a == Accent::Us) })
        .collect()
}
pub fn speak(word: &str, a: Accent) -> Result<()> {
    let word = CString::new(word).map_err(|_| "发音文本无效")?;
    if unsafe { ld_voice(word.as_ptr(), a == Accent::Us) } {
        Ok(())
    } else {
        Err("缺少相应系统语音")
    }
}
pub fn recognize(g: Gesture, _: u64, _: &std::sync::atomic::AtomicU64) -> Result<String> {
    let r = match g {
        Gesture::Pick(p) => unsafe { take(ld_recognize(p.x, p.y, 340, 96, true)) }
            .and_then(|s| crate::pick::clean(&s)),
        Gesture::Region(r) => unsafe {
            take(ld_recognize(
                r.left,
                r.top,
                r.width() as i32,
                r.height() as i32,
                false,
            ))
        },
        _ => None,
    };
    r.filter(|s| !s.trim().is_empty())
        .ok_or("未识别到文字，请检查屏幕录制权限或手动输入")
}
