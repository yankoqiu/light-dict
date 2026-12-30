use light_dict::hotkeys::*;
#[test]
fn press_repeat_release_and_rebind() {
    let mut keys = Keys::default();
    assert!(keys.press(1));
    assert!(!keys.press(1));
    keys.release(1);
    assert!(keys.press(1));
    keys.clear();
    assert!(keys.press(1));
    assert!(validate(&["Alt+Q", "alt+q", "Alt+C"]).is_err());
    assert!(validate(&["Ctrl+Shift+X", "Alt+A", "Alt+C"]).is_ok());
    assert!(validate(&["Q", "Alt+A", "Alt+C"]).is_err());
}
#[test]
fn recording_accepts_a_chord_only_and_never_overwrites_on_conflict() {
    let keys = ["Alt+Q", "Ctrl+Shift+A", "Alt+C"].map(String::from);
    let ctrl = Chord {
        ctrl: true,
        ..Default::default()
    };
    assert_eq!(
        ctrl.record(&keys, 2, "g").unwrap(),
        ["Alt+Q", "Ctrl+Shift+A", "Ctrl+G"]
    );
    assert_eq!(ctrl.record(&keys, 1, "f9").unwrap()[1], "Ctrl+F9");
    assert!(Chord::default().record(&keys, 1, "q").is_err());
    assert!(ctrl.record(&keys, 1, "escape").is_err());
    assert!(ctrl.record(&keys, 1, "ctrl").is_err());
    assert!(
        Chord {
            shift: true,
            ..ctrl
        }
        .record(&keys, 0, "a")
        .is_err()
    );
    assert_eq!(keys[0], "Alt+Q");
}

#[test]
fn occupied_shortcuts_can_be_repaired_one_at_a_time() {
    let before = [false, false, true];
    let after = [true, false, true];
    assert!(check_bindings(before, after, Some(0)).is_ok());
    assert!(check_bindings(before, after, Some(1)).is_err());
    assert!(check_bindings(before, [true, false, false], Some(0)).is_err());
    assert!(check_bindings(before, after, None).is_err());
    assert!(check_bindings(after, [true; 3], Some(1)).is_ok());
}

#[test]
fn copy_is_never_a_global_binding() {
    let keys = ["Alt+Q", "Alt+A", "Alt+C"].map(String::from);
    let ctrl = Chord {
        ctrl: true,
        ..Default::default()
    };
    for slot in 0..3 {
        assert!(ctrl.record(&keys, slot, "c").is_err());
    }
    assert!(validate(&["Ctrl+C", "Alt+A", "Alt+C"]).is_err());
    assert!(validate(&["Alt+Q", "Alt+A", "ctrl+c"]).is_err());
    #[cfg(target_os = "macos")]
    assert!(validate(&["Alt+Q", "Alt+A", "Cmd+C"]).is_err());
    assert!(validate(&["Alt+Q", "Alt+A", "Ctrl+Shift+C"]).is_ok());
}
