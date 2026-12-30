use light_dict::clipboard::*;
use light_dict::hotkeys::Keys;
#[test]
fn only_explicit_press_reads_once_no_cached_fallback() {
    let mut keys = Keys::default();
    let mut reads = 0;
    for (id, expected) in [(1, None), (3, Some("中英")), (3, None), (2, None)] {
        let result = if keys.press(id) && id == 3 {
            read_text_once(|| {
                reads += 1;
                Ok(Some("中英".into()))
            })
            .ok()
        } else {
            None
        };
        assert_eq!(result.as_deref(), expected);
    }
    assert_eq!(reads, 1);
    keys.release(3);
    assert!(keys.press(3));
    for text in [Ok(None), Ok(Some("  ".into())), Err("busy")] {
        assert!(read_text_once(|| text).is_err());
    }
}

#[test]
fn selection_is_explicit_and_cannot_fall_back_to_older_text() {
    assert_eq!(
        selected_text(Ok(Some("   selected text\n".into()))).unwrap(),
        "selected text"
    );
    for text in [
        Ok(None),
        Ok(Some("  ".into())),
        Err("unavailable"),
        Ok(Some("界".repeat(5001))),
    ] {
        assert!(selected_text(text).is_err());
    }
}
