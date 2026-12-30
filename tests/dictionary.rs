use light_dict::dictionary::{Dictionary, import};
#[test]
fn ecdict_errata_match_only_the_reviewed_source_text_in_both_directions() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("dict.sqlite");
    let csv = "word,translation,definition,collins,oxford,bnc,frq,exchange\ndownload,\"[计] 卸载, 下栽\",,,,,,s:downloads\nupload,\"[计] 上装, 加载, 储入\",,,,,,\nlaptop,[计] 膝上型的,,,,,,\nlaptop,n. 已有修订,,,,,,\n";
    import(csv.as_bytes(), &path).unwrap();
    let db = Dictionary::open(&path).unwrap();
    assert_eq!(db.lookup("downloads").unwrap()[0].senses, "v. 下载");
    for (zh, en) in [
        ("下载", "download"),
        ("上传", "upload"),
        ("笔记本电脑", "laptop"),
    ] {
        assert_eq!(db.lookup(zh).unwrap()[0].word, en);
    }
    assert!(db.lookup("卸载").unwrap().is_empty());
    assert_eq!(db.lookup("laptop").unwrap()[1].senses, "n. 已有修订");
}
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

#[test]
fn reverse_lookup_ranks_meanings_before_truncating() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("dict.sqlite");
    let mut csv = String::from("word,translation\n-onym,表示“名字”\nandi,安迪（名字）\n");
    for i in 0..14 {
        csv.push_str(&format!("other {i},[计] 名字\n"));
    }
    csv.push_str("names,n. 名字；名望（name的复数形式）\nmoniker,n. 名字；绰号\nname,n. 名字；名称；姓名\\nvt. 命名\n");
    import(csv.as_bytes(), &path).unwrap();
    let db = Dictionary::open(&path).unwrap();
    let found = db.lookup(" 名字 ").unwrap();
    assert_eq!(found.len(), 12);
    assert_eq!(found[0].word, "name");
    assert_eq!(found[0].relation, "中文反查");
    assert_eq!(found[0].original, " 名字 ");
    assert_eq!(found[1].word, "moniker");
    assert_eq!(db.lookup("姓名").unwrap()[0].word, "name");
    assert_eq!(db.lookup("names").unwrap()[0].word, "names");
}

#[test]
fn reverse_lookup_distinguishes_notes_from_independent_meanings() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("dict.sqlite");
    import(
        "word,translation\nAnn,安（人名）\npal,n. 朋友；同伴\nfriend,n. 朋友；朋友\ntag,[医] 示例\nword,词语（老师）\ncoach,n. 教练；老师（体育）\nteacher,n. 教师；老师；导师\n-hood,表示“工作”\njob,n. 工作；职业\nworker,n. 工人；工作者\n".as_bytes(),
        &path,
    ).unwrap();
    let db = Dictionary::open(&path).unwrap();
    let teachers = db.lookup("老师").unwrap();
    assert_eq!(teachers[0].word, "teacher");
    assert!(!teachers.iter().any(|e| e.word == "word"));
    let friends = db.lookup("朋友").unwrap();
    assert_eq!(friends[0].word, "friend");
    assert_eq!(friends.len(), 2);
    assert!(db.lookup("医").unwrap().is_empty());
    assert_eq!(db.lookup("示例").unwrap()[0].word, "tag");
    assert_eq!(db.lookup("工作").unwrap()[0].word, "job");
    assert_eq!(db.lookup("人名").unwrap()[0].word, "Ann");
    assert_eq!(db.lookup("教师").unwrap().len(), 1);
}

#[test]
#[ignore = "Requires ECDICT in LIGHTDICT_BENCH_DB"]
fn ecdict_reverse_order() {
    let path = std::env::var_os("LIGHTDICT_BENCH_DB").unwrap();
    let db = Dictionary::open(std::path::Path::new(&path)).unwrap();
    for (term, expected) in [
        ("名字", "name"),
        ("姓名", "name"),
        ("老师", "teacher"),
        ("学校", "school"),
        ("书", "book"),
        ("水", "water"),
        ("电脑", "computer"),
        ("朋友", "friend"),
        ("工作", "work"),
        ("喜欢", "like"),
        ("苹果", "apple"),
        ("猫", "cat"),
        ("语言", "language"),
        ("汽车", "car"),
        ("词典", "dictionary"),
        ("地址", "address"),
    ] {
        let hits = db.lookup(term).unwrap();
        let words = hits.iter().map(|e| e.word.as_str()).collect::<Vec<_>>();
        println!("{term}: {words:?}");
        assert_eq!(words.first(), Some(&expected), "{term}");
        if term == "名字" {
            assert!(!words.contains(&"andi") && !words.contains(&"-onym"));
        }
    }
}
