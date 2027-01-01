//! Pinned bilingual downloads and optional per-user overrides.
use super::*;
use serde::Deserialize;
use std::collections::BTreeMap;

const CONFIG: &str = "个人词典清单无效，请检查 personal-sources.json";
const ARCHIVE: &str = "压缩包应包含一部 MDX 和可选的同名 MDD";
const LIMIT: u64 = 1024 * 1024 * 1024;

pub(super) fn builtin(book: Book) -> Option<&'static PersonalSource> {
    static SOURCES: LazyLock<PersonalSources> = LazyLock::new(|| {
        PersonalSources::parse(include_bytes!("../../data/bilingual.json").as_slice())
            .expect("invalid bilingual dictionary manifest")
    });
    SOURCES.get(book)
}

#[derive(Default, Deserialize)]
pub struct PersonalSources {
    books: BTreeMap<String, PersonalSource>,
}

#[derive(Clone, Deserialize)]
pub struct PersonalSource {
    pub edition: String,
    cache: Option<PathBuf>,
    format: Format,
    file: Part,
    images: Option<Part>,
}

#[derive(Clone, Copy, PartialEq, Deserialize)]
#[serde(rename_all = "lowercase")]
enum Format {
    Mdx,
    Zip,
}

#[derive(Clone, Deserialize)]
struct Part {
    url: String,
    bytes: u64,
    sha256: String,
}

impl PersonalSources {
    pub fn load(dir: &Path) -> Result<Self> {
        let path = dir.join("personal-sources.json");
        let input = match File::open(path) {
            Ok(f) => f,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Self::default()),
            Err(_) => return Err(CONFIG),
        };
        if input.metadata().map_err(|_| CONFIG)?.len() > 65536 {
            return Err(CONFIG);
        }
        Self::parse(input)
    }

    fn parse(input: impl Read) -> Result<Self> {
        let list: Self = serde_json::from_reader(input).map_err(|_| CONFIG)?;
        for (id, source) in &list.books {
            if ![Book::Oxford, Book::MerriamWebster, Book::Cambridge]
                .iter()
                .any(|b| b.id() == id.as_str())
                || source.edition.trim().is_empty()
                || source.edition.chars().count() > 48
                || source.cache.as_ref().is_some_and(|p| !p.is_absolute())
                || (source.format == Format::Zip && source.images.is_some())
            {
                return Err(CONFIG);
            }
            for part in std::iter::once(&source.file).chain(source.images.iter()) {
                let url = reqwest::Url::parse(&part.url).map_err(|_| CONFIG)?;
                if url.scheme() != "https"
                    || url.host_str().is_none()
                    || !url.username().is_empty()
                    || url.password().is_some()
                    || url.fragment().is_some()
                    || !(1..=LIMIT).contains(&part.bytes)
                    || part.sha256.len() != 64
                    || !part.sha256.bytes().all(|c| c.is_ascii_hexdigit())
                {
                    return Err(CONFIG);
                }
            }
        }
        Ok(list)
    }

    pub fn get(&self, book: Book) -> Option<&PersonalSource> {
        self.books.get(book.id().as_ref())
    }

    pub fn download(&self, book: Book) -> Result<Download> {
        let mut job = Download::new(book);
        if let Some(source) = self.get(book) {
            job.personal = Some(source.clone());
        } else if builtin(book).is_none() {
            return Err(MISSING);
        }
        Ok(job)
    }
}

impl PersonalSource {
    pub fn bytes(&self) -> u64 {
        self.file.bytes + self.images.as_ref().map_or(0, |v| v.bytes)
    }

