use crate::{
    Result,
    pick::{Point, Rect},
    platform::{CardAnchor, Gesture},
    speech::Voice,
};
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use std::{
    ffi::{CStr, CString, c_char, c_void},
    sync::OnceLock,
};
unsafe extern "C" {
    fn ld_login_launch() -> bool;
    fn ld_startup_enabled() -> bool;
    fn ld_set_startup(enabled: bool) -> i32;
    fn ld_watch(send: extern "C" fn(i32, i32, i32, i32, i32));
    fn ld_stop();
    fn ld_authorize() -> bool;
    fn ld_select(on: bool, color: u32);
    fn ld_card(view: *mut c_void, x: i32, y: i32, width: i32, height: i32);
    fn ld_set_floating(view: *mut c_void, floating: bool);
    fn ld_read() -> *mut c_char;
    fn ld_selection_target() -> i32;
    fn ld_selected_text(pid: i32) -> *mut c_char;
    fn ld_free(value: *mut c_char);
    fn ld_voice(word: *const c_char, locale: *const c_char) -> bool;
    fn ld_speaking(cancel: bool) -> bool;
    fn ld_play_wav(bytes: *const u8, length: usize) -> bool;
    fn ld_recognize(x: i32, y: i32, w: i32, h: i32, pick: bool) -> *mut c_char;
}
pub fn login_launch() -> bool {
    // Called once on AppKit's main thread during launch.
    unsafe { ld_login_launch() }
}
pub fn startup_enabled() -> Result<bool> {
    Ok(unsafe { ld_startup_enabled() })
}
pub fn set_startup(enabled: bool) -> Result<()> {
    match unsafe { ld_set_startup(enabled) } {
        0 => Ok(()),
        1 => Err("请在系统设置的「登录项」中允许轻词启动"),
        _ => Err("无法更改登录项，请确认轻词已安装到「应用程序」"),
    }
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
pub fn select(active: bool, color: u32) -> Result<()> {
    unsafe { ld_select(active, color) };
    Ok(())
}
pub fn card(window: &gpui::Window, p: CardAnchor) {
    if let Ok(handle) = HasWindowHandle::window_handle(window)
        && let RawWindowHandle::AppKit(h) = handle.as_raw()
    {
        let (x, y, width, height) = match p {
            CardAnchor::Word(p) => (p.x, p.y, 0, 0),
            CardAnchor::Region(r) => (r.left, r.top, r.width() as i32, r.height() as i32),
        };
        unsafe { ld_card(h.ns_view.as_ptr(), x, y, width, height) }
    }
}
pub fn resize_card(
    w: &mut gpui::Window,
    p: CardAnchor,
    size: gpui::Size<gpui::Pixels>,
    _cx: &mut gpui::App,
) {
    w.resize(size);
    w.on_next_frame(move |w, _| card(w, p));
}
pub fn set_floating(window: &gpui::Window, floating: bool) {
    if let Ok(handle) = HasWindowHandle::window_handle(window)
        && let RawWindowHandle::AppKit(h) = handle.as_raw()
    {
        unsafe { ld_set_floating(h.ns_view.as_ptr(), floating) }
    }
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
pub fn selection_target() -> i32 {
    unsafe { ld_selection_target() }
}
pub fn selected_text(target: i32) -> Result<Option<String>> {
    Ok(unsafe { take(ld_selected_text(target)) })
}
pub fn clipboard() -> Result<Option<String>> {
    Ok(unsafe { take(ld_read()) })
}
pub fn voices() -> Vec<Voice> {
    Voice::ALL
        .into_iter()
        .filter(|v| {
            let locale = CString::new(v.locale()).unwrap();
            unsafe { ld_voice(std::ptr::null(), locale.as_ptr()) }
        })
        .collect()
}
pub fn speak(word: &str, voice: Voice, stop: &std::sync::atomic::AtomicBool) -> Result<()> {
    let word = CString::new(word).map_err(|_| "发音文本无效")?;
    let locale = CString::new(voice.locale()).unwrap();
    if !unsafe { ld_voice(word.as_ptr(), locale.as_ptr()) } {
        return Err(voice.missing());
    }
    wait_for_speech(stop);
    Ok(())
}
pub fn play_wav(bytes: &[u8], stop: &std::sync::atomic::AtomicBool) -> Result<()> {
    if !unsafe { ld_play_wav(bytes.as_ptr(), bytes.len()) } {
        return Err("无法播放 WAV 音频，请检查语音服务");
    }
    wait_for_speech(stop);
    Ok(())
}
fn wait_for_speech(stop: &std::sync::atomic::AtomicBool) {
    while unsafe { ld_speaking(stop.load(std::sync::atomic::Ordering::Relaxed)) } {
        std::thread::sleep(std::time::Duration::from_millis(40));
    }
}
pub fn recognize(
    g: Gesture,
    _: u64,
    _: &std::sync::atomic::AtomicU64,
    ready: impl FnOnce(),
) -> Result<String> {
    if matches!(g, Gesture::Region(_)) {
        ready();
    }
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
        }
        .map(|text| {
            text.lines()
                .map(crate::region::clean_line)
                .collect::<Vec<_>>()
                .join("\n")
        }),
        _ => None,
    };
    r.filter(|s| !s.trim().is_empty())
        .ok_or("未识别到文字，请检查屏幕录制权限或手动输入")
}
