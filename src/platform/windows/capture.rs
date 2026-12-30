use super::recognizer::{Recognizer, line_bounds, single_line};
use crate::{Result, ocr_worker::checked_len, pick::*, platform::Gesture, region::crop};
use std::cell::OnceCell;
use std::{
    io::{self, Read, Write},
    os::windows::process::CommandExt,
    process::{Child, Command, Stdio},
    ptr::null_mut,
    sync::{Mutex, mpsc},
    time::{Duration, Instant},
};
use windows::{
    Globalization::Language,
    Graphics::Imaging::{BitmapPixelFormat, SoftwareBitmap},
    Media::Ocr::OcrEngine,
    Storage::Streams::DataWriter,
    core::HSTRING,
};
use windows_sys::Win32::{Graphics::Gdi::*, UI::WindowsAndMessaging::*};
const ERR: &str = "本机识别失败，请检查 OCR 语言包与应用包标识，或手动输入";
const EMPTY: &str = "没有识别到文字，请重新框选或手动输入";

pub fn recognize(
    g: Gesture,
    id: u64,
    current: &std::sync::atomic::AtomicU64,
    ready: impl FnOnce(),
) -> Result<String> {
    let (r, point) = match g {
        Gesture::Pick(p) => {
            let (tx, rx) = mpsc::sync_channel(1);
            std::thread::spawn(move || {
                let _ = tx.send(super::accessible(p));
            });
            if let Ok(Some(word)) = rx.recv_timeout(Duration::from_millis(120)) {
                return Ok(word);
            }
            (Rect::new(p.x - 170, p.y - 48, p.x + 170, p.y + 48), Some(p))
        }
        Gesture::Region(r) => (r, None),
        _ => return Err(EMPTY),
    };
    // The current desktop origin may be negative on secondary monitors.
    let screen = unsafe {
        let x = GetSystemMetrics(SM_XVIRTUALSCREEN);
        let y = GetSystemMetrics(SM_YVIRTUALSCREEN);
        Rect::new(
            x,
            y,
            x + GetSystemMetrics(SM_CXVIRTUALSCREEN),
            y + GetSystemMetrics(SM_CYVIRTUALSCREEN),
        )
    };
    let r = crop(r, screen).ok_or(EMPTY)?;
    if current.load(std::sync::atomic::Ordering::Acquire) != id {
        return Err("已取消");
    }
    let pixels = grab(r)?;
    if point.is_none() {
        ready();
    }
    if current.load(std::sync::atomic::Ordering::Acquire) != id {
        return Err("已取消");
    }
    let header = [
        id,
        r.width() as u64,
        r.height() as u64,
        r.width() as u64 * 4,
        point.is_some() as u64,
    ];
    let result = send(header, &pixels)?;
    drop(pixels);
    if let Some(p) = point {
        hit_test(
            &result.words,
            p,
            Point {
                x: r.left,
                y: r.top,
            },
            1.,
        )
        .ok_or("未可靠识别单词，请手动校正或安装英语 OCR 组件")
    } else if result.text.trim().is_empty() {
        Err(EMPTY)
    } else {
        Ok(result.text)
    }
}

fn grab(r: Rect) -> Result<Vec<u8>> {
    let w = r.width();
    let h = r.height();
    let mut bytes = vec![0; checked_len(w, h, w.saturating_mul(4))?];
    // Select back the previous object before reading and destroying the bitmap.
    // A negative biHeight requests top-down rows, matching the OCR coordinates.
    unsafe {
        let screen = GetDC(null_mut());
        if screen.is_null() {
            return Err(ERR);
        }
        let dc = CreateCompatibleDC(screen);
        let bmp = CreateCompatibleBitmap(screen, w as i32, h as i32);
        let mut ok = false;
        if !bmp.is_null() && !dc.is_null() {
            let old = SelectObject(dc, bmp);
            let copied = BitBlt(dc, 0, 0, w as i32, h as i32, screen, r.left, r.top, SRCCOPY);
            SelectObject(dc, old);
            let mut info = BITMAPINFO::default();
            info.bmiHeader.biSize = std::mem::size_of::<BITMAPINFOHEADER>() as u32;
            info.bmiHeader.biWidth = w as i32;
            info.bmiHeader.biHeight = -(h as i32);
            info.bmiHeader.biPlanes = 1;
            info.bmiHeader.biBitCount = 32;
            ok = copied != 0
                && GetDIBits(
                    dc,
                    bmp,
                    0,
                    h,
                    bytes.as_mut_ptr().cast(),
                    &mut info,
                    DIB_RGB_COLORS,
                ) == h as i32;
        }
        if !bmp.is_null() {
            DeleteObject(bmp);
        }
        if !dc.is_null() {
            DeleteDC(dc);
        }
        ReleaseDC(null_mut(), screen);
        if !ok {
            return Err(ERR);
        }
    }
    for b in bytes.as_chunks_mut::<4>().0 {
        b[3] = 255
    }
    Ok(bytes)
}

