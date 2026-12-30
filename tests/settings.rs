use light_dict::{budget::*, credentials::*, settings::*, translator::Action};
#[test]
fn empty_is_off_and_targets_are_bound() {
    let mut s = Settings::default();
    assert!(s.selected(Action::Translate).is_err());
    assert!(s.selected(Action::Explain).is_err());
    let mut p = Profile::preset(Kind::Chat);
    assert!(p.validate().is_err());
    p.model = "user-model".into();
    for bad in [
        "http://example.org",
        "http://localhost.evil/",
        "https://u:p@example.org",
        "https://example.org/?key=1",
        "https://example.org/#key",
        "file:///tmp/a",
    ] {
        p.base_url = bad.into();
        assert!(p.validate().is_err(), "{bad}");
    }
    p.base_url = "http://[::1]:8080/v1/".into();
    p.validate().unwrap();
    let mut store = Fake::default();
    update_key(&mut store, None, &mut p, "fake-secret").unwrap();
    assert_eq!(load_key(&store, &p).unwrap(), "fake-secret");
    let old = p.clone();
    p.base_url = "https://example.org".into();
    assert!(load_key(&store, &p).is_err());
    update_key(&mut store, Some(&old), &mut p, "").unwrap();
    assert!(store.0.is_empty());
    assert!(load_key(&store, &p).is_err());
    s.translation_profile = Some(p.id.clone());
    s.profiles.push(p);
    let temp = tempfile::tempdir().unwrap();
    s.save(temp.path()).unwrap();
    assert!(
        Settings::load(temp.path())
            .unwrap()
            .selected(Action::Translate)
            .is_ok()
    );
    assert!(
        !std::fs::read_to_string(temp.path().join("settings.json"))
            .unwrap()
            .contains("fake-secret")
    );
}
#[derive(Default)]
struct Fake(std::collections::HashMap<String, String>);
impl Secrets for Fake {
    fn get(&self, key: &str) -> light_dict::Result<String> {
        self.0.get(key).cloned().ok_or("absent")
    }
    fn put(&mut self, key: &str, val: &str) -> light_dict::Result<()> {
        self.0.insert(key.into(), val.into());
        Ok(())
    }
    fn delete(&mut self, key: &str) -> light_dict::Result<()> {
        self.0.remove(key);
        Ok(())
    }
}
#[test]
fn monthly_budget_is_atomic() {
    let dir = tempfile::tempdir().unwrap();
    let mut p = Profile::preset(Kind::Azure);
    p.limit = Some(Limit {
        monthly: true,
        unit: Unit::Requests,
        max: 1,
    });
    let ledger = Ledger::new(dir.path());
    std::thread::scope(|s| {
        let workers: Vec<_> = (0..6)
            .map(|_| s.spawn(|| ledger.reserve(&p, "2026-12", 25).is_ok()))
            .collect();
        assert_eq!(
            workers
                .into_iter()
                .map(|h| h.join().unwrap() as usize)
                .sum::<usize>(),
            1
        );
    });
    assert!(ledger.reserve(&p, "2027-01", 25).is_ok());
    p.limit.as_mut().unwrap().unit = Unit::Tokens;
    assert!(ledger.reserve(&p, "2027-01", 1).is_err());
}
#[test]
fn accent_visibility_and_motion_survive_restart() {
    use light_dict::speech::{Accent, AccentDisplay};
    let mut s: Settings = serde_json::from_str(r#"{"defaultAccent":"en-GB"}"#).unwrap();
    assert!(s.motion);
    assert_eq!(s.accents(), [Accent::Uk, Accent::Us]);
    s.accent_display = AccentDisplay::Us;
    s.motion = false;
    let tmp = tempfile::tempdir().unwrap();
    s.save(tmp.path()).unwrap();
    let mut s = Settings::load(tmp.path()).unwrap();
    assert!(!s.motion);
    assert_eq!(s.accents(), [Accent::Us]);
    s.accent_display = AccentDisplay::Uk;
    assert_eq!(s.accents(), [Accent::Uk]);
}

#[test]
fn appearance_defaults_for_old_settings_and_round_trips() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(
        dir.path().join("settings.json"),
        r#"{"version":1,"motion":false}"#,
    )
    .unwrap();
    let mut s = Settings::load(dir.path()).unwrap();
    assert_eq!(s.appearance, Appearance::System);
    assert_eq!(s.theme_color, OCEAN_BLUE);
    assert!(!s.motion);
    s.appearance = Appearance::Dark;
    s.theme_color = 0x0b9276;
    s.save(dir.path()).unwrap();
    let saved = Settings::load(dir.path()).unwrap();
    assert_eq!(saved.appearance, Appearance::Dark);
    assert_eq!(saved.theme_color, 0x0b9276);
    assert!(!saved.motion);
}

#[test]
fn old_copy_binding_is_repaired_without_resetting_other_keys() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(
        dir.path().join("settings.json"),
        r#"{"version":1,"shortcuts":["Alt+C","Alt+Shift+A","ctrl+c"]}"#,
    )
    .unwrap();
    let s = Settings::load(dir.path()).unwrap();
    assert_eq!(&s.shortcuts[..2], &["Alt+C", "Alt+Shift+A"]);
    assert_ne!(s.shortcuts[2].to_lowercase(), "ctrl+c");
    light_dict::hotkeys::validate(&s.shortcuts.each_ref().map(String::as_str)).unwrap();
}

#[test]
fn selection_binding_respects_an_existing_shortcut_and_persists() {
    let dir = tempfile::tempdir().unwrap();
    let mut s = Settings::default();
    s.shortcuts[0] = s.selection_shortcut.clone();
    s.save(dir.path()).unwrap();
    let mut migrated = Settings::load(dir.path()).unwrap();
    assert_eq!(s.shortcuts, migrated.shortcuts);
    light_dict::hotkeys::validate(&migrated.bindings().each_ref().map(String::as_str)).unwrap();
    let mut keys = migrated.bindings();
    keys[3] = "Ctrl+Alt+F7".into();
    migrated.set_bindings(keys.clone());
    migrated.save(dir.path()).unwrap();
    assert_eq!(Settings::load(dir.path()).unwrap().bindings(), keys);
}
