use light_dict::{
    catalog::{Book, CATALOG, Download, IMPORTS, Library, PersonalSources},
    query::Route,
    translator::Source,
};

#[test]
fn preset_imports_reopen_once_without_replacing_existing_data() {
    let root = tempfile::tempdir().unwrap();
    let base = root.path().join("dict.sqlite");
    light_dict::dictionary::import("word,translation\nlight,本地\n".as_bytes(), &base).unwrap();
    let open = || Library::open(root.path().join("dictionaries"), Some(&base)).unwrap();
    let mut lib = open();
    assert_eq!(lib.list().len(), 1);
    assert!(
        lib.import_csv(Book::Webster, "word,translation\nlight,wrong".as_bytes())
            .is_err()
    );
    assert!(
        lib.import_csv(Book::Cambridge, "invalid".as_bytes())
            .is_err()
    );
    assert_eq!(open().list().len(), 1);
    for b in IMPORTS {
        let csv = format!("word,translation\nlight,fixture-{}\n", b.id());
        lib.import_csv(b, csv.as_bytes()).unwrap();
        assert!(
            lib.import_csv(b, "word,translation\nlight,duplicate".as_bytes())
                .is_err()
        );
        assert_eq!(
            lib.database(b).unwrap().lookup("light").unwrap()[0].senses,
            format!("fixture-{}", b.id())
        );
    }
    lib.toggle(Book::Oxford).unwrap();
    drop(lib);
    let mut lib = open();
    assert_eq!(lib.list().len(), IMPORTS.len() + 1);
    let Route::Found(entries) = lib.lookup("light", Source::Input).unwrap() else {
        panic!()
    };
    assert_eq!(entries.len(), IMPORTS.len());
    assert!(entries.iter().all(|e| e.book != Book::Oxford.name()));
    assert!(entries.iter().any(|e| e.senses == "本地"));
    lib.remove(Book::MerriamWebster).unwrap();
    assert!(!open().installed(Book::MerriamWebster));
    assert!(open().installed(Book::Cambridge));
}

#[tokio::test]
async fn bilingual_downloads_are_available_without_a_local_config() {
    let root = tempfile::tempdir().unwrap();
    let sources = PersonalSources::load(root.path()).unwrap();
    for (book, bytes) in [
        (Book::Oxford, 197_676_070),
        (Book::MerriamWebster, 23_808_176 + 180_459_542),
        (Book::Cambridge, 10_033_411),
    ] {
        assert_eq!(CATALOG.iter().filter(|&&b| b == book).count(), 1);
        assert_eq!(book.bytes(), bytes);
        assert!(!book.description().contains("导入"));
        let job = sources.download(book).unwrap();
        assert_eq!(job.total_bytes(), bytes);
        job.cancel();
        assert!(matches!(job.fetch(root.path()).await, Err("已取消下载")));
    }
    assert!(sources.download(Book::UserDictionary).is_err());
    assert_eq!(root.path().read_dir().unwrap().count(), 0);
}

#[tokio::test]
#[ignore = "Downloads the smallest bilingual MDX into a temporary library"]
async fn live_bilingual_download() {
    let root = tempfile::tempdir().unwrap();
    let sources = PersonalSources::load(root.path()).unwrap();
    let job = sources.download(Book::Cambridge).unwrap();
    let mut lib = Library::open(root.path().to_owned(), None).unwrap();
    lib.install(job.fetch(root.path()).await.unwrap()).unwrap();
    assert_eq!(job.fraction(), 1.);
    let db = lib.database(Book::Cambridge).unwrap();
    let name = db.lookup("name").unwrap();
    assert!(
        name[0]
            .readings
            .iter()
            .any(|s| s.pos == "n." && !s.zh.is_empty())
    );
}

#[tokio::test]
async fn cancelled_before_network_never_changes_the_library() {
    let dir = tempfile::tempdir().unwrap();
    let task = Download::new(Book::Idioms);
    task.cancel();
    assert!(task.fetch(dir.path()).await.is_err());
    assert_eq!(dir.path().read_dir().unwrap().count(), 0);
}

#[tokio::test]
#[ignore = "Fetches public dictionary files over HTTPS into a temporary library"]
async fn live_catalog() {
    let root = tempfile::tempdir().unwrap();
    let mut lib = Library::open(root.path().to_owned(), None).unwrap();
    for (book, key) in [
        (Book::OpenWordNet, "rizz"),
        (Book::WordNet, "light"),
        (Book::Phrases, "give up"),
        (Book::Idioms, "by/in leaps and bounds"),
        (Book::Vocabulary, "the"),
        (Book::Webster, "rain"),
        (Book::Ec, "colour"),
    ] {
        let task = Download::new(book);
        let stage = task
            .fetch(root.path())
            .await
            .unwrap_or_else(|e| panic!("{book:?} {e}"));
        lib.install(stage).unwrap();
        assert!(!task.using_fallback(), "{book:?} primary download failed");
        assert_eq!(task.fraction(), 1.);
        let db = lib.database(book).unwrap();
        assert!(!db.lookup(key).unwrap().is_empty());
        if book == Book::OpenWordNet {
            assert_eq!(db.count().unwrap(), 128_063);
            assert!(!db.lookup("good morning").unwrap().is_empty());
        }
        if book == Book::WordNet {
            assert_eq!(db.count().unwrap(), 148_897);
        }
        if book == Book::Ec {
            assert_eq!(db.lookup("download").unwrap()[0].senses, "v. 下载");
        }
        eprintln!("{book:?} {} entries", db.count().unwrap());
    }
    drop(lib);
    let lib = Library::open(root.path().to_owned(), None).unwrap();
    assert_eq!(
        lib.list().len(),
        CATALOG.iter().filter(|b| !IMPORTS.contains(b)).count()
    );
    let Route::Found(entries) = lib.lookup("give up", Source::Input).unwrap() else {
        panic!()
    };
    assert!(entries.iter().any(|e| e.book == Book::Phrases.name()));
    assert_eq!(entries[0].book, Book::Ec.name());
}
