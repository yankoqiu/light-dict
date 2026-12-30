use light_dict::pick::*;
#[test]
fn exact_hits_at_scaled_negative_origin() {
    for scale in [1., 1.25, 1.5, 2.] {
        let words = [
            Word {
                text: "‘don't,’".into(),
                bounds: Rect::new(0, 0, 40, 20),
            },
            Word {
                text: "well-being.".into(),
                bounds: Rect::new(50, 0, 110, 20),
            },
        ];
        let hit = |x| {
            hit_test(
                &words,
                Point {
                    x: -200 + (x as f32 * scale) as i32,
                    y: 15,
                },
                Point { x: -200, y: 10 },
                scale,
            )
        };
        assert_eq!(hit(10).as_deref(), Some("don't"));
        assert_eq!(hit(60).as_deref(), Some("well-being"));
        assert_eq!(hit(44), None);
        assert_eq!(hit(110), None);
    }
    assert_eq!(clean("U.S.A."), Some("U.S.A".into()));
    assert_eq!(clean("..."), None);
    assert_eq!(
        clean("he110"),
        None,
        "OCR digits must not be silently stripped"
    );
}
