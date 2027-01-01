use super::overlay::Overlay;
use crate::{
    Result,
    pick::*,
    platform::{CardAnchor, Gesture, place},
};
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use std::{cell::RefCell, ptr::null_mut};
use windows_sys::Win32::{
    Foundation::*,
    Graphics::Gdi::*,
    UI::{Input::KeyboardAndMouse::*, WindowsAndMessaging::*},
};

#[derive(Default)]
struct Mouse {
    tx: Option<async_channel::Sender<Gesture>>,
    overlay: Option<Overlay>,
    right: bool,
    suppress: bool,
}
thread_local! {static MOUSE:RefCell<Mouse>=RefCell::default();}
pub struct Hook(HHOOK);
impl Drop for Hook {
    fn drop(&mut self) {
        select(false, 0).ok();
        // Owned by this guard and installed on the GPUI message thread.
        unsafe {
            UnhookWindowsHookEx(self.0);
        }
        MOUSE.with_borrow_mut(|m| *m = Mouse::default());
    }
}
pub fn watch(tx: async_channel::Sender<Gesture>) -> Result<Hook> {
    // Low-level mouse hooks execute on the installing thread. No I/O in the callback.
    let hook = unsafe { SetWindowsHookExW(WH_MOUSE_LL, Some(mouse), null_mut(), 0) };
    if hook.is_null() {
        return Err("点词与框选不可用，请检查系统权限");
    }
    MOUSE.with_borrow_mut(|m| m.tx = Some(tx));
    Ok(Hook(hook))
}
pub fn select(active: bool, color: u32) -> Result<()> {
    MOUSE.with_borrow_mut(|m| {
        m.overlay = None;
        if active {
            m.overlay = Some(Overlay::open(color)?);
        }
        Ok(())
    })
}

pub(super) fn paint(hwnd: HWND) {
    MOUSE.with(|state| {
        if let Ok(mut m) = state.try_borrow_mut()
            && let Some(overlay) = &mut m.overlay
            && overlay.paint(hwnd).is_err()
            && let Some(tx) = &m.tx
        {
            let _ = tx.try_send(Gesture::Dismiss);
        }
    });
}

/// GPUI resizes the Windows client area without moving the top-left corner.
/// Apply a tween frame before drawing. GPUI's normal asynchronous resize can
/// otherwise leave the footer one frame behind the client area's bottom edge.
pub fn resize_panel(
    window: &mut gpui::Window,
    target: gpui::Size<gpui::Pixels>,
    cx: &mut gpui::App,
) {
    match fit_panel(window, target) {
        Some(true) => window.bounds_changed(cx),
        Some(false) => {}
        None => window.resize(target),
    }
}

fn fit_panel(window: &gpui::Window, wanted: gpui::Size<gpui::Pixels>) -> Option<bool> {
    let Ok(handle) = HasWindowHandle::window_handle(window) else {
        return None;
    };
    let RawWindowHandle::Win32(raw) = handle.as_raw() else {
        return None;
    };
    let hwnd = raw.hwnd.get() as HWND;
    let scale = window.scale_factor();
    // All coordinates here are device pixels. The HWND is borrowed for this call only.
    unsafe {
        let monitor = MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST);
        let mut info: MONITORINFO = std::mem::zeroed();
        info.cbSize = std::mem::size_of::<MONITORINFO>() as u32;
        let mut rect: RECT = std::mem::zeroed();
        let mut client: RECT = std::mem::zeroed();
        if GetMonitorInfoW(monitor, &mut info) == 0
            || GetWindowRect(hwnd, &mut rect) == 0
            || GetClientRect(hwnd, &mut client) == 0
        {
            return None;
        }
        let area = info.rcWork;
        let dx = rect.right - rect.left - client.right;
        let dy = rect.bottom - rect.top - client.bottom;
        let width = (f32::from(wanted.width) * scale).round() as i32;
        let height = (f32::from(wanted.height) * scale).round() as i32;
        let width = width.min(area.right - area.left - dx).max(1);
        let height = height.min(area.bottom - area.top - dy).max(1);
        let x = rect.left.min(area.right - width - dx).max(area.left);
        let y = rect.top.min(area.bottom - height - dy).max(area.top);
        if width == client.right && height == client.bottom && x == rect.left && y == rect.top {
            return Some(false);
        }
        if SetWindowPos(
            hwnd,
            null_mut(),
            x,
            y,
            width + dx,
            height + dy,
            SWP_NOACTIVATE | SWP_NOZORDER,
        ) == 0
        {
            return None;
        }
        Some(true)
    }
}
pub fn card(window: &gpui::Window, p: CardAnchor) {
    place_card(window, p, None);
}
pub fn resize_card(
    window: &mut gpui::Window,
    p: CardAnchor,
    size: gpui::Size<gpui::Pixels>,
    cx: &mut gpui::App,
) {
    place_card(window, p, Some(size));
    // SetWindowPos delivers WM_SIZE synchronously while GPUI is already
    // updating this window. Refresh its cached viewport from the client area.
    window.bounds_changed(cx);
}
fn place_card(window: &gpui::Window, p: CardAnchor, desired: Option<gpui::Size<gpui::Pixels>>) {
    let Ok(handle) = HasWindowHandle::window_handle(window) else {
        return;
    };
    let RawWindowHandle::Win32(raw) = handle.as_raw() else {
        return;
    };
    let hwnd = raw.hwnd.get() as HWND;
    // The window owns this handle for the duration of the call.
    unsafe {
        let style = GetWindowLongW(hwnd, GWL_EXSTYLE) as u32;
        SetWindowLongW(
            hwnd,
            GWL_EXSTYLE,
            // SWP_NOACTIVATE keeps the document focused when the card opens.
            // A later click still needs to focus the editable source.
            (style | WS_EX_TOOLWINDOW) as i32,
        );
        let monitor = match p {
            CardAnchor::Word(p) => {
                MonitorFromPoint(POINT { x: p.x, y: p.y }, MONITOR_DEFAULTTONEAREST)
            }
            CardAnchor::Region(r) => MonitorFromRect(
                &RECT {
                    left: r.left,
                    top: r.top,
                    right: r.right,
                    bottom: r.bottom,
                },
                MONITOR_DEFAULTTONEAREST,
            ),
        };
        let mut info: MONITORINFO = std::mem::zeroed();
        info.cbSize = std::mem::size_of::<MONITORINFO>() as u32;
        if GetMonitorInfoW(monitor, &mut info) != 0 {
            let s = info.rcWork;
            for _ in 0..2 {
                let mut r: RECT = std::mem::zeroed();
                GetWindowRect(hwnd, &mut r);
                let mut width = r.right - r.left;
                let mut height = r.bottom - r.top;
                if let Some(size) = desired {
                    let mut client: RECT = std::mem::zeroed();
                    if GetClientRect(hwnd, &mut client) != 0 {
                        let scale = window.scale_factor();
                        width += (f32::from(size.width) * scale).round() as i32 - client.right;
                        height += (f32::from(size.height) * scale).round() as i32 - client.bottom;
                    }
                }
                let screen = Rect::new(s.left, s.top, s.right, s.bottom);
                let b = match p {
                    CardAnchor::Word(p) => place(screen, p, width, height),
                    CardAnchor::Region(r) => crate::region::adjacent(
                        screen,
                        crate::region::crop(r, screen).unwrap_or(r),
                        width,
                        height,
                        (10. * window.scale_factor()) as i32,
                    ),
                };
                SetWindowPos(
                    hwnd,
                    HWND_TOPMOST,
                    b.left,
                    b.top,
                    b.width() as i32,
                    b.height() as i32,
                    SWP_NOACTIVATE | SWP_SHOWWINDOW,
                );
            }
        }
    }
}

