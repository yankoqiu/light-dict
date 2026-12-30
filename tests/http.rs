use light_dict::{
    Result,
    budget::{Ledger, Limit, Unit},
    credentials::Secrets,
    http::execute,
    settings::{Kind, Profile},
    translator::{Direction, Jobs, Request},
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
                assert!(!header.contains("authorization:"));
                let len: usize = header
                    .lines()
                    .find_map(|line| line.strip_prefix("content-length: "))
                    .unwrap()
                    .parse()
                    .unwrap();
                if req.len() >= at + 4 + len {
                    let data: serde_json::Value = serde_json::from_slice(&req[at + 4..]).unwrap();
                    assert_eq!(data["messages"][1]["content"], "Test this text.");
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
