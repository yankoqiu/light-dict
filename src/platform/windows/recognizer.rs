//! Second pass for horizontal text in a region. Windows OCR supplies line
//! bounds, so re-reading a line never requires another screen capture.
use crate::pick::{Rect, Word};
use image::{
    ImageBuffer, Rgba,
    imageops::{self, FilterType},
};
use std::sync::LazyLock;
use windows::{
    AI::MachineLearning::{LearningModel, LearningModelBinding, LearningModelSession, TensorFloat},
    Storage::Streams::{DataWriter, InMemoryRandomAccessStream, RandomAccessStreamReference},
    core::{HSTRING, Interface, Result},
};

const HEIGHT: u32 = 48;
static LABELS: LazyLock<Vec<&str>> = LazyLock::new(|| {
    std::iter::once("")
        .chain(include_str!("../../../assets/ocr/keys.txt").lines())
        .chain(std::iter::once(" "))
        .collect()
});

pub(super) struct Recognizer(LearningModelSession);

impl Recognizer {
    pub(super) fn new() -> Result<Self> {
        let stream = InMemoryRandomAccessStream::new()?;
        let writer = DataWriter::CreateDataWriter(&stream.GetOutputStreamAt(0)?)?;
        writer.WriteBytes(include_bytes!(
            "../../../assets/ocr/PP-OCRv5_mobile_rec.onnx"
        ))?;
        writer.StoreAsync()?.join()?;
        writer.DetachStream()?;
        stream.Seek(0)?;
        let file = RandomAccessStreamReference::CreateFromStream(&stream)?;
        let model = LearningModel::LoadFromStream(&file)?;
        Ok(Self(LearningModelSession::CreateFromModel(&model)?))
    }

    pub(super) fn read(&self, pixels: &[u8], w: u32, h: u32, bounds: Rect) -> Option<String> {
        let x = (bounds.height() / 3).max(4) as i32;
        let y = (bounds.height() / 6).max(2) as i32;
        let b = crate::region::crop(
            Rect::new(
                bounds.left - x,
                bounds.top - y,
                bounds.right + x,
                bounds.bottom + y,
            ),
            Rect::new(0, 0, w as i32, h as i32),
        )?;
        let width = (b.width() * HEIGHT).div_ceil(b.height());
        if !(8..=1600).contains(&width) {
            return None;
        }
        let img = ImageBuffer::<Rgba<u8>, _>::from_raw(w, h, pixels)?;
        let line = imageops::crop_imm(&img, b.left as u32, b.top as u32, b.width(), b.height());
        let scaled = imageops::resize(&*line, width, HEIGHT, FilterType::Triangle);
        // PP-OCRv5 expects normalized planar BGR with zero padding on the right.
        // Our image buffer wraps the original BGRA bytes without swapping channels.
        let stride = width.max(320).next_multiple_of(8) as usize;
        let mut input = vec![0f32; 3 * HEIGHT as usize * stride];
        for (x, y, p) in scaled.enumerate_pixels() {
            for c in 0..3 {
                input[(c * HEIGHT as usize + y as usize) * stride + x as usize] =
                    f32::from(p[c]) / 127.5 - 1.;
            }
        }
        let scores = self.evaluate(&input, stride).ok()?;
        let (text, score) = decode(&scores)?;
        (score >= 0.85 && !text.trim().is_empty()).then_some(text)
    }

    fn evaluate(&self, input: &[f32], width: usize) -> Result<Vec<f32>> {
        let tensor = TensorFloat::CreateFromShapeArrayAndDataArray(
            &[1, 3, HEIGHT as i64, width as i64],
            input,
        )?;
        let binding = LearningModelBinding::CreateFromSession(&self.0)?;
        binding.Bind(&HSTRING::from("x"), &tensor)?;
        let outputs = self.0.Evaluate(&binding, &HSTRING::new())?.Outputs()?;
        let tensor: TensorFloat = outputs.Lookup(&HSTRING::from("fetch_name_0"))?.cast()?;
        let values = tensor.GetAsVectorView()?;
        let mut scores = vec![0f32; values.Size()? as usize];
        values.GetMany(0, &mut scores)?;
        Ok(scores)
    }
}