/// Keep the reader visible when the user returns to the document behind it.
pub fn set_floating(window: &gpui::Window, floating: bool) {
    let Ok(handle) = HasWindowHandle::window_handle(window) else {
        return;
    };
    let RawWindowHandle::Win32(raw) = handle.as_raw() else {
        return;
    };
    // Borrow the live window, preserving its focus, position and size.
    unsafe {
        SetWindowPos(
            raw.hwnd.get() as HWND,
            if floating {
                HWND_TOPMOST
            } else {
                HWND_NOTOPMOST
            },
            0,
            0,
            0,
            0,
            SWP_NOACTIVATE | SWP_NOMOVE | SWP_NOSIZE,
        );
    }
}

unsafe extern "system" fn mouse(code: i32, msg: usize, data: isize) -> isize {
    // Windows provides an MSLLHOOKSTRUCT for the duration of HC_ACTION.
    unsafe {
        if code >= 0
            && MOUSE.with(|state| {
                let Ok(mut m) = state.try_borrow_mut() else {
                    return false;
                };
                if msg as u32 == WM_MOUSEMOVE && m.overlay.is_none() {
                    return false;
                }
                let Some(tx) = m.tx.clone() else { return false };
                let native = (*(data as *const MSLLHOOKSTRUCT)).pt;
                let p = Point {
                    x: native.x,
                    y: native.y,
                };
                let msg = msg as u32;
                if msg == WM_LBUTTONUP && m.suppress {
                    m.suppress = false;
                    if let Some(overlay) = m.overlay.as_mut()
                        && let Some(r) = overlay.finish(p)
                    {
                        let _ = tx.try_send(Gesture::Region(r));
                    }
                    return true;
                }
                if msg == WM_RBUTTONUP && m.right {
                    m.right = false;
                    return true;
                }
                if let Some(overlay) = &mut m.overlay {
                    match msg {
                        WM_LBUTTONDOWN => {
                            overlay.press(p);
                            m.suppress = true;
                            return true;
                        }
                        WM_RBUTTONDOWN => {
                            m.right = true;
                            let _ = tx.try_send(Gesture::Dismiss);
                            return true;
                        }
                        WM_MOUSEMOVE => overlay.move_to(p),
                        _ => {}
                    }
                    return false;
                }
                if msg == WM_LBUTTONDOWN
                    && GetAsyncKeyState(VK_MENU as i32) < 0
                    && GetAsyncKeyState(VK_CONTROL as i32) >= 0
                {
                    // The reader handles Alt+click using its own text layout. Do not
                    // consume the event or send it through desktop capture a second time.
                    let mut owner = 0;
                    GetWindowThreadProcessId(WindowFromPoint(native), &mut owner);
                    if owner == std::process::id() {
                        return false;
                    }
                    m.suppress = true;
                    let _ = tx.try_send(Gesture::Pick(p));
                    return true;
                }
                false
            })
        {
            return 1;
        }
        CallNextHookEx(null_mut(), code, msg, data)
    }
}
