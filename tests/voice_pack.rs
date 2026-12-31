use light_dict::speech::offline;
use std::sync::atomic::Ordering;

#[test]
fn long_offline_text_is_read_in_bounded_segments() {
    use offline::segments;
    let text = format!("The first sentence. 下一句。{}", "中文🪶".repeat(120));
    let parts: Vec<_> = segments(&text).collect();
    assert_eq!(parts[0], "The first sentence. 下一句。");
    assert_eq!(parts.concat(), text);
    assert!(parts.iter().all(|s| !s.is_empty() && s.len() <= 144));
    let english = "handling this ".repeat(50);
    assert_eq!(
        segments(&english).collect::<Vec<_>>().join(" "),
        english.trim_end()
    );
    assert!(segments("   \n").next().is_none());
}

#[test]
fn cancellation_does_not_publish_a_partial_pack() {
    let dir = tempfile::tempdir().unwrap();
    let job = offline::Download::default();
    job.cancel.store(true, Ordering::Relaxed);
    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();
    assert!(rt.block_on(job.install(dir.path())).is_err());
    assert!(!offline::installed(dir.path()));
}

#[tokio::test]
#[ignore = "downloads the three public assets into a temporary directory"]
async fn live_voice_pack() {
    let dir = tempfile::tempdir().unwrap();
    let job = offline::Download::default();
    let result = job.install(dir.path()).await;
    println!("received {} bytes", job.received.load(Ordering::Relaxed));
    result.unwrap();
    assert!(offline::installed(dir.path()));
    assert_eq!(
        job.received.load(Ordering::Relaxed),
        offline::download_size()
    );
    let root = offline::folder(dir.path());
    for file in [
        "tokens.txt",
        "lexicon-gb-en.txt",
        "lexicon-us-en.txt",
        "lexicon-zh.txt",
        "voices.bin",
        "espeak-ng-data/phontab",
    ] {
        assert!(root.join(file).is_file(), "{file}");
    }
}
