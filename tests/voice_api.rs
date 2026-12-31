use light_dict::{
    Result,
    credentials::Secrets,
    settings::Settings,
    speech::{Accent, Provider, Voice, api::Config},
};
use std::{
    collections::HashMap,
    io::{Read, Write},
    net::TcpListener,
    sync::atomic::AtomicBool,
};

#[derive(Default)]
struct Store(HashMap<String, String>);
impl Secrets for Store {
    fn get(&self, id: &str) -> Result<String> {
        self.0.get(id).cloned().ok_or("missing")
    }
    fn put(&mut self, id: &str, secret: &str) -> Result<()> {
        self.0.insert(id.to_owned(), secret.to_owned());
        Ok(())
    }
    fn delete(&mut self, id: &str) -> Result<()> {
        self.0.remove(id);
        Ok(())
    }
}

#[test]
fn speech_is_opt_in_and_keys_are_bound_to_the_endpoint() {
    let mut settings: Settings = serde_json::from_str("{}").unwrap();
    assert_eq!(settings.speech.provider, Provider::System);
    let mut store = Store::default();
    let config = &mut settings.speech.api;
    for bad in [
        "http://evil.test",
        "https://user:key@example.org",
        "https://example.org/v1?key=example",
    ] {
        config.base_url = bad.into();
        assert!(config.endpoint().is_err());
    }
    config.base_url = "https://voice.example.org/prefix/v1/".into();
    assert_eq!(config.endpoint().unwrap().path(), "/prefix/v1/audio/speech");
    assert!(config.save_key(&mut store, "").is_err());
    config.save_key(&mut store, "do-not-write-this").unwrap();
    config.base_url.push_str("audio/speech");
    config.save_key(&mut store, "").unwrap();
    config.base_url = "https://other.example.org".into();
    assert!(config.save_key(&mut store, "").is_err());
    let json = serde_json::to_string(&settings).unwrap();
    assert!(!json.contains("do-not-write-this"));
}

#[tokio::test]
async fn sends_only_requested_speech_and_rejects_invalid_audio() {
    for valid in [true, false] {
        let tcp = TcpListener::bind("127.0.0.1:0").unwrap();
        let cfg = Config {
            base_url: format!("http://{}/v1", tcp.local_addr().unwrap()),
            ..Default::default()
        };
        let server = std::thread::spawn(move || {
            let (mut stream, _) = tcp.accept().unwrap();
            stream
                .set_read_timeout(Some(std::time::Duration::from_secs(3)))
                .unwrap();
            let mut data = Vec::new();
            loop {
                let mut buf = [0; 2048];
                let n = stream.read(&mut buf).unwrap();
                assert_ne!(n, 0);
                data.extend_from_slice(&buf[..n]);
                if let Some(at) = data.windows(4).position(|s| s == b"\r\n\r\n") {
                    let head = std::str::from_utf8(&data[..at]).unwrap().to_lowercase();
                    assert!(head.starts_with("post /v1/audio/speech "));
                    assert!(head.contains("authorization: bearer test-only"));
                    if let Ok(body) = serde_json::from_slice::<serde_json::Value>(&data[at + 4..]) {
                        assert_eq!(
                            body,
                            serde_json::json!({"model":"kokoro","voice":"bf_emma","input":"Hello.","response_format":"wav"})
                        );
                        break;
                    }
                }
            }
            stream
                .write_all(b"HTTP/1.1 200 OK\r\nConnection: close\r\n\r\n")
                .unwrap();
            if valid {
                stream.write_all(b"RIFF\x26\0\0\0WAVEfmt \x10\0\0\0\x01\0\x01\0\xc0]\0\0\x80\xbb\0\0\x02\0\x10\0data\x02\0\0\0\0\0").unwrap();
            } else {
                stream.write_all(b"{\"error\":\"not audio\"}").unwrap();
            }
        });
        let result = cfg
            .synthesize(
                "Hello.",
                Voice::English(Accent::Uk),
                &Store::default(),
                "test-only",
                &AtomicBool::new(false),
            )
            .await;
        server.join().unwrap();
        assert_eq!(result.is_ok(), valid);
    }
}