    pub(super) async fn stage(&self, job: &Download, root: &Path) -> Result<Staged> {
        job.check()?;
        fs::create_dir_all(root).map_err(|_| DISK)?;
        let tmp = tempfile::tempdir_in(root).map_err(|_| DISK)?;
        let client = reqwest::Client::builder()
            .https_only(true)
            .redirect(redirect_policy())
            .connect_timeout(Duration::from_secs(15))
            .read_timeout(Duration::from_secs(45))
            .timeout(Duration::from_secs(3600))
            .user_agent("LightDict/dictionaries")
            .build()
            .map_err(|_| NET)?;
        let extension = match self.format {
            Format::Mdx => "mdx",
            Format::Zip => "zip",
        };
        for (part, ext) in std::iter::once((&self.file, extension))
            .chain(self.images.iter().map(|images| (images, "mdd")))
        {
            job.check()?;
            let dest = tmp.path().join(format!("book.{ext}"));
            let local = self
                .cache
                .as_ref()
                .map(|dir| dir.join(format!("{}.{ext}", job.book.id())));
            if let Some(path) = local.filter(|p| p.is_file()) {
                // Verify a snapshot. The original cannot change under the importer.
                let mut input = File::open(path).map_err(|_| DISK)?;
                let mut output = File::create(&dest).map_err(|_| DISK)?;
                let mut buf = vec![0u8; 128 * 1024];
                let mut sha = Sha256::new();
                let mut size = 0;
                loop {
                    job.check()?;
                    let n = input.read(&mut buf).map_err(|_| DISK)?;
                    if n == 0 {
                        break;
                    }
                    size += n as u64;
                    if size > part.bytes {
                        return Err(SOURCE);
                    }
                    output.write_all(&buf[..n]).map_err(|_| DISK)?;
                    sha.update(&buf[..n]);
                    job.received.fetch_add(n as u64, Ordering::Relaxed);
                }
                verify(size, part.bytes, sha, &part.sha256)?;
            } else {
                tokio::select! {
                    result = job.download(&client, &part.url, &dest, part.bytes, &part.sha256) => result?,
                    _ = async {
                        while !job.cancelled() {
                            tokio::time::sleep(Duration::from_millis(100)).await;
                        }
                    } => return Err(CANCELED),
                }
            }
        }
        if self.format == Format::Zip {
            unpack(job, tmp.path())?;
        }
        job.stage_import(root, &tmp.path().join("book.mdx"))
    }
}

