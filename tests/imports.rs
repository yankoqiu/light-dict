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
fn bilingual_mdx_keeps_ipa_separate_and_preserves_english_punctuation() {
    let root = tempfile::tempdir().unwrap();
    let path = root.path().join("layout.mdx");
    let mut mdx = MdxBuilder::new();
    mdx.add_entry("demo", r#"<link href="oalecd9.css"><div class="cixing_tiaozhuan"><div>noun,</div><div>verb</div></div><hkey>🔑</hkey><h>demo</h>
        <brelabel>BrE</brelabel><phon>de<ptl>məʊ</ptl></phon><audio-gb>🔊</audio-gb>
        <namelabel>NAmE</namelabel><phon>demoʊ</phon><pos>noun</pos>
        <def>an example, model or test<chn>演示；示例</chn></def>
        <x-g-blk><xsymb>◆</xsymb><x>Try a demo.<chn>试试演示。</chn></x><audio-gbs-liju>🔊</audio-gbs-liju></x-g-blk>
        <pos>verb</pos><def>to show<chn>演示</chn></def>"#).unwrap();
    mdx.add_entry(
        "trial",
        r#"<link href="mwalecd.css"><div class="jumpcontent">12 ENTRIES FOUND:</div>
        <div class="ld_xs_hidden"><div class="ld_xs_hidden"><ul class="o_list">Links</ul></div>
        <span class="hpron_word ifont">/ˈtraɪəl/</span><span class="fl">noun</span>
        <span class="def_text">an experiment<span class="mw_zh">试验</span></span>
        <div class="vi_content">A trial.<span class="mw_zh">一次试验。</span></div>"#,
    )
    .unwrap();
    mdx.add_entry("idea",r#"idea<br><font color=gray>noun</font> /aɪ'dɪə/<br>E [C]<br>* a thought<br>想法<br>1. A good idea.<br>好主意。"#).unwrap();
    mdx.finish(fs::File::create(&path).unwrap()).unwrap();
    let mut lib = Library::open(root.path().to_owned(), None).unwrap();
    lib.import_file(Book::Oxford, &path).unwrap();
    let db = lib.database(Book::Oxford).unwrap();
    let demo = db.lookup("demo").unwrap().remove(0);
    assert_eq!(demo.uk.as_deref(), Some("deməʊ"));
    assert_eq!(demo.us.as_deref(), Some("demoʊ"));
    assert_eq!(demo.readings.len(), 2);
    assert_eq!(demo.readings[0].pos, "n.");
    assert_eq!(demo.readings[0].zh, "演示；示例");
    assert_eq!(demo.readings[0].en, "an example, model or test");
    assert_eq!(demo.readings[0].example.as_ref().unwrap().1, "试试演示。");
    assert_eq!(demo.readings[1].pos, "v.");
    assert_eq!(db.lookup("trial").unwrap()[0].readings[0].zh, "试验");
    let idea = db.lookup("idea").unwrap().remove(0);
    assert_eq!(idea.readings[0].pos, "n.");
    assert_eq!(idea.uk.as_deref(), Some("aɪ'dɪə"));
    assert_eq!(idea.readings[0].example.as_ref().unwrap().1, "好主意。");
    assert!(!demo.senses.contains(['🔑', '🔊', '◆']));
    assert!(demo.senses.contains("an example, model or test"));
    assert!(
        !db.lookup("trial").unwrap()[0]
            .senses
            .contains("ENTRIES FOUND")
    );
    assert!(db.lookup("idea").unwrap()[0].senses.contains("想法"));
    assert!(!db.lookup("示例").unwrap().is_empty());
}

#[test]
fn preset_ids_still_support_imports_and_the_custom_slot_is_import_only() {
    let spec: serde_json::Value =
        serde_json::from_str(include_str!("../data/imports.json")).unwrap();
    assert_eq!(spec.as_object().unwrap().len(), IMPORTS.len());
    for book in IMPORTS {
        assert_eq!(spec[book.id().as_ref()], book.name());
        assert_eq!(CATALOG.contains(&book), book != Book::UserDictionary);
        assert_eq!(book.bytes() == 0, book == Book::UserDictionary);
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
fn personal_files_keep_their_names_and_have_independent_lifetimes() {
    use light_dict::{query::Route, translator::Source};
    let root = tempfile::tempdir().unwrap();
    let files = tempfile::tempdir().unwrap();
    let open = || Library::open(root.path().to_owned(), None).unwrap();
    let mut library = open();
    // A legacy import still works and must not occupy the general import action.
    library
        .import_csv(
            Book::UserDictionary,
            "word,translation\nlight,明亮\n".as_bytes(),
        )
        .unwrap();
    let csv = files.path().join("我的生词.CSV");
    fs::write(&csv, "word,translation\nwing,机翼\n").unwrap();
    let first = library.import_file(Book::UserDictionary, &csv).unwrap();
    dictionary(files.path());
    let second = library
        .import_file(Book::UserDictionary, &files.path().join("sample.MDX"))
        .unwrap();
    assert_ne!(first, second);
    assert_eq!(library.name(first), "我的生词");
    assert_eq!(library.name(second), "sample");
    assert_eq!(
        library.database(first).unwrap().browse("wi", 0, 5).unwrap()[0].0,
        "wing"
    );
    assert!(library.import_file(Book::UserDictionary, &csv).is_err());
    let Route::Found(hits) = library.lookup("wing", Source::Input).unwrap() else {
        panic!()
    };
    assert!(
        hits.iter()
            .any(|e| e.book == "我的生词" && e.senses == "机翼")
    );
    assert!(
        hits.iter()
            .any(|e| e.book == "sample" && e.illustration.is_some())
    );
    library.toggle(second).unwrap();
    drop(library);
    let mut library = open();
    assert_eq!(library.list().len(), 3);
    assert!(
        library
            .list()
            .iter()
            .any(|i| i.book == second && i.name == "sample" && !i.enabled)
    );
    let Route::Found(hits) = library.lookup("wing", Source::Input).unwrap() else {
        panic!()
    };
    assert_eq!(hits.len(), 1);
    assert_eq!(hits[0].book, "我的生词");
    library.remove(first).unwrap();
    assert!(csv.exists());
    assert!(!open().installed(first));
    assert!(open().installed(second));
    assert!(open().installed(Book::UserDictionary));
}

#[test]
#[ignore = "Set LIGHTDICT_SAMPLE_DIR to a downloaded light-dict-data samples directory"]
fn published_samples() {
    let source = std::path::PathBuf::from(std::env::var_os("LIGHTDICT_SAMPLE_DIR").unwrap());
    let root = tempfile::tempdir().unwrap();
    let mut lib = Library::open(root.path().to_owned(), None).unwrap();
    for ext in ["mdx", "csv"] {
        let book = lib
            .import_file(
                Book::UserDictionary,
                &source.join(format!("light-dict.{ext}")),
            )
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
