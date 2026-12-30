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

#[test]
fn small_clicks_can_be_redrawn_without_running_ocr() {
    for (width, height) in [(0, 0), (12, 3), (4, 40), (8200, 40), (6000, 4000)] {
        assert!(validate(Rect::new(0, 0, width, height)).is_err());
    }
    assert!(validate(Rect::new(80, 45, -13, 21)).is_ok());
}

#[test]
fn badge_and_card_avoid_the_source_and_stay_on_the_monitor() {
    let screen = Rect::new(-1600, -80, 0, 920);
    for source in [
        Rect::new(-1580, -70, -1260, 70),
        Rect::new(-500, 800, -20, 916),
        Rect::new(-400, 5, -20, 800),
        Rect::new(-1430, 100, -1100, 880),
    ] {
        for (w, h) in [(210, 36), (560, 300)] {
            let card = adjacent(screen, source, w, h, 12);
            assert_eq!(crop(card, screen), Some(card));
            assert!(crop(card, source).is_none(), "{card:?} overlaps {source:?}");
        }
    }
    assert_eq!(adjacent(screen, screen, 2400, 1400, 10), screen);
}

#[test]
fn join_ocr_lines_preserves_paragraphs_and_cjk_spacing() {
    assert_eq!(
        join_lines(" a line\r\nwrapped twice.\n\n  两行\n中文。\n下一句"),
        "a line wrapped twice.\n\n两行中文。下一句"
    );
    assert_eq!(
        join_lines("state-of-\nthe-art\nsoftware"),
        "state-of-the-art software"
    );
    assert_eq!(join_lines("  how\nare you\n?  "), "how are you?");
}

#[test]
fn ocr_word_separators_are_removed_only_inside_cjk_runs() {
    assert_eq!(clean_line(" 今 天 是 个 好 天 气 。 "), "今天是个好天气。");
    assert_eq!(clean_line("使 用 Light Dict 阅 读"), "使用 Light Dict 阅读");
    assert_eq!(clean_line("Two English words."), "Two English words.");
}

#[test]
fn ocr_punctuation_follows_the_text_language() {
    for line in [
        "statistics ， electrical engineering",
        "statistics ,electrical engineering",
        "statistics，electrical engineering",
    ] {
        assert_eq!(clean_line(line), "statistics, electrical engineering");
    }
    assert_eq!(
        clean_line("统 计 学 ， 电 气 工 程 。"),
        "统计学，电气工程。"
    );
    assert_eq!(clean_line("Hello , world !"), "Hello, world!");
    assert_eq!(
        clean_line("3.14, 1,024.00 and 20%"),
        "3.14, 1,024.00 and 20%"
    );
    assert_eq!(clean_line("f(x,y) + v1.2"), "f(x,y) + v1.2");
}
