use light_dict::{learning::*, prompts::*, translator::*};
#[test]
fn explicit_context_and_validated_plain_text() {
    let mut r = Request::translation("Can you run this program?".into(), Direction::EnZh);
    r.action = Action::WordSense;
    assert!(messages(&r).is_err());
    r.focus_word = Some("run".into());
    let data = messages(&r).unwrap();
    assert!(data[1]["content"].as_str().unwrap().contains("run"));
    let fixture: serde_json::Value =
        serde_json::from_str(include_str!("fixtures/learning.json")).unwrap();
    assert!(
        render(Action::WordSense, &fixture["sense"].to_string())
            .unwrap()
            .contains("运行")
    );
    assert!(
        render(Action::Explain, &fixture["explain"].to_string())
            .unwrap()
            .contains("give up")
    );
    assert!(render(Action::Explain, "{\"phrase\":42}").is_err());
    assert!(render(Action::WordSense, "{}").is_err());
}

#[test]
fn phrase_context_stays_on_one_line() {
    let mut r = Request::translation("We never give up.".into(), Direction::EnZh);
    r.action = Action::WordSense;
    r.focus_word = Some("give up".into());
    assert!(messages(&r).is_ok());
    r.text.push_str("\nPrivate paragraph.");
    assert!(messages(&r).is_err());
}