// Archive member paths are never destination paths. Ignore CSS, scripts, and unrelated files.
fn unpack(job: &Download, dir: &Path) -> Result<()> {
    let mut zip = zip::ZipArchive::new(File::open(dir.join("book.zip")).map_err(|_| DISK)?)
        .map_err(|_| ARCHIVE)?;
    let mut title = None;
    let mut primary = false;
    for i in 0..zip.len() {
        job.check()?;
        let mut file = zip.by_index(i).map_err(|_| ARCHIVE)?;
        let name = file.name().map_err(|_| ARCHIVE)?;
        let Some((base, ext)) = name.rsplit_once('.') else {
            continue;
        };
        let ext = ext.to_ascii_lowercase();
        if !matches!(ext.as_str(), "mdx" | "mdd") {
            continue;
        }
        let path = dir.join(format!("book.{ext}"));
        if !file.is_file()
            || path.exists()
            || !(1..=LIMIT).contains(&file.size())
            || title.get_or_insert_with(|| base.to_owned()) != base
        {
            return Err(ARCHIVE);
        }
        primary |= ext == "mdx";
        let mut output = File::create(path).map_err(|_| DISK)?;
        let mut buf = vec![0u8; 128 * 1024];
        let mut size = 0;
        loop {
            job.check()?;
            let n = file.read(&mut buf).map_err(|_| ARCHIVE)?;
            if n == 0 {
                break;
            }
            size += n as u64;
            if size > file.size() {
                return Err(ARCHIVE);
            }
            output.write_all(&buf[..n]).map_err(|_| DISK)?;
        }
        if size != file.size() {
            return Err(ARCHIVE);
        }
    }
    if !primary {
        return Err(ARCHIVE);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builtin_bilingual_downloads_use_release_assets() {
        let sources: PersonalSources =
            serde_json::from_str(include_str!("../../data/bilingual.json")).unwrap();
        assert_eq!(sources.books.len(), 3);
        let asset =
            reqwest::Url::parse("https://release-assets.githubusercontent.com/file").unwrap();
        for source in sources.books.values() {
            for part in std::iter::once(&source.file).chain(source.images.iter()) {
                let url = reqwest::Url::parse(&part.url).unwrap();
                assert!(release_redirect(std::slice::from_ref(&url), &asset));
            }
        }
    }

    #[test]
    fn personal_sources_are_local_and_cannot_override_the_public_catalog() {
        let dir = tempfile::tempdir().unwrap();
        let cfg = dir.path().join("personal-sources.json");
        assert!(
            PersonalSources::load(dir.path())
                .unwrap()
                .get(Book::Oxford)
                .is_none()
        );
        let source = serde_json::json!({
            "edition":"test", "format":"mdx",
            "file":{"url":"https://example.org/data.mdx","bytes":3,"sha256":"0".repeat(64)}
        });
        for name in ["ecdict", "webster", "user-dictionary", "../file"] {
            fs::write(
                &cfg,
                serde_json::json!({"books":{(name):&source}}).to_string(),
            )
            .unwrap();
            assert!(PersonalSources::load(dir.path()).is_err());
        }
        for url in [
            "http://example.org/a.mdx",
            "file:///data.mdx",
            "https://user:secret@example.org/a.mdx",
        ] {
            let mut bad = source.clone();
            bad["file"]["url"] = url.into();
            fs::write(
                &cfg,
                serde_json::json!({"books":{"oxford":bad}}).to_string(),
            )
            .unwrap();
            assert!(PersonalSources::load(dir.path()).is_err());
        }
    }

    #[tokio::test]
    async fn personal_zip_checks_the_digest_and_preserves_the_original() {
        let root = tempfile::tempdir().unwrap();
        let cache = tempfile::tempdir().unwrap();
        let file = cache.path().join("oxford.zip");
        let mut mdx = mdictlib::MdxBuilder::new();
        mdx.add_entry("wing", "翅膀").unwrap();
        let sample = cache.path().join("sample.mdx");
        mdx.finish(File::create(&sample).unwrap()).unwrap();
        let sample = fs::read(sample).unwrap();
        let mut writer = zip::ZipWriter::new(File::create(&file).unwrap());
        for (name, data) in [
            ("sub/sample.mdx", sample.as_slice()),
            ("sub/ignored.js", b"ignored".as_slice()),
        ] {
            writer
                .start_file(name, zip::write::SimpleFileOptions::default())
                .unwrap();
            writer.write_all(data).unwrap();
        }
        drop(writer.finish().unwrap());
        let content = fs::read(&file).unwrap();
        let cfg = root.path().join("personal-sources.json");
        let json = serde_json::json!({"books":{"oxford":{
            "cache":cache.path(),"format":"zip","edition":"Test",
            "file":{"url":"https://example.org/unused.zip","bytes":content.len(),
                    "sha256":Sha256::digest(&content).iter().map(|n|format!("{n:02x}")).collect::<String>()}
        }}});
        fs::write(cfg, json.to_string()).unwrap();
        let list = PersonalSources::load(root.path()).unwrap();
        let job = || list.download(Book::Oxford).unwrap();
        let stopped = job();
        stopped.cancel();
        assert!(matches!(stopped.fetch(root.path()).await, Err(CANCELED)));
        let stage = job().fetch(root.path()).await.unwrap();
        let mut library = Library::open(root.path().to_owned(), None).unwrap();
        library.install(stage).unwrap();
        assert!(
            !library
                .database(Book::Oxford)
                .unwrap()
                .lookup("wing")
                .unwrap()
                .is_empty()
        );
        assert_eq!(fs::read(&file).unwrap(), content);
        fs::write(&file, vec![0; content.len()]).unwrap();
        assert!(matches!(job().fetch(root.path()).await, Err(SOURCE)));
        assert!(library.installed(Book::Oxford));
    }

    #[tokio::test]
    #[ignore = "Set LIGHTDICT_TEST_PERSONAL to a directory with a personal source list"]
    async fn check_private_dictionaries() {
        let cfg = PathBuf::from(std::env::var_os("LIGHTDICT_TEST_PERSONAL").unwrap());
        let sources = PersonalSources::load(&cfg).unwrap();
        let dir = tempfile::tempdir().unwrap();
        let mut lib = Library::open(dir.path().to_owned(), None).unwrap();
        let mut tested = 0;
        for book in IMPORTS {
            if sources.get(book).is_none() {
                continue;
            }
            eprintln!("{book:?} checking");
            let job = sources.download(book).unwrap();
            let staged = job.fetch(dir.path()).await.unwrap();
            assert_eq!(job.fraction(), 1.);
            {
                let db =
                    rusqlite::Connection::open(staged.dir.path().join("index.sqlite")).unwrap();
                let pictures = db
                    .query_row("SELECT count(*) FROM illustration", [], |r| {
                        r.get::<_, usize>(0)
                    })
                    .unwrap_or_default();
                eprintln!("{book:?} entries with images={pictures}");
            }
            lib.install(staged).unwrap();
            let dict = lib.database(book).unwrap();
            let mut hits = 0;
            let mut bilingual = 0;
            for term in ["light", "book", "run", "water", "school", "hello"] {
                let entries = dict.lookup(term).unwrap();
                hits += usize::from(!entries.is_empty());
                bilingual += usize::from(
                    entries
                        .iter()
                        .any(|e| e.senses.chars().any(crate::query::is_han)),
                );
            }
            eprintln!(
                "{book:?} count={} hits={hits} bilingual={bilingual}",
                dict.count().unwrap()
            );
            assert!(hits >= 4 && bilingual >= 4);
            tested += 1;
        }
        assert!(tested > 0);
    }
}
