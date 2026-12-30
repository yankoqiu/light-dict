use light_dict::{
    catalog::{Book, Download, Library},
    query::Route,
    translator::Source,
};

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
        assert_eq!(task.fraction(), 1.);
        let db = lib.database(book).unwrap();
        assert!(!db.lookup(key).unwrap().is_empty());
        eprintln!("{book:?} {} entries", db.count().unwrap());
    }
    drop(lib);
    let lib = Library::open(root.path().to_owned(), None).unwrap();
    assert_eq!(lib.list().len(), 5);
    let Route::Found(entries) = lib.lookup("give up", Source::Input).unwrap() else {
        panic!()
    };
    assert!(entries.iter().any(|e| e.book == Book::Phrases.name()));
}
