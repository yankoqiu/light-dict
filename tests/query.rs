use light_dict::{dictionary::Dictionary, query::*, translator::*};
#[test]
fn privacy_first_dispatch() {
    let db = Dictionary::sample().unwrap();
    for src in [
        Source::Input,
        Source::Clipboard,
        Source::Selection,
        Source::Region,
        Source::Pick,
    ] {
        assert!(matches!(query(&db, "went", src).unwrap(), Route::Found(_)));
        assert!(matches!(
            query(&db, "give up", src).unwrap(),
            Route::Found(_)
        ));
        for word in [
            "unlisted",
            "un-listed",
            "isn't",
            "mystery!",
            "例词",
            "U.S.A.",
        ] {
            assert!(
                matches!(query(&db, word, src).unwrap(), Route::Manual),
                "{word}"
            );
        }
    }
    assert!(matches!(
        query(&db, "Read this sentence.", Source::Pick).unwrap(),
        Route::Manual
    ));
    for source in [Source::Input, Source::Selection, Source::Clipboard] {
        assert!(matches!(
            query(&db, "Read this sentence.", source).unwrap(),
            Route::Translate(Direction::EnZh)
        ));
    }
    assert!(matches!(
        query(&db, "请帮我翻译这句话。", Source::Region).unwrap(),
        Route::Translate(Direction::ZhEn)
    ));
    assert!(query(&db, " ", Source::Input).is_err());
}
#[test]
fn cancellation_invalidates_before_late_results() {
    let mut jobs = Jobs::default();
    let (a, mut stop) = jobs.begin();
    assert!(jobs.current(a));
    let (b, _) = jobs.begin();
    assert!(*stop.borrow_and_update());
    assert!(!jobs.current(a));
    assert!(jobs.current(b));
    jobs.cancel();
    assert!(!jobs.current(b));
}
