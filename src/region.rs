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
