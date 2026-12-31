use light_dict::{
    Result,
    budget::{Ledger, Limit, Unit},
    credentials::Secrets,
    http::{execute, execute_structured, test_service},
    learning::{Analysis, Reply},
    settings::{Kind, Profile},
    translator::{Action, Direction, Jobs, Request},
};
use std::{
    io::{Read, Write},
    net::TcpListener,
    time::Duration,
};

struct NoSecrets;
impl Secrets for NoSecrets {
    fn get(&self, _: &str) -> Result<String> {
        panic!("unexpected credential access")
    }
    fn put(&mut self, _: &str, _: &str) -> Result<()> {
        panic!("unexpected credential write")
    }
    fn delete(&mut self, _: &str) -> Result<()> {
        panic!("unexpected credential deletion")
    }
}

fn local() -> (Profile, TcpListener) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let mut p = Profile::preset(Kind::Chat);
    p.base_url = format!("http://{}/v1", listener.local_addr().unwrap());
    p.model = "offline-fixture".into();
    p.limit = Some(Limit {
        monthly: false,
        unit: Unit::Requests,
        max: 1,
    });
    (p, listener)
}
fn request() -> Request {
    Request::translation("Test this text.".into(), Direction::EnZh)
}
fn serve(listener: TcpListener, reply: &'static str) -> std::thread::JoinHandle<()> {
    serve_translation(listener, reply, "Test this text.", None)
}
fn serve_translation(
    listener: TcpListener,
    reply: &'static str,
    text: &'static str,
    auth: Option<&'static str>,
) -> std::thread::JoinHandle<()> {
    std::thread::spawn(move || {
        let (mut stream, _) = listener.accept().unwrap();
        stream
            .set_read_timeout(Some(Duration::from_secs(3)))
            .unwrap();
        let mut req = vec![];
        loop {
            let mut buf = [0; 1024];
            let n = stream.read(&mut buf).unwrap();
            assert!(n > 0);
            req.extend_from_slice(&buf[..n]);
            if let Some(at) = req.windows(4).position(|s| s == b"\r\n\r\n") {
                let header = std::str::from_utf8(&req[..at]).unwrap().to_lowercase();
                assert!(header.starts_with("post /v1/chat/completions "));
                assert_eq!(
                    header
                        .lines()
                        .find_map(|l| l.strip_prefix("authorization: ")),
                    auth
                );
                let len: usize = header
                    .lines()
                    .find_map(|line| line.strip_prefix("content-length: "))
                    .unwrap()
                    .parse()
                    .unwrap();
                if req.len() >= at + 4 + len {
                    let data: serde_json::Value = serde_json::from_slice(&req[at + 4..]).unwrap();
                    assert_eq!(data["messages"][1]["content"], text);
                    assert_eq!(data["model"], "offline-fixture");
                    assert_eq!(data["messages"].as_array().unwrap().len(), 2);
                    assert!(data.get("tools").is_none());
                    break;
                }
            }
        }
        stream.write_all(reply.as_bytes()).unwrap();
    })
}
#[tokio::test]
async fn service_test_uses_the_draft_and_counts_one_real_translation() {
    let (mut p, listener) = local();
    p.credential_ref = Some("old-service".into());
    let server = serve_translation(
        listener,
        "HTTP/1.1 200 OK\r\nConnection: close\r\n\r\n{\"choices\":[{\"message\":{\"content\":\"你好\"}}]}",
        "Hello.",
        Some("bearer draft-key"),
    );
    let dir = tempfile::tempdir().unwrap();
    let ledger = Ledger::new(dir.path());
    let mut jobs = Jobs::default();
    test_service(&p, " draft-key ", &NoSecrets, &ledger, jobs.begin().1)
        .await
        .unwrap();
    server.join().unwrap();
    let usage = ledger.usage(&p.id, None).unwrap();
    assert_eq!((usage.calls, usage.chars, usage.uncertain), (1, 6, 0));
    assert_eq!(
        test_service(&p, "draft-key", &NoSecrets, &ledger, jobs.begin().1).await,
        Err("已达本机用量上限")
    );
}

#[tokio::test]
async fn service_test_rejects_unbound_credentials_and_cancelled_jobs_before_io() {
    let (mut p, listener) = local();
    p.credential_ref = Some(format!("{}|https://other.test/v1/chat/completions", p.id));
    let dir = tempfile::tempdir().unwrap();
    let ledger = Ledger::new(dir.path());
    let mut jobs = Jobs::default();
    assert!(
        test_service(&p, "", &NoSecrets, &ledger, jobs.begin().1)
            .await
            .is_err()
    );
    let (_, cancel) = jobs.begin();
    jobs.cancel();
    assert_eq!(
        test_service(&p, "key", &NoSecrets, &ledger, cancel).await,
        Err("已取消")
    );
    assert_eq!(ledger.usage(&p.id, None).unwrap().calls, 0);
    listener.set_nonblocking(true).unwrap();
    assert!(listener.accept().is_err());
}

