#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Point {
    pub x: i32,
    pub y: i32,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Rect {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}
impl Rect {
    pub fn new(x: i32, y: i32, a: i32, b: i32) -> Self {
        Self {
            left: x.min(a),
            top: y.min(b),
            right: x.max(a),
            bottom: y.max(b),
        }
    }
    pub fn contains(&self, p: Point) -> bool {
        p.x >= self.left && p.x < self.right && p.y >= self.top && p.y < self.bottom
    }
    pub fn width(&self) -> u32 {
        self.right.abs_diff(self.left)
    }
    pub fn height(&self) -> u32 {
        self.bottom.abs_diff(self.top)
    }
}

#[derive(serde::Serialize, serde::Deserialize)]
pub struct Word {
    pub text: String,
    pub bounds: Rect,
}
pub fn clean(s: &str) -> Option<String> {
    let word = s.trim_matches(|c: char| !c.is_alphanumeric());
    (!word.is_empty()
        && word.chars().count() <= 80
        && word.chars().all(|c| {
            c.is_ascii_alphabetic()
                || crate::query::is_han(c)
                || matches!(c, '-' | '’' | '\'' | '.')
        }))
    .then(|| word.into())
}
pub fn hit_test(words: &[Word], point: Point, origin: Point, scale: f32) -> Option<String> {
    if !scale.is_finite() || scale <= 0. {
        return None;
    }
    let edge = |x: i32, offset: i32| offset.saturating_add((x as f32 * scale).floor() as i32);
    words
        .iter()
        .find(|w| {
            let r = w.bounds;
            Rect::new(
                edge(r.left, origin.x),
                edge(r.top, origin.y),
                edge(r.right, origin.x),
                edge(r.bottom, origin.y),
            )
            .contains(point)
        })
        .and_then(|w| clean(&w.text))
}
