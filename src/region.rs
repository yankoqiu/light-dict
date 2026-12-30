use crate::pick::Rect;
pub fn crop(region: Rect, screen: Rect) -> Option<Rect> {
    let r = Rect {
        left: region.left.max(screen.left),
        top: region.top.max(screen.top),
        right: region.right.min(screen.right),
        bottom: region.bottom.min(screen.bottom),
    };
    (r.left < r.right && r.top < r.bottom).then_some(r)
}

/// Never discard the selection tool on a stray click or a very narrow drag.
pub fn validate(r: Rect) -> crate::Result<()> {
    if r.width() < 6 || r.height() < 6 {
        return Err("选区太小，请重新拖动");
    }
    crate::ocr_worker::checked_len(r.width(), r.height(), r.width().saturating_mul(4))
        .map(|_| ())
        .map_err(|_| "选区过大，请缩小范围")
}

/// Prefer a spot below the text, then above or beside it. Coordinates
/// (including the gap) must all use the same monitor's units.
pub fn adjacent(screen: Rect, r: Rect, width: i32, height: i32, gap: i32) -> Rect {
    let w = width.min(screen.width() as i32);
    let h = height.min(screen.height() as i32);
    let x = r.left.clamp(screen.left, screen.right - w);
    let y = r.top.clamp(screen.top, screen.bottom - h);
    let (left, top) = if r.bottom + gap + h <= screen.bottom {
        (x, r.bottom + gap)
    } else if r.top - gap - h >= screen.top {
        (x, r.top - gap - h)
    } else if r.right + gap + w <= screen.right {
        (r.right + gap, y)
    } else if r.left - gap - w >= screen.left {
        (r.left - gap - w, y)
    } else if screen.bottom - r.bottom >= r.top - screen.top {
        (x, screen.bottom - h)
    } else {
        (x, screen.top)
    };
    Rect::new(left, top, left + w, top + h)
}

/// An explicit editing action. Keep paragraph breaks, punctuation and
/// hyphens, and don't introduce spaces in Chinese text.
pub fn join_lines(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut paragraph = false;
    for line in text.lines().map(str::trim) {
        let Some(first) = line.chars().next() else {
            paragraph = true;
            continue;
        };
        if let Some(last) = out.chars().next_back() {
            if paragraph {
                out.push_str("\n\n");
            } else if !crate::query::is_han(first)
                && !crate::query::is_han(last)
                && !"-—/（([“，。、；：？！".contains(last)
                && !",.!?;:，。、；：？！)）]”".contains(first)
            {
                out.push(' ');
            }
        }
        out.push_str(line);
        paragraph = false;
    }
    out
}

/// Some OCR engines emit spaces at every token boundary, including before
/// punctuation. Only correct full-width commas in unambiguously Latin text.
pub fn clean_line(text: &str) -> String {
    let cjk = |c: char| crate::query::is_han(c) || "。！？；：，、（）《》「」“”".contains(c);
    let latin = !text.chars().any(crate::query::is_han);
    let mut out = String::with_capacity(text.len());
    let mut pending = false;
    for c in text.trim().chars() {
        if matches!(c, ' ' | '　' | '\u{a0}') {
            pending = true;
            continue;
        }
        if latin && matches!(c, '，' | ',') && out.ends_with(|p: char| p.is_ascii_alphabetic()) {
            out.push(',');
            // Move a misplaced space to the right, leaving numbers and
            // space-free ASCII expressions (function calls, URLs) alone.
            pending |= c == '，';
            continue;
        }
        if pending
            && !",.!?;:)]，。！？；：、）》」”".contains(c)
            && !(cjk(c) && out.ends_with(cjk))
        {
            out.push(' ');
        }
        out.push(c);
        pending = false;
    }
    out
}