#[tokio::test]
async fn service_test_requires_a_valid_translation() {
    for (reply, expected) in [
        (
            "HTTP/1.1 200 OK\r\nConnection: close\r\n\r\n{}",
            "未收到有效译文",
        ),
        (
            "HTTP/1.1 401 Unauthorized\r\nConnection: close\r\n\r\nprivate",
            "凭据无效，请检查密钥",
        ),
    ] {
        let (p, listener) = local();
        let server = serve_translation(listener, reply, "Hello.", None);
        let dir = tempfile::tempdir().unwrap();
        let mut jobs = Jobs::default();
        assert_eq!(
            test_service(&p, "", &NoSecrets, &Ledger::new(dir.path()), jobs.begin().1).await,
            Err(expected)
        );
        server.join().unwrap();
    }
}

#[tokio::test]
async fn learning_reply_reaches_the_panel_as_sections() {
    let (mut p, listener) = local();
    p.stream = true;
    let server = serve(
        listener,
        concat!(
            "HTTP/1.1 200 OK\r\nConnection: close\r\n\r\n",
            r#"{"choices":[{"message":{"content":"{\"phraseEn\":\"give up\",\"phrase\":\"放弃\",\"grammar\":\"后接动名词。\",\"exampleEn\":\"Don't give up reading.\",\"exampleZh\":\"别放弃阅读。\"}"}}]}"#,
        ),
    );
    let dir = tempfile::tempdir().unwrap();
    let mut jobs = Jobs::default();
    let mut r = request();
    r.action = Action::Explain;
    let result = execute_structured(
        &p,
        &r,
        &NoSecrets,
        &Ledger::new(dir.path()),
        jobs.begin().1,
        |_| panic!("unexpected delta"),
    )
    .await
    .unwrap();
    server.join().unwrap();
    let Reply::Analysis(Analysis::Lesson {
        phrase: Some(phrase),
        example_zh,
        ..
    }) = result
    else {
        panic!("expected a lesson")
    };
    assert_eq!(phrase.title, "give up");
    assert_eq!(example_zh, "别放弃阅读。");
}

#[tokio::test]
async fn stream_commits_once_and_reserves_before_io() {
    let (mut p, listener) = local();
    p.stream = true;
    let server = serve(
        listener,
        "HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nConnection: close\r\n\r\ndata: {\"choices\":[{\"delta\":{\"content\":\"测试\"}}]}\n\ndata: {\"choices\":[],\"usage\":{\"total_tokens\":17}}\n\ndata: [DONE]\n\n",
    );
    let dir = tempfile::tempdir().unwrap();
    let ledger = Ledger::new(dir.path());
    let mut jobs = Jobs::default();
    let (_, cancel) = jobs.begin();
    let parts = std::sync::Mutex::new(String::new());
    let text = execute(&p, &request(), &NoSecrets, &ledger, cancel, |part| {
        *parts.lock().unwrap() += &part
    })
    .await
    .unwrap();
    assert_eq!(text, "测试");
    assert_eq!(parts.into_inner().unwrap(), text);
    server.join().unwrap();
    let (_, cancel) = jobs.begin();
    assert_eq!(
        execute(&p, &request(), &NoSecrets, &ledger, cancel, |_| panic!())
            .await
            .unwrap_err(),
        "已达本机用量上限"
    );
    let usage = ledger.usage(&p.id, None).unwrap();
    assert_eq!((usage.calls, usage.uncertain, usage.tokens), (1, 0, 17));
}
#[tokio::test]
async fn cancelled_before_io_does_not_reserve() {
    let (p, listener) = local();
    let dir = tempfile::tempdir().unwrap();
    let ledger = Ledger::new(dir.path());
    let mut jobs = Jobs::default();
    let (_, cancel) = jobs.begin();
    jobs.cancel();
    assert_eq!(
        execute(&p, &request(), &NoSecrets, &ledger, cancel, |_| panic!())
            .await
            .unwrap_err(),
        "已取消"
    );
    assert_eq!(ledger.usage(&p.id, None).unwrap().calls, 0);
    listener.set_nonblocking(true).unwrap();
    assert!(listener.accept().is_err());
}
#[tokio::test]
async fn redirects_do_not_forward_requests() {
    let (p, listener) = local();
    let server = serve(
        listener,
        "HTTP/1.1 307 Temporary Redirect\r\nLocation: http://127.0.0.1:1/other\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
    );
    let dir = tempfile::tempdir().unwrap();
    let ledger = Ledger::new(dir.path());
    let mut jobs = Jobs::default();
    let (_, cancel) = jobs.begin();
    let err = execute(&p, &request(), &NoSecrets, &ledger, cancel, |_| panic!())
        .await
        .unwrap_err();
    assert_eq!(err, light_dict::http::status(307));
    server.join().unwrap();
    let usage = ledger.usage(&p.id, None).unwrap();
    assert_eq!((usage.calls, usage.uncertain), (1, 1));
}

