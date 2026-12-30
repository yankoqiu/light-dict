//! The mask is drawn from geometry only. The hook queues redraws and
//! the window thread composites at most one pending frame per monitor.
use crate::{
    Result,
    pick::{Point, Rect},
    region::{adjacent, crop, validate},
};
use std::{
    ptr::{null, null_mut},
    sync::OnceLock,
};
use windows_sys::{
    Win32::{
        Foundation::*,
        Graphics::Gdi::*,
        System::LibraryLoader::GetModuleHandleW,
        UI::{HiDpi::*, WindowsAndMessaging::*},
    },
    core::w,
};

const CLASS: *const u16 = w!("LightDict.Capture");
const ERROR: &str = "无法显示框选工具，请重试";
const MASK: u32 = 0x56050810; // Premultiplied navy at 34% opacity.
const PAPER: u32 = 0xff192231;

pub(super) struct Overlay {
    layers: Vec<Layer>,
    start: Option<Point>,
    pointer: Point,
    retry: Option<&'static str>,
    accent: u32,
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct Frame {
    selection: Option<Rect>,
    // Only the display under the pointer gets a hint.
    hint: bool,
    bottom: bool,
    retry: Option<&'static str>,
}

unsafe extern "system" fn monitor(m: HMONITOR, _: HDC, r: *mut RECT, data: LPARAM) -> i32 {
    // EnumDisplayMonitors calls synchronously, with physical desktop coordinates.
    unsafe {
        let outputs = &mut *(data as *mut Vec<(Rect, u32)>);
        let r = *r;
        let (mut dx, mut dy) = (96, 96);
        let _ = GetDpiForMonitor(m, MDT_EFFECTIVE_DPI, &mut dx, &mut dy);
        outputs.push((
            Rect::new(r.left, r.top, r.right, r.bottom),
            dx.clamp(96, 480),
        ));
    }
    1
}

unsafe extern "system" fn window_proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    unsafe {
        match msg {
            WM_PAINT => {
                let mut ps = PAINTSTRUCT::default();
                BeginPaint(hwnd, &mut ps);
                EndPaint(hwnd, &ps);
                super::mouse::paint(hwnd);
                0
            }
            WM_MOUSEACTIVATE => MA_NOACTIVATE as isize,
            WM_ERASEBKGND => 1,
            _ => DefWindowProcW(hwnd, msg, wp, lp),
        }
    }
}

impl Overlay {
    fn register() -> Result<()> {
        static REGISTERED: OnceLock<bool> = OnceLock::new();
        let ok = REGISTERED.get_or_init(|| unsafe {
            RegisterClassW(&WNDCLASSW {
                lpfnWndProc: Some(window_proc),
                hInstance: GetModuleHandleW(null()),
                lpszClassName: CLASS,
                hCursor: LoadCursorW(null_mut(), IDC_CROSS),
                ..Default::default()
            }) != 0
        });
        if *ok { Ok(()) } else { Err(ERROR) }
    }
    pub(super) fn open(color: u32) -> Result<Self> {
        Self::register()?;
        let mut monitors: Vec<(Rect, u32)> = vec![];
        let mut pos = POINT::default();
        // All windows and bitmaps are owned and dropped on the UI thread.
        unsafe {
            if EnumDisplayMonitors(
                null_mut(),
                null(),
                Some(monitor),
                std::ptr::addr_of_mut!(monitors) as isize,
            ) == 0
                || monitors.is_empty()
            {
                return Err(ERROR);
            }
            GetCursorPos(&mut pos);
        }
        let layers = monitors
            .into_iter()
            .map(|(screen, dpi)| Layer::new(screen, dpi))
            .collect::<Result<Vec<_>>>()?;
        let mut overlay = Self {
            layers,
            start: None,
            pointer: Point { x: pos.x, y: pos.y },
            retry: None,
            accent: 0xff000000 | (color & 0xffffff),
        };
        overlay.update();
        for layer in &mut overlay.layers {
            layer.draw(overlay.accent)?;
            unsafe {
                ShowWindow(layer.hwnd, SW_SHOWNOACTIVATE);
            }
        }
        Ok(overlay)
    }

