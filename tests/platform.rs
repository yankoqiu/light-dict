use light_dict::{pick::*, platform::place, speech::*};
#[test]
fn missing_accent_does_not_substitute() {
    assert_eq!(Accent::Us.locale(), "en-US");
    assert_eq!(Accent::Uk.locale(), "en-GB");
    assert!(!Accent::Uk.available(&[Accent::Us]));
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
