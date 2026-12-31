use light_dict::{pick::*, platform::place, speech::*};
#[test]
fn missing_accent_does_not_substitute() {
    assert_eq!(Accent::Us.locale(), "en-US");
    assert_eq!(Accent::Uk.locale(), "en-GB");
    assert!(!Accent::Uk.available(&[Accent::Us]));
}
#[test]
fn sentence_voices_follow_direction_and_respect_explicit_accent() {
    use Voice::{English, Mandarin};
    use light_dict::translator::Direction::{EnZh, ZhEn};
    let us = English(Accent::Us);
    let uk = English(Accent::Uk);
    let both = &[Accent::Uk, Accent::Us];
    let installed = &[us, Mandarin];
    assert_eq!(Voice::sentence(EnZh, false, both, installed), us);
    assert_eq!(Voice::sentence(EnZh, true, both, installed), Mandarin);
    assert_eq!(Voice::sentence(ZhEn, false, both, installed), Mandarin);
    assert_eq!(Voice::sentence(ZhEn, true, both, installed), us);
    assert_eq!(Voice::sentence(EnZh, false, &[Accent::Uk], installed), uk);
    assert_eq!(Voice::sentence(ZhEn, true, both, &Voice::ALL), uk);
    assert_eq!(Voice::Mandarin.locale(), "zh-CN");
}
#[test]
fn card_avoids_cursor_and_fits_negative_display() {
    let screen = Rect::new(-1600, -200, 0, 700);
    let p = Point { x: -30, y: 660 };
    let r = place(screen, p, 480, 360);
    assert!(
        r.left >= screen.left
            && r.right <= screen.right
            && r.top >= screen.top
            && r.bottom <= screen.bottom
            && !r.contains(p)
    );
}