    pub(super) fn press(&mut self, p: Point) {
        self.start = Some(p);
        self.retry = None;
        self.move_to(p);
    }
    pub(super) fn move_to(&mut self, p: Point) {
        self.pointer = p;
        self.update();
    }
    pub(super) fn finish(&mut self, p: Point) -> Option<Rect> {
        let a = self.start.take()?;
        let r = Rect::new(a.x, a.y, p.x, p.y);
        if let Err(msg) = validate(r) {
            self.retry = Some(msg);
            self.move_to(p);
            return None;
        }
        Some(r)
    }

    fn update(&mut self) {
        let p = self.pointer;
        let rect = self.start.map(|a| Rect::new(a.x, a.y, p.x, p.y));
        for l in &mut self.layers {
            let screen = l.canvas.screen;
            let hint = screen.contains(p);
            let pad = l.canvas.px(10);
            let close_to_hint = (p.x - (screen.left + screen.right) / 2).abs() < l.canvas.px(175)
                && p.y - screen.top < l.canvas.px(90);
            let frame = Frame {
                selection: rect.filter(|r| crop(expand(*r, pad), screen).is_some()),
                hint,
                bottom: hint && rect.is_none() && close_to_hint,
                retry: self.retry,
            };
            if l.next != Some(frame) {
                l.next = Some(frame);
                // WM_PAINT coalesces mouse moves. Never draw or read pixels inside WH_MOUSE_LL.
                unsafe {
                    InvalidateRect(l.hwnd, null(), 0);
                }
            }
        }
    }

    pub(super) fn paint(&mut self, hwnd: HWND) -> Result<()> {
        if let Some(l) = self.layers.iter_mut().find(|l| l.hwnd == hwnd) {
            l.draw(self.accent)?;
        }
        Ok(())
    }
}

struct Layer {
    hwnd: HWND,
    canvas: Canvas,
    next: Option<Frame>,
    drawn: Option<Frame>,
}
impl Drop for Layer {
    fn drop(&mut self) {
        unsafe {
            DestroyWindow(self.hwnd);
        }
    }
}
impl Layer {
    fn new(screen: Rect, dpi: u32) -> Result<Self> {
        let canvas = Canvas::new(screen, dpi)?;
        let hwnd = unsafe {
            CreateWindowExW(
                WS_EX_LAYERED | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
                CLASS,
                null(),
                WS_POPUP,
                screen.left,
                screen.top,
                screen.width() as i32,
                screen.height() as i32,
                null_mut(),
                null_mut(),
                GetModuleHandleW(null()),
                null(),
            )
        };
        if hwnd.is_null() {
            return Err(ERROR);
        }
        Ok(Self {
            hwnd,
            canvas,
            next: None,
            drawn: None,
        })
    }
    fn draw(&mut self, accent: u32) -> Result<()> {
        if self.drawn == self.next {
            return Ok(());
        }
        let frame = self.next.ok_or(ERROR)?;
        self.canvas.render(frame, accent);
        let r = self.canvas.screen;
        let dest = POINT {
            x: r.left,
            y: r.top,
        };
        let size = SIZE {
            cx: r.width() as i32,
            cy: r.height() as i32,
        };
        let blend = BLENDFUNCTION {
            BlendOp: AC_SRC_OVER as u8,
            BlendFlags: 0,
            SourceConstantAlpha: 255,
            AlphaFormat: AC_SRC_ALPHA as u8,
        };
        if unsafe {
            UpdateLayeredWindow(
                self.hwnd,
                null_mut(),
                &dest,
                &size,
                self.canvas.dc,
                &POINT::default(),
                0,
                &blend,
                ULW_ALPHA,
            )
        } == 0
        {
            return Err(ERROR);
        }
        self.drawn = Some(frame);
        Ok(())
    }
}

