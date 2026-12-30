use crate::pick::{Point, Rect};
#[cfg(all(feature = "desktop", windows))]
pub mod windows;
#[cfg(all(feature = "desktop", windows))]
pub use windows as native;
#[cfg(all(feature = "desktop", target_os = "macos"))]
pub mod macos;
#[cfg(all(feature = "desktop", target_os = "macos"))]
pub use macos as native;

#[derive(Clone, Copy)]
pub enum CardAnchor {
    Word(Point),
    Region(Rect),
}

#[derive(Clone, Copy)]
pub enum Gesture {
    Pick(Point),
    Region(Rect),
    Dismiss,
}
pub fn place(screen: Rect, p: Point, w: i32, h: i32) -> Rect {
    fn axis(lo: i32, hi: i32, pos: i32, len: i32) -> i32 {
        let start = if pos + 14 + len <= hi {
            pos + 14
        } else {
            pos - 14 - len
        };
        start.clamp(lo, (hi - len).max(lo))
    }
    let x = axis(screen.left, screen.right, p.x, w);
    let y = axis(screen.top, screen.bottom, p.y, h);
    Rect::new(x, y, (x + w).min(screen.right), (y + h).min(screen.bottom))
}
