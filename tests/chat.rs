use light_dict::{providers::*, settings::*, stream::Sse, translator::*};
use serde_json::json;
#[test]
fn cloud_presets_target_the_provider_for_chat_and_models() {
    for (preset, base) in [
        (chat::CHATGPT, "https://api.openai.com/v1"),
        (chat::CLAUDE, "https://api.anthropic.com/v1"),
        (
            chat::GEMINI,
            "https://generativelanguage.googleapis.com/v1beta/openai",
        ),
        (
            chat::QWEN,
            "https://dashscope.aliyuncs.com/compatible-mode/v1",
        ),
    ] {
        let mut profile = Profile::preset(Kind::Chat);
        profile.base_url = preset.1.into();
        profile.model = "chosen-model".into();
        assert_eq!(profile.chat_preset(), preset);
        let request = build(
            &profile,
            &Request::translation("hello".into(), Direction::EnZh),
            "test-key",
        )
        .unwrap();
        assert_eq!(request.url().as_str(), format!("{base}/chat/completions"));
        assert_eq!(request.headers()["authorization"], "Bearer test-key");
        profile.base_url = format!("{}/", request.url());
        assert_eq!(profile.chat_preset(), preset);
        assert_eq!(
            profile.models_endpoint().unwrap().as_str(),
            format!("{base}/models")
        );
        profile.base_url = format!("{base}/other");
        assert_eq!(profile.chat_preset(), chat::CUSTOM);
    }
}

#[test]
fn chunk_boundaries_and_terminal() {
    let msg = ": heartbeat\r\n\r\ndata: {\"choices\":[{\"delta\":{\"reasoning_content\":\"hidden\"}}]}\r\n\r\ndata: {\"choices\":[{\"delta\":{\"content\":\"测试\"}}]}\n\ndata: [DONE]\n\n";
    for n in 1..=msg.len() {
        let mut s = Sse::default();
        let mut preview = String::new();
        for b in msg.as_bytes().chunks(n) {
            preview += &s.push(b).unwrap();
        }
        assert_eq!(preview, "测试");
        assert_eq!(s.finish().unwrap(), preview);
    }
    for incomplete in [
        "data: [DONE]\n\n",
        "data: {\"choices\":[{\"delta\":{\"content\":\"test\"}}]}\n\n",
        "data: {\"error\":\"oops\"}\n\n",
    ] {
        let mut s = Sse::default();
        assert!(
            s.push(incomplete.as_bytes())
                .and_then(|_| s.finish())
                .is_err()
        );
    }
}
#[test]
fn chat_targets_only_configured_endpoint() {
    let mut p = Profile::preset(Kind::Chat);
    p.model = "my-model".into();
    p.base_url = "http://localhost:1234/v1/chat/completions/".into();
    let req = build(
        &p,
        &Request::translation("hello".into(), Direction::EnZh),
        "",
    )
    .unwrap();
    assert_eq!(req.url().path(), "/v1/chat/completions");
    assert_eq!(
        parse(
            Kind::Chat,
            &json!({"choices":[{"message":{"content":"你好"}}]})
        )
        .unwrap(),
        "你好"
    );
}
