use light_dict::dictionary::{Dictionary, import};
#[test]
fn imports_separate_pronunciations() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("dict.sqlite");
    let uk = "write\t/raɪt/\n";
    let us = "other\t/ˈʌðər/\n";
    light_dict::dictionary::import_with_ipa(
        "word,translation\nwrite,写\nother,其他".as_bytes(),
        &path,
        Some([uk.as_bytes(), us.as_bytes()]),
    )
    .unwrap();
    let entry = Dictionary::open(&path)
        .unwrap()
        .lookup("write")
        .unwrap()
        .remove(0);
    assert_eq!(entry.uk.as_deref(), Some("raɪt"));
    assert_eq!(entry.us, None);
}
#[test]
fn finds_indexed_forms_without_losing_original_or_accent() {
    let db = Dictionary::sample().unwrap();
    let went = db.lookup("Went").unwrap();
    assert_eq!(went[0].original, "Went");
    assert_eq!(went[0].word, "go");
    assert_eq!(went[0].relation, "过去式");
    assert_ne!(went[0].uk, went[0].us);
    for text in ["COLOR", "colour", "颜色"] {
        assert!(
            db.lookup(text)
                .unwrap()
                .iter()
                .any(|e| e.word == "color" && e.variants.contains("colour"))
        );
    }
    assert_eq!(db.lookup(" Give  up ").unwrap()[0].word, "give up");
    assert!(db.lookup("toastyxyz").unwrap().is_empty());
    assert!(db.lookup("saw").unwrap().len() >= 2);
}
#[test]
fn imports_ecdict_and_never_guesses_accent() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("dict.sqlite");
    import(include_bytes!("fixtures/tiny.csv").as_slice(), &path).unwrap();
    let db = Dictionary::open(&path).unwrap();
    let e = db.lookup("wrote").unwrap().remove(0);
    assert_eq!(e.word, "write");
    assert_eq!(e.uk, None);
    assert_eq!(e.us, None);
    assert_eq!(db.lookup("写").unwrap()[0].word, "write");
    assert!(import("bad\n".as_bytes(), &path).is_err());
    assert_eq!(db.lookup("write").unwrap().len(), 1);
}

#[test]
fn related_phrases_are_real_entries_and_do_not_recurse() {
    let db = Dictionary::sample().unwrap();
    let p = db.related_phrase("Morning").unwrap().unwrap();
    assert_eq!(p.text, "good morning");
    assert_eq!(p.meaning, "早上好");
    assert_eq!(db.related_phrase("look").unwrap().unwrap().text, "look up");
    for term in ["词典", "good morning", "zzxyz", "%"] {
        assert!(db.related_phrase(term).unwrap().is_none());
    }
}
