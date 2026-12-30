use light_dict::{ocr_worker::*, pick::Rect, region::*};
#[test]
fn reverse_drag_cross_screen_and_invalid_buffers() {
    let r = Rect::new(140, 45, -20, 0);
    assert_eq!(
        crop(r, Rect::new(-100, -100, 0, 100)),
        Some(Rect::new(-20, 0, 0, 45))
    );
    assert_eq!(crop(r, Rect::new(200, 0, 500, 300)), None);
    assert!(checked_len(400, 200, 1600).is_ok());
    for (w, h, s) in [
        (0, 10, 0),
        (200, 10, 799),
        (u32::MAX, u32::MAX, 4),
        (50000, 50000, 200000),
    ] {
        assert!(checked_len(w, h, s).is_err());
    }
}