#[derive(serde::Serialize, serde::Deserialize)]
struct Output {
    id: u64,
    text: String,
    words: Vec<Word>,
}
static PROCESS: Mutex<Option<(Child, Instant)>> = Mutex::new(None);
fn send(header: [u64; 5], pixels: &[u8]) -> Result<Output> {
    let mut slot = PROCESS.lock().map_err(|_| ERR)?;
    if let Some((child, t)) = slot.as_mut()
        && (t.elapsed() > Duration::from_secs(28) || child.try_wait().ok().flatten().is_some())
    {
        let _ = child.kill();
        let _ = child.wait();
        *slot = None;
    }
    if slot.is_none() {
        let child = Command::new(std::env::current_exe().map_err(|_| ERR)?)
            .arg("--ocr-worker")
            .creation_flags(0x08000000) // CREATE_NO_WINDOW, even for console builds.
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|_| ERR)?;
        *slot = Some((child, Instant::now()));
    }
    let (child, t) = slot.as_mut().ok_or(ERR)?;
    let exchange = || -> Option<Output> {
        let input = child.stdin.as_mut()?;
        for n in header {
            input.write_all(&n.to_le_bytes()).ok()?
        }
        input.write_all(pixels).ok()?;
        input.flush().ok()?;
        let out = child.stdout.as_mut()?;
        let mut len = [0; 4];
        out.read_exact(&mut len).ok()?;
        let n = u32::from_le_bytes(len) as usize;
        if n == 0 || n > 4 * 1024 * 1024 {
            return None;
        }
        let mut reply = vec![0; n];
        out.read_exact(&mut reply).ok()?;
        serde_json::from_slice(&reply).ok()
    };
    let mut exchange = exchange;
    let result = exchange().filter(|v| v.id == header[0]);
    *t = Instant::now();
    if result.is_none() {
        let _ = child.kill();
        let _ = child.wait();
        *slot = None;
    }
    result.ok_or(ERR)
}

fn receive() -> Option<([u64; 5], Vec<u8>)> {
    let mut input = io::stdin().lock();
    let mut header = [0; 5];
    for n in &mut header {
        let mut b = [0; 8];
        input.read_exact(&mut b).ok()?;
        *n = u64::from_le_bytes(b);
    }
    let mut pixels = vec![
        0;
        checked_len(
            header[1].try_into().ok()?,
            header[2].try_into().ok()?,
            header[3].try_into().ok()?
        )
        .ok()?
    ];
    input.read_exact(&mut pixels).ok()?;
    Some((header, pixels))
}
pub fn worker() {
    let Some(_com) = super::Apartment::new() else {
        return;
    };
    let (tx, rx) = mpsc::sync_channel(1);
    std::thread::spawn(move || {
        while let Some(v) = receive() {
            if tx.send(v).is_err() {
                break;
            }
        }
    });
    let recognizer = OnceCell::new();
    while let Ok((h, pixels)) = rx.recv_timeout(Duration::from_secs(30)) {
        let result = ocr(h, pixels, &recognizer)
            .ok()
            .and_then(|v| serde_json::to_vec(&v).ok())
            .unwrap_or_default();
        let mut out = io::stdout().lock();
        if out
            .write_all(&(result.len() as u32).to_le_bytes())
            .and_then(|_| out.write_all(&result))
            .and_then(|_| out.flush())
            .is_err()
        {
            break;
        }
    }
}
// A short line can be too small for the local OCR engine even when it is
// legible. Add breathing room using the crop's own background. Never read
// outside the selection or change the coordinate system used by Alt+click.
fn prepare_region(w: u32, h: u32, pixels: Vec<u8>, max: u32) -> (u32, u32, Vec<u8>) {
    use image::{
        RgbaImage,
        imageops::{self, FilterType},
    };
    if h > 220 || w > 1600 || w * 2 + 32 > max || h * 2 + 32 > max {
        return (w, h, pixels);
    }
    // BGRA channel order is preserved by the channel-independent resize.
    let input = RgbaImage::from_raw(w, h, pixels).expect("validated BGRA dimensions");
    let (sw, sh) = (w * 2, h * 2);
    let scaled = imageops::resize(&input, sw, sh, FilterType::CatmullRom);
    let width = (sw + 32).max(80).min(max);
    let height = (sh + 32).max(72).min(max);
    let mut output = RgbaImage::from_pixel(width, height, *input.get_pixel(0, 0));
    imageops::replace(
        &mut output,
        &scaled,
        ((width - sw) / 2).into(),
        ((height - sh) / 2).into(),
    );
    (width, height, output.into_raw())
}