fn expand(r: Rect, n: i32) -> Rect {
    Rect::new(r.left - n, r.top - n, r.right + n, r.bottom + n)
}

// A top-down BGRA mask, with GDI used only for antialiased type.
struct Canvas {
    screen: Rect,
    dpi: u32,
    dc: HDC,
    bitmap: HBITMAP,
    previous: HGDIOBJ,
    pixels: *mut u32,
}
impl Drop for Canvas {
    fn drop(&mut self) {
        unsafe {
            SelectObject(self.dc, self.previous);
            DeleteObject(self.bitmap);
            DeleteDC(self.dc);
        }
    }
}
impl Canvas {
    fn new(screen: Rect, dpi: u32) -> Result<Self> {
        let mut info = BITMAPINFO::default();
        info.bmiHeader.biSize = std::mem::size_of::<BITMAPINFOHEADER>() as u32;
        info.bmiHeader.biWidth = screen.width() as i32;
        info.bmiHeader.biHeight = -(screen.height() as i32);
        info.bmiHeader.biPlanes = 1;
        info.bmiHeader.biBitCount = 32;
        let mut bits = null_mut();
        unsafe {
            let dc = CreateCompatibleDC(null_mut());
            if dc.is_null() {
                return Err(ERROR);
            }
            let bitmap = CreateDIBSection(dc, &info, DIB_RGB_COLORS, &mut bits, null_mut(), 0);
            let previous = SelectObject(dc, bitmap);
            if bitmap.is_null() || bits.is_null() || previous.is_null() {
                DeleteDC(dc);
                if !bitmap.is_null() {
                    DeleteObject(bitmap);
                }
                return Err(ERROR);
            }
            SetBkMode(dc, TRANSPARENT as i32);
            Ok(Self {
                screen,
                dpi,
                dc,
                bitmap,
                previous,
                pixels: bits.cast(),
            })
        }
    }
    fn px(&self, n: i32) -> i32 {
        (n * self.dpi as i32 + 48) / 96
    }
    fn pixels(&mut self) -> &mut [u32] {
        // The selected 32-bit DIB is tightly packed and remains alive
        // throughout this borrow. GDI writes are flushed in label().
        unsafe {
            std::slice::from_raw_parts_mut(
                self.pixels,
                self.screen.width() as usize * self.screen.height() as usize,
            )
        }
    }
    fn fill(&mut self, r: Rect, color: u32) {
        let s = self.screen;
        let Some(r) = crop(r, s) else { return };
        let stride = s.width() as usize;
        let offset = (r.left - s.left) as usize;
        let pixels = self.pixels();
        for y in r.top - s.top..r.bottom - s.top {
            let index = y as usize * stride + offset;
            pixels[index..index + r.width() as usize].fill(color);
        }
    }

