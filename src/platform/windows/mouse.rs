use crate::{
    Result,
    pick::*,
    platform::{Gesture, place},
};
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use std::{cell::RefCell, ptr::null_mut};
use windows_sys::{
    Win32::{
        Foundation::*,
        Graphics::Gdi::*,
        UI::{Input::KeyboardAndMouse::*, WindowsAndMessaging::*},
    },
    core::w,
};

#[derive(Default)]
struct Mouse {
    tx: Option<async_channel::Sender<Gesture>>,
    card: HWND,
    overlay: HWND,
    origin: Point,
    start: Option<Point>,
    suppress: bool,
}
thread_local! {static MOUSE:RefCell<Mouse>=RefCell::default();}
pub struct Hook(HHOOK);
impl Drop for Hook {
    fn drop(&mut self) {
        select(false).ok();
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
pub fn select(active: bool) -> Result<()> {
    MOUSE.with_borrow_mut(|m| {
        // The overlay paints a dark mask, never a screenshot. Remove it before BitBlt.
        unsafe {
            if !m.overlay.is_null() {
                DestroyWindow(m.overlay);
                m.overlay = null_mut();
            }
            m.start = None;
            if active {
                let x = GetSystemMetrics(SM_XVIRTUALSCREEN);
                let y = GetSystemMetrics(SM_YVIRTUALSCREEN);
                m.origin = Point { x, y };
                m.overlay = CreateWindowExW(
                    WS_EX_LAYERED | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
                    w!("STATIC"),
                    null_mut(),
                    WS_POPUP | 4,
                    x,
                    y,
                    GetSystemMetrics(SM_CXVIRTUALSCREEN),
                    GetSystemMetrics(SM_CYVIRTUALSCREEN),
                    null_mut(),
                    null_mut(),
                    null_mut(),
                    null_mut(),
                );
                if m.overlay.is_null() {
                    return Err("无法启动框选");
                }
                SetLayeredWindowAttributes(m.overlay, 0, 85, LWA_ALPHA);
                ShowWindow(m.overlay, SW_SHOWNOACTIVATE);
            }
        }
        Ok(())
    })
}
/// GPUI resizes the Windows client area without moving the top-left corner.
/// Keep an expanded panel inside the current monitor's usable area.
pub fn fit_expansion(
    window: &gpui::Window,
    wanted: gpui::Size<gpui::Pixels>,
) -> gpui::Size<gpui::Pixels> {
    let Ok(handle) = HasWindowHandle::window_handle(window) else {
        return wanted;
    };
    let RawWindowHandle::Win32(raw) = handle.as_raw() else {
        return wanted;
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
            return wanted;
        }
        let area = info.rcWork;
        let dx = rect.right - rect.left - client.right;
        let dy = rect.bottom - rect.top - client.bottom;
        let width = (f32::from(wanted.width) * scale).ceil() as i32;
        let height = (f32::from(wanted.height) * scale).ceil() as i32;
        let width = width.min(area.right - area.left - dx).max(1);
        let height = height.min(area.bottom - area.top - dy).max(1);
        let x = rect.left.min(area.right - width - dx).max(area.left);
        let y = rect.top.min(area.bottom - height - dy).max(area.top);
        if x != rect.left || y != rect.top {
            SetWindowPos(
                hwnd,
                null_mut(),
                x,
                y,
                0,
                0,
                SWP_NOACTIVATE | SWP_NOSIZE | SWP_NOZORDER,
            );
        }
        gpui::size(
            wanted.width.min(gpui::px(width as f32 / scale)),
            wanted.height.min(gpui::px(height as f32 / scale)),
        )
    }
}
pub fn card(window: &gpui::Window, p: Point) {
    let Ok(handle) = HasWindowHandle::window_handle(window) else {
        return;
    };
    let RawWindowHandle::Win32(raw) = handle.as_raw() else {
        return;
    };
    let hwnd = raw.hwnd.get() as HWND;
    // The window is live for this call. Persist only a weak HWND used by GetWindowRect.
    unsafe {
        let style = GetWindowLongW(hwnd, GWL_EXSTYLE) as u32;
        SetWindowLongW(
            hwnd,
            GWL_EXSTYLE,
            (style | WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW) as i32,
        );
        let monitor = MonitorFromPoint(POINT { x: p.x, y: p.y }, MONITOR_DEFAULTTONEAREST);
        let mut info: MONITORINFO = std::mem::zeroed();
        info.cbSize = std::mem::size_of::<MONITORINFO>() as u32;
        if GetMonitorInfoW(monitor, &mut info) != 0 {
            let s = info.rcWork;
            for _ in 0..2 {
                let mut r: RECT = std::mem::zeroed();
                GetWindowRect(hwnd, &mut r);
                let b = place(
                    Rect::new(s.left, s.top, s.right, s.bottom),
                    p,
                    r.right - r.left,
                    r.bottom - r.top,
                );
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
    MOUSE.with_borrow_mut(|m| m.card = hwnd);
}
pub fn forget_card() {
    MOUSE.with_borrow_mut(|m| m.card = null_mut());
}

unsafe extern "system" fn mouse(code: i32, msg: usize, data: isize) -> isize {
    // Windows provides an MSLLHOOKSTRUCT for the duration of HC_ACTION.
    unsafe {
        if code >= 0
            && MOUSE.with(|state| {
                let Ok(mut m) = state.try_borrow_mut() else {
                    return false;
                };
                if msg as u32 == WM_MOUSEMOVE && m.start.is_none() {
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
                    if let Some(a) = m.start.take() {
                        let r = Rect::new(a.x, a.y, p.x, p.y);
                        let _ = tx.try_send(if r.width() > 2 && r.height() > 2 {
                            Gesture::Region(r)
                        } else {
                            Gesture::Dismiss
                        });
                    }
                    return true;
                }
                if !m.overlay.is_null() {
                    if msg == WM_LBUTTONDOWN {
                        m.suppress = true;
                        m.start = Some(p);
                        return true;
                    }
                    if msg == WM_RBUTTONDOWN {
                        let _ = tx.try_send(Gesture::Dismiss);
                        return true;
                    }
                    if msg == WM_MOUSEMOVE
                        && let Some(a) = m.start
                    {
                        let r = Rect::new(a.x, a.y, p.x, p.y);
                        let o = m.origin;
                        let mask = CreateRectRgn(
                            0,
                            0,
                            GetSystemMetrics(SM_CXVIRTUALSCREEN),
                            GetSystemMetrics(SM_CYVIRTUALSCREEN),
                        );
                        let hole =
                            CreateRectRgn(r.left - o.x, r.top - o.y, r.right - o.x, r.bottom - o.y);
                        CombineRgn(mask, mask, hole, RGN_DIFF);
                        DeleteObject(hole);
                        if SetWindowRgn(m.overlay, mask, 1) == 0 {
                            DeleteObject(mask);
                        }
                    }
                    return false;
                }
                if msg == WM_LBUTTONDOWN
                    && GetAsyncKeyState(VK_MENU as i32) < 0
                    && GetAsyncKeyState(VK_CONTROL as i32) >= 0
                {
                    m.suppress = true;
                    let _ = tx.try_send(Gesture::Pick(p));
                    return true;
                }
                if matches!(msg, WM_LBUTTONDOWN | WM_RBUTTONDOWN | WM_MBUTTONDOWN) {
                    let mut r: RECT = std::mem::zeroed();
                    if m.card.is_null()
                        || GetWindowRect(m.card, &mut r) == 0
                        || PtInRect(&r, native) == 0
                    {
                        let _ = tx.try_send(Gesture::Dismiss);
                    }
                }
                false
            })
        {
            return 1;
        }
        CallNextHookEx(null_mut(), code, msg, data)
    }
}