fn ocr(
    [id, w, h, _, pick]: [u64; 5],
    pixels: Vec<u8>,
    recognizer: &OnceCell<Option<Recognizer>>,
) -> windows::core::Result<Output> {
    let max = OcrEngine::MaxImageDimension()? as u64;
    if w > max || h > max {
        return Err(windows::core::Error::from_hresult(windows::core::HRESULT(
            -1,
        )));
    }
    let (w, h, pixels) = if pick == 0 {
        prepare_region(w as u32, h as u32, pixels, max as u32)
    } else {
        (w as u32, h as u32, pixels)
    };
    let writer = DataWriter::new()?;
    writer.WriteBytes(&pixels)?;
    let bitmap = SoftwareBitmap::CreateCopyFromBuffer(
        &writer.DetachBuffer()?,
        BitmapPixelFormat::Bgra8,
        w as i32,
        h as i32,
    )?;
    let lang =
        Language::CreateLanguage(&HSTRING::from(if pick == 1 { "en-US" } else { "zh-Hans" }))?;
    let engine = if OcrEngine::IsLanguageSupported(&lang)? {
        OcrEngine::TryCreateFromLanguage(&lang)?
    } else {
        OcrEngine::TryCreateFromUserProfileLanguages()?
    };
    let data = engine.RecognizeAsync(&bitmap)?.join()?;
    bitmap.Close()?;
    let mut words = vec![];
    let mut lines = vec![];
    let detected = data.Lines()?;
    let band = if pick == 0 && detected.Size()? <= 1 {
        single_line(&pixels, w, h)
    } else {
        None
    };
    let refine = |rect| {
        recognizer
            .get_or_init(|| Recognizer::new().ok())
            .as_ref()?
            .read(&pixels, w, h, rect)
            .map(|text| crate::region::clean_line(&text))
    };
    for line in detected {
        for word in line.Words()? {
            let b = word.BoundingRect()?;
            words.push(Word {
                text: word.Text()?.to_string(),
                bounds: Rect::new(
                    b.X as i32,
                    b.Y as i32,
                    (b.X + b.Width).ceil() as i32,
                    (b.Y + b.Height).ceil() as i32,
                ),
            });
        }
        if pick == 0 {
            let text = line.Text()?.to_string();
            // Bound the extra work on long documents. Keep native OCR for
            // unsupported systems, uncertain results, and excess lines.
            let improved = if lines.len() < 16 {
                band.or_else(|| line_bounds(&words)).and_then(refine)
            } else {
                None
            };
            lines.push(improved.unwrap_or_else(|| assemble_line(&text, &words)));
            words.clear();
        }
    }
    if lines.is_empty()
        && let Some(text) = band.and_then(refine)
    {
        lines.push(text);
    }
    Ok(Output {
        id,
        text: lines.join("\n"),
        words,
    })
}

// The Chinese engine sometimes splits Latin runs into multiple tokens.
// Trust its full text when token spacing is ambiguous or the line is rotated.
fn assemble_line(text: &str, words: &[Word]) -> String {
    if words.len() < 2 || !text.split(' ').eq(words.iter().map(|w| w.text.as_str())) {
        return crate::region::clean_line(text);
    }
    let mut out = words[0].text.clone();
    for pair in words.windows(2) {
        let (a, b) = (&pair[0], &pair[1]);
        let gap = b.bounds.left - a.bounds.right;
        let height = a.bounds.height().max(b.bounds.height()) as i32;
        let letter = |c: char| c.is_ascii_alphabetic();
        if gap < 0 || gap * 5 > height || !a.text.ends_with(letter) || !b.text.starts_with(letter) {
            out.push(' ');
        }
        out.push_str(&b.text);
    }
    crate::region::clean_line(&out)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn preserve_word_boundaries_when_repairing_fragmented_english() {
        let word = |s: &str, x, w| Word {
            text: s.into(),
            bounds: Rect::new(x, 0, x + w, 20),
        };
        let words = [
            word("next", 0, 42),
            word("cha", 52, 32),
            word("pter", 87, 46),
        ];
        assert_eq!(assemble_line("next cha pter", &words), "next chapter");
        assert_eq!(assemble_line("next chapter!", &words), "next chapter!");
    }

    #[test]
    fn tight_regions_get_padding_from_their_own_pixels() {
        let source = [44, 21, 10, 255].repeat(90 * 18);
        let (w, h, bgra) = prepare_region(90, 18, source.clone(), 4096);
        assert_eq!((w, h), (212, 72));
        assert_eq!(bgra.len(), (w * h * 4) as usize);
        assert_eq!(bgra[..4], source[..4]);
        assert_eq!(
            prepare_region(90, 18, source.clone(), 100),
            (90, 18, source)
        );
    }
}
