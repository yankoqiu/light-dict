use light_dict::{providers::*, settings::*, stream::Sse, translator::*};
use serde_json::json;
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