pub(super) fn line_bounds(words: &[Word]) -> Option<Rect> {
    let r = words.iter().map(|word| word.bounds).reduce(|a, b| {
        Rect::new(
            a.left.min(b.left),
            a.top.min(b.top),
            a.right.max(b.right),
            a.bottom.max(b.bottom),
        )
    })?;
    if r.height() < 5 || r.width() * 2 < r.height() {
        return None;
    }
    Some(r)
}

// For a short selection with a flat background the system word boxes can
// omit whole characters at either end. Find the full band of ink, rejecting
// uniform, noisy and multi-line crops. Nothing outside the selection is read.
pub(super) fn single_line(pixels: &[u8], w: u32, h: u32) -> Option<Rect> {
    if w > 3232 || h > 472 {
        return None;
    }
    let bg = &pixels[..3];
    let ink = |pixel: &[u8; 4]| (0..3).any(|i| bg[i].abs_diff(pixel[i]) > 64);
    let mut left = w;
    let mut right = 0;
    let mut top = h;
    let mut bottom = 0;
    for (y, row) in pixels.chunks_exact(w as usize * 4).enumerate() {
        let y = y as u32;
        let row = row.as_chunks::<4>().0.iter();
        if let Some(first) = row.clone().position(ink) {
            if first == 0 || y == 0 || (bottom > 0 && y > bottom + 2) {
                return None;
            }
            let last = row.rev().position(ink).map(|n| w - n as u32)?;
            if last == w || y + 1 == h {
                return None;
            }
            left = left.min(first as u32);
            right = right.max(last);
            top = top.min(y);
            bottom = y + 1;
        }
    }
    let height = bottom.saturating_sub(top);
    if height < 9 || right - left < height / 2 {
        return None;
    }
    Some(Rect::new(
        left as i32,
        top as i32,
        right as i32,
        bottom as i32,
    ))
}

// Greedy CTC decoder. A blank separates two occurrences of the same letter.
fn decode(scores: &[f32]) -> Option<(String, f32)> {
    if !scores.len().is_multiple_of(LABELS.len()) {
        return None;
    }
    let (mut text, mut last, mut count, mut sum) = (String::new(), 0, 0, 0.);
    for row in scores.chunks_exact(LABELS.len()) {
        let mut best = 0;
        for i in 1..row.len() {
            if row[i] > row[best] {
                best = i;
            }
        }
        if best != 0 && best != last {
            text.push_str(LABELS[best]);
            sum += row[best];
            count += 1;
        }
        last = best;
    }
    if count == 0 {
        return None;
    }
    Some((text, sum / count as f32))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ctc_preserves_double_letters_and_spaces() {
        assert_eq!(LABELS.len(), 18_385);
        let mut scores = Vec::new();
        for token in ["h", "h", "e", "l", "", "l", "o", " ", "一"] {
            let i = LABELS.iter().position(|s| *s == token).unwrap();
            let offset = scores.len();
            scores.resize(offset + LABELS.len(), 0.);
            scores[offset + i] = 1.;
        }
        assert_eq!(decode(&scores), Some(("hello 一".into(), 1.)));
        assert_eq!(decode(&scores[..scores.len() - 1]), None);
        assert_eq!(decode(&vec![0.; LABELS.len()]), None);
    }

    #[test]
    fn only_a_single_ink_band_uses_the_full_line() {
        for bg in [0u8, 255] {
            let mut image = vec![bg; 60 * 48 * 4];
            let stripe = |buf: &mut [u8], x: usize, y: usize| {
                for row in y..y + 12 {
                    let start = (row * 60 + x) * 4;
                    buf[start..start + 6 * 4].fill(255 - bg);
                }
            };
            assert!(single_line(&image, 60, 48).is_none());
            stripe(&mut image, 4, 5);
            stripe(&mut image, 45, 5);
            assert_eq!(single_line(&image, 60, 48), Some(Rect::new(4, 5, 51, 17)));
            stripe(&mut image, 15, 28);
            assert!(single_line(&image, 60, 48).is_none());
        }
    }
}
