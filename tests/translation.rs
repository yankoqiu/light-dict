use light_dict::{http::*, providers::*, settings::*, translator::*};
use serde_json::json;
#[test]
fn formats_and_failures() {
    for (kind, body) in [
        (Kind::Azure, json!([{"translations":[{"text":"你好"}]}])),
        (Kind::Baidu, json!({"trans_result":[{"dst":"你好"}]})),
        (
            Kind::Google,
            json!({"data":{"translations":[{"translatedText":"你好"}]}}),
        ),
        (Kind::DeepL, json!({"translations":[{"text":"你好"}]})),
    ] {
        let mut p = Profile::preset(kind);
        p.app_id = "client".into();
        for direction in [Direction::EnZh, Direction::ZhEn] {
            let r = Request::translation("Text\n\"quoted\"".into(), direction);
            let req = build(&p, &r, "dummy").unwrap();
            assert_eq!(req.method(), reqwest::Method::POST);
            assert!(!req.url().as_str().contains("dummy"));
            let data = std::str::from_utf8(req.body().unwrap().as_bytes().unwrap()).unwrap();
            assert!(data.contains("quoted"));
        }
        assert_eq!(parse(kind, &body).unwrap(), "你好");
        assert!(
            parse(kind, &json!({"error_code":"54003","error_msg":"sensitive"}))
                .unwrap_err()
                .find("sensitive")
                .is_none()
        );
    }
    assert_ne!(status(401), status(429));
    assert_ne!(status(403), status(500));
}