    // Round just the ends. The fill is opaque so GDI text can be composited
    // without subpixel fringes on both dark and light desktop backgrounds.
    fn pill(&mut self, r: Rect, radius: i32, color: u32) {
        let radius = radius
            .min((r.width() / 2) as i32)
            .min((r.height() / 2) as i32);
        self.fill(
            Rect::new(r.left, r.top + radius, r.right, r.bottom - radius),
            color,
        );
        for y in 0..radius {
            let dy = (radius - y) as f32 - 0.5;
            let inset =
                (radius as f32 - ((radius * radius) as f32 - dy * dy).sqrt()).round() as i32;
            for top in [r.top + y, r.bottom - 1 - y] {
                self.fill(
                    Rect::new(r.left + inset, top, r.right - inset, top + 1),
                    color,
                );
            }
        }
    }
    fn label(&mut self, r: Rect, text: &str, size: i32, weight: i32, color: u32) {
        let Some(r) = crop(r, self.screen) else {
            return;
        };
        let s = self.screen;
        let mut local = RECT {
            left: r.left - s.left,
            top: r.top - s.top,
            right: r.right - s.left,
            bottom: r.bottom - s.top,
        };
        let utf16: Vec<u16> = text.encode_utf16().collect();
        unsafe {
            let font = CreateFontW(
                -self.px(size),
                0,
                0,
                0,
                weight,
                0,
                0,
                0,
                DEFAULT_CHARSET as u32,
                0,
                0,
                ANTIALIASED_QUALITY as u32,
                0,
                w!("Microsoft YaHei UI"),
            );
            let old = SelectObject(self.dc, font);
            SetTextColor(self.dc, color.swap_bytes() >> 8);
            DrawTextW(
                self.dc,
                utf16.as_ptr(),
                utf16.len() as i32,
                &mut local,
                DT_SINGLELINE | DT_CENTER | DT_VCENTER | DT_NOPREFIX,
            );
            SelectObject(self.dc, old);
            DeleteObject(font);
            GdiFlush();
        }
        // DrawTextW clears destination alpha under glyphs.
        let pixels = self.pixels();
        let stride = s.width() as usize;
        for y in local.top..local.bottom {
            let start = y as usize * stride;
            for p in &mut pixels[start + local.left as usize..start + local.right as usize] {
                *p |= 0xff000000;
            }
        }
    }
    fn corners(&mut self, r: Rect, len: i32, t: i32, color: u32) {
        for (x, dx) in [(r.left, 1), (r.right, -1)] {
            for (y, dy) in [(r.top, 1), (r.bottom, -1)] {
                self.fill(Rect::new(x, y, x + len * dx, y + t * dy), color);
                self.fill(Rect::new(x, y, x + t * dx, y + len * dy), color);
            }
        }
    }
    fn render(&mut self, frame: Frame, accent: u32) {
        self.pixels().fill(MASK);
        let s = self.screen;
        let unit = self.px(1);
        if let Some(r) = frame.selection {
            let outside = expand(r, self.px(2));
            self.fill(expand(outside, unit), 0x50000000);
            self.fill(outside, accent);
            self.corners(expand(outside, unit), self.px(11), self.px(2), 0xffffffff);
            // Alpha 1 keeps the cursor and pointer hit testing inside the hole.
            self.fill(r, 0x01000000);
        }
        if !frame.hint {
            return;
        }
        let pad = self.px(8);
        if let Some(r) = frame.selection {
            let Some(clip) = crop(r, s) else { return };
            let badge = adjacent(s, clip, self.px(184), self.px(30), self.px(10));
            if crop(badge, clip).is_some() {
                return;
            }
            let mid = badge.left + self.px(106);
            let cy = (badge.top + badge.bottom) / 2;
            self.pill(badge, self.px(9), PAPER);
            self.fill(Rect::new(mid, cy - pad, mid + unit, cy + pad), 0xff445066);
            let text = format!("{} × {}", r.width(), r.height());
            self.label(
                Rect::new(
                    badge.left + pad,
                    badge.top + unit,
                    mid - pad,
                    badge.bottom - unit,
                ),
                &text,
                12,
                600,
                0xffffff,
            );
            let (hint, color) = if validate(r).is_ok() {
                ("松开识别", 0xaad9ff)
            } else {
                ("调整范围", 0xffcf90)
            };
            self.label(
                Rect::new(
                    mid + pad,
                    badge.top + unit,
                    badge.right - pad,
                    badge.bottom - unit,
                ),
                hint,
                12,
                400,
                color,
            );
        } else {
            let cx = (s.left + s.right) / 2;
            let cy = if frame.bottom {
                s.bottom - self.px(46)
            } else {
                s.top + self.px(46)
            };
            let dpi = self.dpi;
            let at = |x: i32, y: i32, w: i32, h: i32| {
                let scale = dpi as f32 / 96.;
                let n = |v: i32| (v as f32 * scale).round() as i32;
                Rect::new(cx + n(x), cy + n(y), cx + n(x + w), cy + n(y + h))
            };
            let px = |x| (x * dpi as i32 + 48) / 96;
            self.pill(at(-153, -21, 306, 42), px(14), PAPER);
            self.corners(at(-137, -8, 16, 16), px(5), px(2), 0xff8bcaff);
            self.fill(at(-134, -1, 10, 2), 0xff8bcaff);
            self.label(
                at(-117, -14, 164, 28),
                frame.retry.unwrap_or("拖动框选文字，松开识别"),
                13,
                500,
                0xf6f9ff,
            );
            self.fill(at(52, -9, 1, 18), 0xff445066);
            self.pill(at(66, -11, 33, 22), px(6), 0xff364257);
            self.label(at(69, -9, 27, 18), "Esc", 11, 500, 0xe9f1fc);
            self.label(at(104, -12, 35, 24), "取消", 12, 400, 0xbfcde1);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[ignore = "Exercises a hidden layered test window on Windows"]
    fn capture_preview_drag() {
        Overlay::register().unwrap();
        let screen = Rect::new(0, 0, 800, 450);
        let mut overlay = Overlay {
            layers: vec![Layer::new(screen, 96).unwrap()],
            start: None,
            pointer: Point::default(),
            retry: None,
            accent: 0xff1669df,
        };
        let hwnd = overlay.layers[0].hwnd;
        let a = Point { x: 600, y: 300 };
        let b = Point { x: 130, y: 180 };
        overlay.press(a);
        assert!(overlay.finish(a).is_none());
        assert!(overlay.retry.is_some());
        overlay.paint(hwnd).unwrap();
        overlay.press(a);
        overlay.move_to(b);
        overlay.paint(hwnd).unwrap();
        assert!(overlay.retry.is_none());
        assert_eq!(overlay.finish(b), Some(Rect::new(130, 180, 600, 300)));
        assert_eq!(unsafe { IsWindowVisible(hwnd) }, 0);
    }

    #[test]
    #[ignore = "Renders a private DIB using Windows fonts, never captures the desktop"]
    fn capture_preview() {
        let screen = Rect::new(-1100, -100, 100, 530);
        let area = Rect::new(-937, 151, -64, 282);
        let mut c = Canvas::new(screen, 144).unwrap();
        c.pixels().fill(0xfff8faff);
        c.pill(Rect::new(-1006, -20, 6, 465), 23, 0xffffffff);
        c.label(
            Rect::new(-977, 30, -23, 90),
            "Reading notes",
            20,
            600,
            0x15243d,
        );
        c.label(
            Rect::new(-937, 163, -64, 216),
            "Reading gives us somewhere to go",
            20,
            400,
            0x15243d,
        );
        c.label(
            Rect::new(-937, 216, -64, 269),
            "when we have to stay where we are.",
            20,
            400,
            0x15243d,
        );
        c.label(
            Rect::new(-937, 340, -64, 389),
            "Chapter 2     /     A quiet morning",
            14,
            400,
            0x44516c,
        );
        let paper = c.pixels().to_vec();
        for (page, selection) in [(43, None), (44, Some(area))] {
            c.render(
                Frame {
                    selection,
                    hint: true,
                    bottom: false,
                    retry: None,
                },
                0xff1669df,
            );
            let pixels = c.pixels();
            assert_eq!(pixels[0], MASK);
            let center = pixels[315 * 1200 + 600];
            assert_eq!(
                center,
                if selection.is_some() {
                    0x01000000
                } else {
                    MASK
                }
            );
            let mut preview = image::RgbImage::new(screen.width(), screen.height());
            for ((dest, &overlay), &bg) in preview.pixels_mut().zip(pixels.iter()).zip(&paper) {
                let channel = |i: u32| {
                    (((overlay >> i) & 255) + ((bg >> i) & 255) * (255 - (overlay >> 24)) / 255)
                        as u8
                };
                *dest = image::Rgb([channel(16), channel(8), channel(0)]);
            }
            preview.save(format!("target/preview-{page}.png")).unwrap();
        }
    }
}