fn model_server(
    listener: TcpListener,
    status: &'static str,
    body: &'static str,
    key: Option<&'static str>,
) -> std::thread::JoinHandle<()> {
    std::thread::spawn(move || {
        let (mut stream, _) = listener.accept().unwrap();
        stream
            .set_read_timeout(Some(Duration::from_secs(3)))
            .unwrap();
        let mut req = Vec::new();
        while !req.windows(4).any(|s| s == b"\r\n\r\n") {
            let mut buf = [0; 1024];
            let n = stream.read(&mut buf).unwrap();
            assert!(n > 0);
            req.extend_from_slice(&buf[..n]);
        }
        let req = String::from_utf8(req).unwrap();
        assert!(req.starts_with("GET /v1/models "));
        assert!(req.ends_with("\r\n\r\n"));
        let auth = req
            .lines()
            .find(|l| l.to_lowercase().starts_with("authorization:"));
        assert_eq!(auth.map(|v| v.split_once(": ").unwrap().1), key);
        write!(stream,"HTTP/1.1 {status}\r\nContent-Type: application/json\r\nConnection: close\r\nContent-Length: {}\r\n\r\n{body}",body.len()).unwrap();
    })
}

#[test]
fn model_urls_preserve_base_and_reject_invalid_targets() {
    let mut p = Profile::preset(Kind::Chat);
    assert_eq!(p.models_endpoint().unwrap().path(), "/models");
    for base in [
        "https://example.org/proxy/v1/",
        "https://example.org/proxy/v1/chat/completions/",
    ] {
        p.base_url = base.into();
        assert_eq!(
            p.models_endpoint().unwrap().as_str(),
            "https://example.org/proxy/v1/models"
        );
    }
    for bad in [
        "https://example.org/v1?key=test",
        "http://example.org",
        "https://u:p@example.org",
    ] {
        p.base_url = bad.into();
        assert!(p.models_endpoint().is_err());
    }
    assert!(Profile::preset(Kind::Google).models_endpoint().is_err());
}

#[tokio::test]
async fn discover_models_without_saving_or_sending_a_chat() {
    for (typed, auth) in [("", None), ("  sample-key ", Some("Bearer sample-key"))] {
        let (mut p, listener) = local();
        p.model.clear();
        p.base_url.push_str("/chat/completions");
        let server = model_server(
            listener,
            "200 OK",
            r#"{"data":[{"id":"b"},{"id":"  a  "},{"id":"b"},{"id":"\n"},{"id":"x\ny"},{"name":"invalid"}]}"#,
            auth,
        );
        let mut jobs = Jobs::default();
        let (_, rx) = jobs.begin();
        let items = light_dict::http::list_models(&p, typed, &NoSecrets, rx)
            .await
            .unwrap();
        assert_eq!(items, ["a", "b"]);
        server.join().unwrap();
    }
}

#[tokio::test]
async fn model_discovery_can_reuse_the_saved_key_for_the_same_endpoint() {
    struct ReadOnly(String);
    impl Secrets for ReadOnly {
        fn get(&self, account: &str) -> Result<String> {
            assert_eq!(account, self.0);
            Ok("stored-key".into())
        }
        fn put(&mut self, _: &str, _: &str) -> Result<()> {
            panic!("model discovery must not change the saved key")
        }
        fn delete(&mut self, _: &str) -> Result<()> {
            panic!("model discovery must not remove the saved key")
        }
    }

    let (mut p, listener) = local();
    let account = format!("{}|{}", p.id, p.endpoint().unwrap());
    p.credential_ref = Some(account.clone());
    let server = model_server(
        listener,
        "200 OK",
        r#"{"data":[{"id":"demo"}]}"#,
        Some("Bearer stored-key"),
    );
    let mut jobs = Jobs::default();
    let (_, rx) = jobs.begin();
    let items = light_dict::http::list_models(&p, "", &ReadOnly(account), rx)
        .await
        .unwrap();
    assert_eq!(items, ["demo"]);
    server.join().unwrap();
}

#[tokio::test]
async fn model_discovery_handles_errors_without_disclosing_the_response() {
    for (code, body) in [
        ("401 Unauthorized", "secret"),
        ("302 Found", "secret"),
        ("404 Not Found", "secret"),
        ("200 OK", r#"{"data":[]}"#),
        ("200 OK", "malformed secret"),
    ] {
        let (p, listener) = local();
        let server = model_server(listener, code, body, None);
        let mut jobs = Jobs::default();
        let (_, rx) = jobs.begin();
        let err = light_dict::http::list_models(&p, "", &NoSecrets, rx)
            .await
            .unwrap_err();
        assert!(!err.contains("secret"));
        server.join().unwrap();
    }
}

#[tokio::test]
async fn model_discovery_does_not_reuse_a_key_for_a_changed_endpoint() {
    let (mut p, listener) = local();
    p.credential_ref = Some(format!("{}|https://other.test/v1/chat/completions", p.id));
    let mut jobs = Jobs::default();
    let (_, rx) = jobs.begin();
    assert!(
        light_dict::http::list_models(&p, "", &NoSecrets, rx)
            .await
            .is_err()
    );
    let (_, rx) = jobs.begin();
    jobs.cancel();
    assert_eq!(
        light_dict::http::list_models(&p, "", &NoSecrets, rx)
            .await
            .unwrap_err(),
        "已取消"
    );
    listener.set_nonblocking(true).unwrap();
    assert!(listener.accept().is_err());
}
