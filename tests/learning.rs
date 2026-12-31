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

fn analysis(action: Action, response: String) -> Analysis {
    let Reply::Analysis(result) = Reply::parse(action, response).unwrap() else {
        panic!("expected a structured explanation");
    };
    result
}

#[test]
fn lesson_retains_headings_and_bilingual_example() {
    let mut request = Request::translation("How are people handling this?".into(), Direction::EnZh);
    request.action = Action::Explain;
    let prompt = messages(&request).unwrap();
    let instructions = prompt[0]["content"].as_str().unwrap();
    assert!(instructions.contains("phraseEn") && instructions.contains("grammarTitle"));
    let body = serde_json::json!({
        "phraseEn":" handle this ", "phrase":"处理这件事。",
        "grammarTitle":"现在进行时", "grammar":"把 are 放在主语前。",
        "exampleEn":"How are teams handling the new policy?",
        "exampleZh":"各个团队是如何应对新政策的？"
    });
    let lesson = analysis(Action::Explain, format!("```json\r\n{body}\r\n```\n"));
    let Analysis::Lesson {
        phrase: Some(phrase),
        grammar,
        example_en,
        example_zh,
    } = lesson
    else {
        panic!("expected a lesson with a phrase");
    };
    assert_eq!(phrase.title, "handle this");
    assert_eq!(phrase.detail, "处理这件事。");
    assert_eq!(grammar.title, "现在进行时");
    assert_eq!(grammar.detail, "把 are 放在主语前。");
    assert_eq!(example_en, "How are teams handling the new policy?");
    assert_eq!(example_zh, "各个团队是如何应对新政策的？");
}

#[test]
fn legacy_fields_and_optional_phrase_do_not_leave_empty_headings() {
    let fixture: serde_json::Value =
        serde_json::from_str(include_str!("fixtures/learning.json")).unwrap();
    let mut body = fixture["explain"].clone();
    let Analysis::Lesson {
        phrase: Some(phrase),
        ..
    } = analysis(Action::Explain, body.to_string())
    else {
        panic!("expected a legacy phrase");
    };
    assert!(phrase.title.is_empty());
    assert_eq!(phrase.detail, "give up 放弃");
    body["phrase"] = " ".into();
    let Analysis::Lesson {
        phrase: None,
        grammar,
        ..
    } = analysis(Action::Explain, body.to_string())
    else {
        panic!("expected a lesson without a phrase");
    };
    assert_eq!(grammar.detail, "后接动名词。");
    body["grammar"] = "".into();
    assert!(Reply::parse(Action::Explain, body.to_string()).is_err());
}

#[test]
fn word_sense_and_translation_stay_plain() {
    let raw = "![img](https://example.org/a.png) <b>literal</b>";
    let body = serde_json::json!({"meaning":"运行","partOfSpeech":"动词","reason":raw});
    let Analysis::Sense { reason, .. } = analysis(Action::WordSense, body.to_string()) else {
        panic!("expected a word sense");
    };
    assert_eq!(reason, raw);
    assert_eq!(render(Action::Translate, raw).unwrap(), raw);
}
