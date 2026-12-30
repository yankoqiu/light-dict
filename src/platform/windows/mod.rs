mod capture;
mod mouse;
mod overlay;
mod recognizer;
mod selection;
use crate::{Result, pick::*, speech::Accent};
pub use capture::{recognize, worker};
pub use mouse::{Hook, card, fit_expansion, resize_card, select, set_floating, watch};
pub use selection::{selected_text, selection_target};
use std::ptr::null_mut;
use windows::{
    Win32::{Media::Speech::*, System::Com::*, UI::Accessibility::*},
    core::BSTR,
};
use windows_sys::Win32::System::{DataExchange::*, Memory::*, Ole::*};

pub fn clipboard() -> Result<Option<String>> {
    // The global handle remains owned by the clipboard. Keep it locked only while copying.
    unsafe {
        if OpenClipboard(null_mut()) == 0 {
            return Err("剪贴板正忙，请重试");
        }
        let result = (|| {
            if IsClipboardFormatAvailable(13) == 0 {
                return Ok(None);
            }
            let handle = GetClipboardData(13);
            if handle.is_null() {
                return Err("读取剪贴板失败");
            }
            let len = GlobalSize(handle) / 2;
            if len == 0 || len > 65536 {
                return Err("剪贴板为空或内容过长");
            }
            let ptr = GlobalLock(handle) as *const u16;
            if ptr.is_null() {
                return Err("无法读取文本");
            }
            let buf = std::slice::from_raw_parts(ptr, len);
            let s = String::from_utf16(buf.split(|&c| c == 0).next().unwrap_or_default());
            GlobalUnlock(handle);
            s.map(Some).map_err(|_| "剪贴板文本编码错误")
        })();
        CloseClipboard();
        result
    }
}
struct Apartment;
impl Apartment {
    fn new() -> Option<Self> {
        // Called on a worker thread. Exactly one successful init per guard.
        unsafe {
            CoInitializeEx(None, COINIT_MULTITHREADED)
                .ok()
                .ok()
                .map(|_| Self)
        }
    }
}
impl Drop for Apartment {
    fn drop(&mut self) {
        unsafe { CoUninitialize() }
    }
}
fn voice(a: Accent, word: Option<&str>) -> Option<()> {
    let _com = Apartment::new()?;
    // All SAPI interfaces are released before this thread leaves its COM apartment.
    unsafe {
        let speaker: ISpeechVoice = CoCreateInstance(&SpVoice, None, CLSCTX_INPROC_SERVER).ok()?;
        let language = match a {
            Accent::Us => "Language=409",
            Accent::Uk => "Language=809",
        };
        let voices = speaker
            .GetVoices(&BSTR::from(language), &BSTR::new())
            .ok()?;
        let token = voices.Item(0).ok()?;
        if let Some(text) = word {
            speaker.putref_Voice(&token).ok()?;
            speaker
                .Speak(&BSTR::from(text), SpeechVoiceSpeakFlags(SPF_IS_NOT_XML.0))
                .ok()?;
        }
        Some(())
    }
}
pub fn voices() -> Vec<Accent> {
    [Accent::Us, Accent::Uk]
        .into_iter()
        .filter(|&a| voice(a, None).is_some())
        .collect()
}
pub fn speak(text: &str, a: Accent) -> Result<()> {
    voice(a, Some(text)).ok_or("未安装此口音的系统语音或播放失败")
}

fn accessible(p: Point) -> Option<String> {
    let _com = Apartment::new()?;
    // UIA may return the nearest character. Check the character rectangle before
    // expanding to a word so a click in whitespace is never snapped to a link.
    unsafe {
        let client: IUIAutomation =
            CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER).ok()?;
        let pt = windows::Win32::Foundation::POINT { x: p.x, y: p.y };
        let el = client.ElementFromPoint(pt).ok()?;
        let pattern: IUIAutomationTextPattern = el.GetCurrentPatternAs(UIA_TextPatternId).ok()?;
        let range = pattern.RangeFromPoint(pt).ok()?;
        range.ExpandToEnclosingUnit(TextUnit_Character).ok()?;
        if range.GetText(4).ok()?.to_string().trim().is_empty() {
            return None;
        }
        let bounds = range
            .GetBoundingRectangles()
            .ok()?
            .cast::<windows_sys::Win32::System::Com::SAFEARRAY>();
        if bounds.is_null() {
            return None;
        }
        let mut rect = [0f64; 4];
        let mut ok = SafeArrayGetElemsize(bounds) == 8 && SafeArrayGetDim(bounds) == 1;
        for (i, v) in rect.iter_mut().enumerate() {
            ok = ok && SafeArrayGetElement(bounds, &(i as i32), std::ptr::from_mut(v).cast()) >= 0;
        }
        SafeArrayDestroy(bounds);
        let [x, y, w, h] = rect;
        if !ok
            || !(x <= p.x as f64 && (p.x as f64) < x + w && y <= p.y as f64 && (p.y as f64) < y + h)
        {
            return None;
        }
        range.ExpandToEnclosingUnit(TextUnit_Word).ok()?;
        clean(&range.GetText(128).ok()?.to_string())
    }
}
