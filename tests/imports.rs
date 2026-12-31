use light_dict::catalog::{Book, CATALOG, Download, IMPORTS, Library};
use mdictlib::{MddBuilder, MdxBuilder};
use std::{fs, path::Path};

fn dictionary(dir: &Path) {
    let mut mdx = MdxBuilder::new();
    mdx.header_attribute("Title", "Mini dictionary").unwrap();
    mdx.add_entry("wing", r#"<style>.obsolete{display:none}</style><script>ignore()</script><p>n. wing &amp; feather</p><p>翅膀</p><img src="img/wing.png">"#).unwrap();
    mdx.add_entry("wing", "<p>v. fly</p>").unwrap();
    mdx.add_entry("winged", "@@@LINK=wings").unwrap();
    mdx.add_entry("wings", "@@@LINK=wing").unwrap();
    mdx.add_entry("broken", "@@@LINK=absent").unwrap();
    mdx.add_entry("loop", "@@@LINK=cycle").unwrap();
    mdx.add_entry("cycle", "@@@LINK=loop").unwrap();
    mdx.add_entry(
        "remote",
        r#"<p>远处</p><img src="https://example.org/img/wing.png">"#,
    )
    .unwrap();
    mdx.finish(fs::File::create(dir.join("sample.MDX")).unwrap())
        .unwrap();
    let mut mdd = MddBuilder::new();
    mdd.add_resource(r"\img\wing.png", include_bytes!("../assets/wing.png"))
        .unwrap();
    mdd.finish(fs::File::create(dir.join("sample.mdd")).unwrap())
        .unwrap();
}

#[test]
fn local_imports_are_distinct_from_downloads() {
    let spec: serde_json::Value =
        serde_json::from_str(include_str!("../data/imports.json")).unwrap();
    assert_eq!(spec.as_object().unwrap().len(), IMPORTS.len());
    for book in IMPORTS {
        assert!(!CATALOG.contains(&book));
        assert_eq!(spec[book.id()], book.name());
        assert_eq!(book.bytes(), 0);
    }
    assert!(Book::Oxford.name().contains("英汉双解"));
    assert!(Book::MerriamWebster.name().contains("英汉双解"));
}

#[test]
fn bilingual_lookup_alias_images_reverse_and_restart() {
    let root = tempfile::tempdir().unwrap();
    let files = tempfile::tempdir().unwrap();
    dictionary(files.path());
    let path = files.path().join("sample.MDX");
    let open = || Library::open(root.path().to_owned(), None).unwrap();
    let mut lib = open();
    lib.import_file(Book::Oxford, &path).unwrap();
    assert!(lib.import_file(Book::Oxford, &path).is_err());
    fs::remove_file(files.path().join("sample.mdd")).unwrap();
    lib.import_file(Book::MerriamWebster, &path).unwrap();
    drop(files);
    drop(lib);
    let mut lib = open();
    let db = lib.database(Book::Oxford).unwrap();
    assert_eq!(db.count().unwrap(), 3);
    let hits = db.lookup("winged").unwrap();
    assert_eq!(hits.len(), 2);
    assert_eq!(hits[0].word, "wing");
    assert_eq!(hits[0].senses, "n. wing & feather\n翅膀");
    assert!(
        hits[0]
            .illustration
            .as_ref()
            .unwrap()
            .starts_with(b"\x89PNG")
    );
    assert!(db.lookup("remote").unwrap()[0].illustration.is_none());
    assert!(db.lookup("broken").unwrap().is_empty());
    assert!(db.lookup("cycle").unwrap().is_empty());
    assert_eq!(db.lookup("翅膀").unwrap()[0].word, "wing");
    assert!(
        lib.database(Book::MerriamWebster)
            .unwrap()
            .lookup("wing")
            .unwrap()[0]
            .illustration
            .is_none()
    );
    lib.remove(Book::Oxford).unwrap();
    assert_eq!(
        open()
            .database(Book::MerriamWebster)
            .unwrap()
            .count()
            .unwrap(),
        3
    );
}

#[test]
fn invalid_files_cancellation_and_orphan_resources_do_not_install() {
    let root = tempfile::tempdir().unwrap();
    let files = tempfile::tempdir().unwrap();
    dictionary(files.path());
    let mut lib = Library::open(root.path().to_owned(), None).unwrap();
    let path = files.path().join("sample.MDX");
    let job = Download::new(Book::Oxford);
    job.cancel();
    assert!(job.stage_import(root.path(), &path).is_err());
    assert!(lib.import_file(Book::WordNet, &path).is_err());
    let resources = files.path().join("sample.mdd");
    assert!(lib.import_file(Book::Oxford, &resources).is_err());
    fs::write(&resources, b"not an mdd").unwrap();
    assert!(lib.import_file(Book::Oxford, &path).is_err());
    fs::write(&path, b"not an mdx").unwrap();
    assert!(lib.import_file(Book::Oxford, &path).is_err());
    assert_eq!(fs::read_dir(root.path()).unwrap().count(), 0);
    let csv = files.path().join("words.csv");
    fs::write(&csv, "word,translation\nwing,翅膀\n").unwrap();
    lib.import_file(Book::Oxford, &csv).unwrap();
    assert_eq!(
        lib.database(Book::Oxford).unwrap().lookup("wing").unwrap()[0].senses,
        "翅膀"
    );
}

#[test]
#[ignore = "Set LIGHTDICT_SAMPLE_DIR to a downloaded light-dict-data samples directory"]
fn published_samples() {
    let source = std::path::PathBuf::from(std::env::var_os("LIGHTDICT_SAMPLE_DIR").unwrap());
    let root = tempfile::tempdir().unwrap();
    let mut lib = Library::open(root.path().to_owned(), None).unwrap();
    for ext in ["mdx", "csv"] {
        let book = Book::UserDictionary;
        lib.import_file(book, &source.join(format!("light-dict.{ext}")))
            .unwrap();
        let db = lib.database(book).unwrap();
        assert_eq!(db.count().unwrap(), 4);
        assert_eq!(db.lookup("翅膀").unwrap()[0].word, "wing");
        if ext == "mdx" {
            assert!(db.lookup("wings").unwrap()[0].illustration.is_some());
        }
        lib.remove(book).unwrap();
    }
}
