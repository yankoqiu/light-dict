use super::{Apartment, Result};
use windows::Win32::{System::Com::*, UI::Accessibility::*};

pub fn selection_target() -> isize {
    // Only compare this borrowed HWND. Never close or dereference it.
    unsafe { windows_sys::Win32::UI::WindowsAndMessaging::GetForegroundWindow() as isize }
}

pub fn selected_text(target: isize) -> Result<Option<String>> {
    if target == 0 || selection_target() != target {
        return Ok(None);
    }
    let _com = Apartment::new().ok_or("无法启动选区读取")?;
    // Run UI Automation on a bounded worker, outside the UI event loop.
    let read = || unsafe {
        let client: IUIAutomation2 =
            CoCreateInstance(&CUIAutomation8, None, CLSCTX_INPROC_SERVER).ok()?;
        client.SetConnectionTimeout(500).ok()?;
        client.SetTransactionTimeout(500).ok()?;
        let element = client.GetFocusedElement().ok()?;
        let text = selection_from(&element)?;
        let focused = client.GetFocusedElement().ok()?;
        if !client.CompareElements(&element, &focused).ok()?.as_bool() {
            return None;
        }
        Some(text)
    };
    let text = read();
    if selection_target() != target {
        return Ok(None);
    }
    Ok(text)
}

fn selection_from(element: &IUIAutomationElement) -> Option<String> {
    // A caret has an empty range. Never read the entire document or a
    // protected field. 10,001 UTF-16 units detect overlong selections.
    unsafe {
        if element.CurrentIsPassword().ok()?.as_bool() {
            return None;
        }
        let pattern: IUIAutomationTextPattern =
            element.GetCurrentPatternAs(UIA_TextPatternId).ok()?;
        let ranges = pattern.GetSelection().ok()?;
        if ranges.Length().ok()? != 1 {
            return None;
        }
        let text = ranges.GetElement(0).ok()?.GetText(10001).ok()?;
        Some(text.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{ptr::null_mut, sync::mpsc};
    use windows::Win32::Foundation::HWND;
    use windows_sys::Win32::UI::WindowsAndMessaging::*;

    #[test]
    #[ignore = "Requires the Windows desktop and UI Automation"]
    fn reads_only_selected_text_from_a_private_edit_control() {
        let _com = Apartment::new().unwrap();
        // The hidden Edit lives on its own message thread. UIA only sees
        // this test-owned HWND. This does not touch focus or the clipboard.
        let (send, recv) = mpsc::sync_channel(1);
        let owner = std::thread::spawn(move || unsafe {
            let hwnd = CreateWindowExW(
                0,
                windows_sys::core::w!("EDIT"),
                windows_sys::core::w!("before selected after"),
                WS_POPUP | ES_MULTILINE as u32,
                0,
                0,
                300,
                60,
                null_mut(),
                null_mut(),
                null_mut(),
                std::ptr::null(),
            );
            assert!(!hwnd.is_null());
            send.send(hwnd as isize).unwrap();
            let mut msg = MSG::default();
            while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 && msg.message != WM_CLOSE {
                DispatchMessageW(&msg);
            }
            DestroyWindow(hwnd);
        });
        let hwnd = recv
            .recv_timeout(std::time::Duration::from_secs(4))
            .unwrap() as *mut _;
        let (selected, empty) = unsafe {
            let client: IUIAutomation2 =
                CoCreateInstance(&CUIAutomation8, None, CLSCTX_INPROC_SERVER).unwrap();
            let el = client.ElementFromHandle(HWND(hwnd)).unwrap();
            const EM_SETSEL: u32 = 0x00b1;
            SendMessageW(hwnd, EM_SETSEL, 7, 15);
            let selected = selection_from(&el);
            SendMessageW(hwnd, EM_SETSEL, 2, 2);
            let empty = selection_from(&el);
            PostMessageW(hwnd, WM_CLOSE, 0, 0);
            (selected, empty)
        };
        owner.join().unwrap();
        assert_eq!(selected.as_deref(), Some("selected"));
        assert!(empty.as_deref().is_none_or(str::is_empty));
    }
}
