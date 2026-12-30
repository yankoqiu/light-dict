use light_dict::dictionary::Dictionary;
#[test]
#[ignore = "Run separately in release mode"]
fn sample_p95() {
    let db = match std::env::var_os("LIGHTDICT_BENCH_DB") {
        Some(path) => Dictionary::open(std::path::Path::new(&path)).unwrap(),
        None => Dictionary::sample().unwrap(),
    };
    let mut times = vec![];
    for n in 0..105 {
        let t = std::time::Instant::now();
        let e = db
            .lookup(["went", "颜色", "give up", "colour", "run"][n % 5])
            .unwrap();
        assert!(!e.is_empty());
        if n >= 5 {
            times.push(t.elapsed());
        }
    }
    times.sort_unstable();
    println!("lookup P95 {:?}", times[94]);
    assert!(times[94].as_millis() < 30);
}
