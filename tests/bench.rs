use light_dict::dictionary::Dictionary;
#[test]
#[ignore = "Run separately in release mode"]
fn sample_p95() {
    let db = match std::env::var_os("LIGHTDICT_BENCH_DB") {
        Some(path) => Dictionary::open(std::path::Path::new(&path)).unwrap(),
        None => Dictionary::sample().unwrap(),
    };
    let mut times = vec![];
    let mut with_phrases = vec![];
    for n in 0..105 {
        let t = std::time::Instant::now();
        let e = db
            .lookup(["went", "颜色", "give up", "colour", "run"][n % 5])
            .unwrap();
        assert!(!e.is_empty());
        let lookup = t.elapsed();
        for entry in &e {
            db.related_phrase(&entry.word).unwrap();
        }
        if n >= 5 {
            times.push(lookup);
            with_phrases.push(t.elapsed());
        }
    }
    times.sort_unstable();
    with_phrases.sort_unstable();
    println!("lookup P95 {:?}", times[94]);
    println!(
        "lookup including related phrases P95 {:?}",
        with_phrases[94]
    );
    assert!(with_phrases[94].as_millis() < 30);
}
