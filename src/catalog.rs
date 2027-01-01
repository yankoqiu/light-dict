//! Fixed, user-initiated downloads and a multi-dictionary read-only library.
use crate::{
    Result,
    dictionary::{self, Dictionary, Entry},
    query,
    translator::Source,
};
use sha2::{Digest, Sha256};
use std::{
    borrow::Cow,
    fs::{self, File},
    io::{BufRead, BufReader, BufWriter, Read, Write},
    path::{Path, PathBuf},
    sync::{
        LazyLock, Mutex,
        atomic::{AtomicBool, AtomicU64, Ordering},
    },
    time::Duration,
};
use tempfile::TempDir;
use uuid::Uuid;

mod personal;
pub use personal::{PersonalSource, PersonalSources};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Book {
    Local,
    Sample,
    Ec,
    OpenWordNet,
    WordNet,
    Phrases,
    Idioms,
    Vocabulary,
    Webster,
    Cambridge,
    Oxford,
    MerriamWebster,
    /// General import action and legacy single-file index.
    UserDictionary,
    /// An independent dictionary owned by the user.
    Personal(Uuid),
}
/// Preset IDs remain valid for CLI imports and existing indexes.
pub const IMPORTS: [Book; 4] = [
    Book::Oxford,
    Book::MerriamWebster,
    Book::Cambridge,
    Book::UserDictionary,
];
static IMPORT_NAMES: LazyLock<std::collections::BTreeMap<String, String>> = LazyLock::new(|| {
    serde_json::from_str(include_str!("../data/imports.json")).expect("invalid import names")
});
pub const CATALOG: [Book; 10] = [
    Book::Oxford,
    Book::MerriamWebster,
    Book::Cambridge,
    Book::Ec,
    Book::OpenWordNet,
    Book::WordNet,
    Book::Phrases,
    Book::Idioms,
    Book::Vocabulary,
    Book::Webster,
];

const LEARNING: &str = "https://github.com/tema4p/english-vocabulary";
const DISK: &str = "无法写入词典，请检查存储空间和目录权限";
const INVALID: &str = "词典数据异常，请稍后重试";
const CANCELED: &str = "已取消下载";
const NET: &str = "无法下载，请检查网络能否访问词典来源，再重试";
const SOURCE: &str = "词典文件大小或校验值不符，已停止安装";
const MISSING: &str = "未找到这部词典";

struct Asset(&'static str, u64, &'static str);

// Only trust the manifest reviewed and shipped with this application. A
// change to a remote release cannot change either digest or the install path.
#[derive(serde::Deserialize)]
struct Manifest {
    schema: u32,
    books: Vec<Package>,
}

#[derive(serde::Deserialize)]
#[serde(rename_all = "camelCase")]
struct Package {
    id: String,
    url: String,
    bytes: u64,
    sha256: String,
    database_bytes: u64,
    database_sha256: String,
    entries: usize,
}

static RELEASE: LazyLock<Manifest> = LazyLock::new(|| {
    serde_json::from_str(include_str!("../data/releases.json"))
        .expect("invalid dictionary manifest")
});

const EC: &[Asset] = &[
    Asset(
        "skywind3000/ECDICT/39cfb9672c0906b63569e0453c2e6abfb9ab182a/ecdict.csv",
        66009548,
        "D1ECBDF9EE2B920AFB6F430CA6B6BB9F559588CF0DFF86E04BD255F9390843CC",
    ),
    Asset(
        "open-dict-data/ipa-dict/972cd67dd5f96bc5660e28070cde26e3928abcd7/data/en_UK.txt",
        1684124,
        "221394CAEF0CF723B4F2DF81A98AC33191293257B88AED5B1FB89466D3A0DC77",
    ),
    Asset(
        "open-dict-data/ipa-dict/972cd67dd5f96bc5660e28070cde26e3928abcd7/data/en_US.txt",
        3180267,
        "2AF6F154A5C363275F052D1F85ACEDEF38ED185CA9745AA4314BE77F6B70DE67",
    ),
];
impl Book {
    pub fn id(self) -> Cow<'static, str> {
        Cow::Borrowed(match self {
            Self::Local => "local",
            Self::Sample => "sample",
            Self::Ec => "ecdict",
            Self::OpenWordNet => "oewn-2026",
            Self::WordNet => "wordnet",
            Self::Phrases => "phrasal-verbs",
            Self::Idioms => "idioms",
            Self::Vocabulary => "vocabulary",
            Self::Webster => "webster",
            Self::Cambridge => "cambridge",
            Self::Oxford => "oxford",
            Self::MerriamWebster => "merriam-webster",
            Self::UserDictionary => "user-dictionary",
            Self::Personal(id) => return Cow::Owned(format!("personal-{id}")),
        })
    }
    pub fn name(self) -> &'static str {
        match self {
            Self::Ec => "ECDICT 英汉词典",
            Self::OpenWordNet => "Open English Wordnet 2026",
            Self::WordNet => "WordNet 3.1 英英词典",
            Self::Webster => "韦氏英英词典（历史版）",
            Self::Cambridge | Self::Oxford | Self::MerriamWebster | Self::UserDictionary => {
                &IMPORT_NAMES[self.id().as_ref()]
            }
            Self::Personal(_) => "个人词典",
            Self::Phrases => "英语短语动词",
            Self::Idioms => "英语习语",
            Self::Vocabulary => "核心英语词汇",
            Self::Local => "本地词典",
            Self::Sample => "轻词示例词典",
        }
    }
    pub fn description(self) -> &'static str {
        match self {
            Self::Ec => "社区汇编 · 英汉释义、词形变化与英美音标",
            Self::OpenWordNet => "英英释义与例句 · 收录新词和现代用法",
            Self::WordNet => "普林斯顿大学 · 英文释义与例句，2011 年版",
            Self::Webster => "古登堡计划转录本 · 部分词义已过时或缺失",
            Self::Phrases => "社区学习词表 · 短语动词与简明中译",
            Self::Idioms => "社区学习词表 · 英语习语与简明中译",
            Self::Vocabulary => "社区学习词表 · 常用英语单词与简明中译",
            Self::Cambridge | Self::Oxford | Self::MerriamWebster => {
                &personal::builtin(self)
                    .expect("missing bilingual source")
                    .edition
            }
            Self::Local | Self::UserDictionary | Self::Personal(_) => "从本机导入的词典",
            Self::Sample => "内置示例",
        }
    }
    pub fn source(self) -> Option<(&'static str, &'static str)> {
        match self {
            Self::Ec => Some(("ECDICT + ipa-dict", "https://github.com/skywind3000/ECDICT")),
            Self::OpenWordNet => Some(("Open English Wordnet", "https://en-word.net/downloads")),
            Self::WordNet => Some(("WordNet 3.1", "https://wordnet.princeton.edu/")),
            Self::Phrases | Self::Idioms | Self::Vocabulary => {
                Some(("GitHub Vocabulary", LEARNING))
            }
            Self::Webster => Some((
                "Matt Reagan · GPL 2.0",
                "https://github.com/matthewreagan/WebstersEnglishDictionary",
            )),
            _ => None,
        }
    }
    pub fn learning(self) -> bool {
        matches!(self, Self::Phrases | Self::Idioms | Self::Vocabulary)
    }
    fn assets(self) -> &'static [Asset] {
        match self {
            Self::Ec => EC,
            Self::OpenWordNet => &[Asset(
                "https://en-word.net/downloads/english-wordnet-2026.zip",
                9620739,
                "8A53511788BC8C93192BB4ABB27A9A0BC257CEBE09BFECE2A1F6B364D350FB20",
            )],
            Self::WordNet => &[
                Asset(
                    "moos/wordnet-db/9e5cbc56523450c50d6655c8ba47bcb9fabf7935/dict/data.noun",
                    15325523,
                    "2CAD22FE43461EE7AE61A564AE6A518C57445C8597E53542CADDB5C26A6A5D94",
                ),
                Asset(
                    "moos/wordnet-db/9e5cbc56523450c50d6655c8ba47bcb9fabf7935/dict/data.verb",
                    2778475,
                    "EB1CF196DAB6E1B815A1C86FA20C909FB7413B2F34250D7FE60A0FB35EF59E03",
                ),
                Asset(
                    "moos/wordnet-db/9e5cbc56523450c50d6655c8ba47bcb9fabf7935/dict/data.adj",
                    3167437,
                    "CA1033BF627EB95F6CBB2864F8990BE8E6A01A3C182E7D7C7094CCF8EAD242CC",
                ),
                Asset(
                    "moos/wordnet-db/9e5cbc56523450c50d6655c8ba47bcb9fabf7935/dict/data.adv",
                    520168,
                    "AEA301F39AC1B24BE9A880DBC6CC6331BC5391F58C7525A1B298A13C922F2ED3",
                ),
            ],
            Self::Webster => &[Asset(
                "matthewreagan/WebstersEnglishDictionary/6fb9c92420c3a323e74ffb9d577409f4431cc42a/dictionary_compact.json",
                22458933,
                "16B12847A47CC1202E5E40A3A44B9ED2F749D23C0A5F0AD11FCBD4E8C6C3E33D",
            )],
            Self::Phrases => &[Asset(
                "tema4p/english-vocabulary/ec22fb574cedddc9d8908c1f55a33da40c288670/content/phrasal-verbs/English_Phrasal_Verbs_in_Action_ZH.txt",
                122090,
                "6268FA6C21533C871FB8282DA3653B9EB3D49F9C1C8376EFB946704F23FE07EC",
            )],
            Self::Idioms => &[Asset(
                "tema4p/english-vocabulary/ec22fb574cedddc9d8908c1f55a33da40c288670/content/idioms/English_Idioms_in_Action_ZH.txt",
                128397,
                "71414CAC37DDDE26A8DE468242838684BCF22D0C2B0019A19AC96556D0570323",
            )],
            Self::Vocabulary => &[Asset(
                "tema4p/english-vocabulary/ec22fb574cedddc9d8908c1f55a33da40c288670/content/vocabulary/Oxford_5000_English_Vocabulary_ZH.txt",
                155977,
                "CFA3FF9D2E152D621B4DE2666D02F737AAADEA90761040F0D819C689B14681C2",
            )],
            _ => &[],
        }
    }
    fn package(self) -> Option<&'static Package> {
        if RELEASE.schema != 1 || !matches!(self, Self::OpenWordNet | Self::WordNet | Self::Webster)
        {
            return None;
        }
        RELEASE.books.iter().find(|p| p.id == self.id())
    }
    fn source_bytes(self) -> u64 {
        self.assets().iter().map(|a| a.1).sum()
    }
    pub fn bytes(self) -> u64 {
        if let Some(source) = personal::builtin(self) {
            return source.bytes();
        }
        self.package()
            .map_or_else(|| self.source_bytes(), |p| p.bytes)
    }
    fn path(self, dir: &Path) -> PathBuf {
        dir.join(format!("{}.sqlite", self.id()))
    }
}

#[derive(Clone)]
pub struct Info {
    pub book: Book,
    pub name: String,
    pub count: usize,
    pub enabled: bool,
    pub managed: bool,
}
struct Volume {
    info: Info,
    db: Dictionary,
}
impl Volume {
    fn order(&self) -> (u8, &str) {
        match self.info.book {
            Book::Cambridge | Book::Oxford | Book::MerriamWebster | Book::UserDictionary => (0, ""),
            Book::Personal(_) => (0, &self.info.name),
            Book::Local | Book::Ec => (1, ""),
            Book::OpenWordNet => (2, ""),
            Book::WordNet => (3, ""),
            Book::Phrases | Book::Idioms | Book::Vocabulary => (4, ""),
            _ => (5, ""),
        }
    }
}

fn personal_title(path: &Path) -> Result<&str> {
    path.file_stem()
        .and_then(|s| s.to_str())
        .map(str::trim)
        .filter(|s| !s.is_empty() && !s.contains(char::is_control))
        .ok_or("请使用有效的词典文件名")
}
pub struct Library {
    dir: PathBuf,
    volumes: Vec<Volume>,
}
impl Library {
    pub fn open(dir: PathBuf, base: Option<&Path>) -> Result<Self> {
        let mut lib = Self {
            dir,
            volumes: Vec::new(),
        };
        if let Some(path) = base {
            let db = Dictionary::open(path)?;
            let book = if db.count()? == 770238
                && db
                    .lookup("colour")?
                    .iter()
                    .any(|e| e.word.eq_ignore_ascii_case("colour"))
            {
                Book::Ec
            } else {
                Book::Local
            };
            lib.push(book, db, false)?;
        }
        for book in CATALOG.into_iter().chain([Book::UserDictionary]) {
            let path = book.path(&lib.dir);
            if path.is_file() && !lib.installed(book) {
                lib.push(book, Dictionary::open(&path)?, true)?;
            }
        }
        // Read only indexes created by the personal importer. Never treat a
        // source filename or a path supplied by a dictionary as an index path.
        if lib.dir.is_dir() {
            for item in fs::read_dir(&lib.dir).map_err(|_| DISK)? {
                let item = item.map_err(|_| DISK)?;
                let path = item.path();
                if let Some(id) = path
                    .file_stem()
                    .and_then(|s| s.to_str())
                    .and_then(|s| s.strip_prefix("personal-"))
                    .and_then(|s| Uuid::parse_str(s).ok())
                    && path == Book::Personal(id).path(&lib.dir)
                    && item.file_type().is_ok_and(|t| t.is_file())
                {
                    lib.push(Book::Personal(id), Dictionary::open(&path)?, true)?;
                }
            }
        }
        if lib.volumes.is_empty() {
            lib.push(Book::Sample, Dictionary::sample()?, false)?;
        }
        if !lib.volumes.iter().any(|v| v.info.enabled) {
            lib.volumes[0].info.enabled = true;
        }
        Ok(lib)
    }
    fn disabled(&self, book: Book) -> PathBuf {
        self.dir.join(format!("{}.off", book.id()))
    }
    fn push(&mut self, book: Book, db: Dictionary, managed: bool) -> Result<()> {
        let info = Info {
            book,
            name: if matches!(book, Book::Personal(_)) {
                db.personal_name()?
            } else {
                book.name().to_owned()
            },
            count: db.count()?,
            enabled: !self.disabled(book).is_file(),
            managed,
        };
        self.volumes.push(Volume { info, db });
        self.volumes.sort_by(|a, b| a.order().cmp(&b.order()));
        Ok(())
    }
    pub fn installed(&self, b: Book) -> bool {
        self.volumes.iter().any(|v| v.info.book == b)
    }
    pub fn list(&self) -> Vec<Info> {
        self.volumes.iter().map(|v| v.info.clone()).collect()
    }
    pub fn name(&self, b: Book) -> &str {
        self.volumes
            .iter()
            .find(|v| v.info.book == b)
            .map_or_else(|| b.name(), |v| v.info.name.as_str())
    }
    pub fn database(&self, b: Book) -> Result<&Dictionary> {
        self.volumes
            .iter()
            .find(|v| v.info.book == b)
            .map(|v| &v.db)
            .ok_or(MISSING)
    }
    pub fn toggle(&mut self, b: Book) -> Result<()> {
        let path = self.disabled(b);
        let enabled = self.volumes.iter().filter(|v| v.info.enabled).count();
        let v = self
            .volumes
            .iter_mut()
            .find(|v| v.info.book == b)
            .ok_or(MISSING)?;
        if v.info.enabled && enabled == 1 {
            return Err("至少要启用一部词典");
        }
        fs::create_dir_all(&self.dir).map_err(|_| DISK)?;
        if v.info.enabled {
            fs::write(path, []).map_err(|_| DISK)?
        } else if path.exists() {
            fs::remove_file(path).map_err(|_| DISK)?
        }
        v.info.enabled = !v.info.enabled;
        Ok(())
    }
    pub fn remove(&mut self, b: Book) -> Result<()> {
        let i = self
            .volumes
            .iter()
            .position(|v| v.info.book == b && v.info.managed)
            .ok_or("只能移除单独下载或导入的词典")?;
        let path = b.path(&self.dir);
        let marker = self.disabled(b);
        if marker.exists() {
            fs::remove_file(marker).map_err(|_| DISK)?
        }
        // Close the read-only SQLite handle before removal on Windows.
        self.volumes.remove(i);
        if fs::remove_file(&path).is_err() {
            self.push(b, Dictionary::open(&path)?, true)?;
            return Err("无法移除词典，请稍后重试");
        }
        if self.volumes.is_empty() {
            self.push(Book::Sample, Dictionary::sample()?, false)?
        }
        if !self.volumes.iter().any(|v| v.info.enabled) {
            self.toggle(self.volumes[0].info.book)?
        }
        Ok(())
    }
    pub fn lookup(&self, text: &str, source: Source) -> Result<query::Route> {
        query::check_text(text)?;
        let mut hits: Vec<(i64, Entry)> = Vec::new();
        for v in self.volumes.iter().filter(|v| v.info.enabled) {
            for (rank, mut e) in v.db.ranked_lookup(text)? {
                if hits
                    .iter()
                    .any(|(_, h)| h.word == e.word && h.senses == e.senses)
                {
                    continue;
                }
                e.book = v.info.name.clone();
                e.phrase = v.db.related_phrase(&e.word).unwrap_or_default();
                hits.push((rank, e));
            }
        }
        // Preserve book order for ties but compare reverse matches across enabled books.
        if self.volumes.len() > 1 && text.contains(query::is_han) {
            hits.sort_by_key(|(rank, _)| *rank);
        }
        Ok(query::route(dictionary::entries(hits), text, source))
    }
    pub fn import_csv(&mut self, book: Book, input: impl std::io::Read) -> Result<()> {
        if !IMPORTS.contains(&book) {
            return Err("不支持此导入来源");
        }
        if self.installed(book) {
            return Err("这部词典已导入，如需替换请先在词典页移除");
        }
        fs::create_dir_all(&self.dir).map_err(|_| DISK)?;
        let dir = tempfile::tempdir_in(&self.dir).map_err(|_| DISK)?;
        dictionary::import(input, &dir.path().join("index.sqlite"))?;
        self.install(Staged { book, dir })
    }
    fn check_personal_title(&self, title: &str) -> Result<()> {
        let key = dictionary::normalize(title);
        if self
            .volumes
            .iter()
            .any(|v| dictionary::normalize(&v.info.name) == key)
        {
            return Err("同名词典已存在，请先更改文件名或移除旧词典");
        }
        Ok(())
    }
    pub fn check_import(&self, book: Book, path: &Path) -> Result<()> {
        if !IMPORTS.contains(&book) {
            return Err("不支持此导入来源");
        }
        if book == Book::UserDictionary {
            return self.check_personal_title(personal_title(path)?);
        }
        if self.installed(book) {
            return Err("这部词典已导入，如需替换请先在词典页移除");
        }
        Ok(())
    }
    pub fn import_file(&mut self, book: Book, path: &Path) -> Result<Book> {
        self.check_import(book, path)?;
        let staged = Download::new(book).stage_import(&self.dir, path)?;
        let installed = staged.book;
        self.install(staged)?;
        Ok(installed)
    }
    pub fn install(&mut self, staged: Staged) -> Result<()> {
        let b = staged.book;
        let dest = b.path(&self.dir);
        if self.installed(b) || dest.exists() {
            return Err("这部词典已安装");
        }
        if matches!(b, Book::Personal(_)) {
            let name =
                Dictionary::open(&staged.dir.path().join("index.sqlite"))?.personal_name()?;
            self.check_personal_title(&name)?;
        }
        let marker = self.disabled(b);
        if marker.exists() {
            fs::remove_file(marker).map_err(|_| DISK)?
        }
        fs::rename(staged.dir.path().join("index.sqlite"), &dest).map_err(|_| DISK)?;
        self.push(b, Dictionary::open(&dest)?, true)?;
        self.volumes.retain(|v| v.info.book != Book::Sample);
        Ok(())
    }
}

pub struct Staged {
    book: Book,
    dir: TempDir,
}

pub struct Download {
    pub book: Book,
    personal: Option<PersonalSource>,
    received: AtomicU64,
    fallback: AtomicBool,
    cancelled: AtomicBool,
    result: Mutex<Option<Result<()>>>,
}
impl Download {
    pub fn new(book: Book) -> Self {
        Self {
            book,
            personal: None,
            received: AtomicU64::new(0),
            fallback: AtomicBool::new(false),
            cancelled: AtomicBool::new(false),
            result: Mutex::default(),
        }
    }
    pub fn cancel(&self) {
        self.cancelled.store(true, Ordering::Release);
    }
    pub fn cancelled(&self) -> bool {
        self.cancelled.load(Ordering::Acquire)
    }
    pub fn result(&self) -> Option<Result<()>> {
        *self.result.lock().unwrap()
    }
    pub fn finish(&self, r: Result<()>) {
        *self.result.lock().unwrap() = Some(if r.is_err() && self.cancelled() {
            Err(self.cancel_message())
        } else {
            r
        });
    }
    pub fn fraction(&self) -> f32 {
        self.received.load(Ordering::Relaxed) as f32 / self.total_bytes().max(1) as f32
    }
    pub fn using_fallback(&self) -> bool {
        self.fallback.load(Ordering::Acquire)
    }
    pub fn total_bytes(&self) -> u64 {
        if let Some(source) = &self.personal {
            source.bytes()
        } else if self.using_fallback() {
            self.book.source_bytes()
        } else {
            self.book.bytes()
        }
    }
    pub fn cancel_message(&self) -> &'static str {
        if self.book == Book::UserDictionary {
            "已取消导入"
        } else {
            CANCELED
        }
    }
    fn check(&self) -> Result<()> {
        if self.cancelled() {
            Err(self.cancel_message())
        } else {
            Ok(())
        }
    }
    /// Always stage in a private directory on the library volume. The UI
    /// worker takes the library lock only to install a completed index.
    pub fn stage_import(&self, root: &Path, path: &Path) -> Result<Staged> {
        self.check()?;
        if !IMPORTS.contains(&self.book) {
            return Err("不支持此导入来源");
        }
        if !path.is_file() {
            return Err("无法打开词典文件");
        }
        fs::create_dir_all(root).map_err(|_| DISK)?;
        let dir = tempfile::tempdir_in(root).map_err(|_| DISK)?;
        let dest = dir.path().join("index.sqlite");
        match path
            .extension()
            .and_then(|s| s.to_str())
            .unwrap_or("")
            .to_ascii_lowercase()
            .as_str()
        {
            "csv" => {
                let file = File::open(path).map_err(|_| "无法打开 CSV")?;
                dictionary::import(SourceFile(file, &self.cancelled), &dest)?;
            }
            "mdx" => {
                let mdd = ["mdd", "MDD"]
                    .map(|ext| path.with_extension(ext))
                    .into_iter()
                    .find(|p| p.is_file());
                dictionary::mdict::import(path, mdd.as_deref(), &dest, || self.check())?;
            }
            "mdd" => return Err("MDD 是配套资源，请选择同名的 MDX 词典"),
            _ => return Err("请选择 MDX 词典或 UTF-8 CSV 文件"),
        }
        self.check()?;
        if Dictionary::open(&dest)?.count()? == 0 {
            return Err(INVALID);
        }
        let book = if self.book == Book::UserDictionary {
            let title = personal_title(path)?;
            // Keep the display name with the index so install and removal
            // stay atomic and the original path never needs to be stored.
            let db = rusqlite::Connection::open(&dest).map_err(|_| DISK)?;
            db.execute("CREATE TABLE personal_dictionary(name TEXT NOT NULL)", [])
                .map_err(|_| DISK)?;
            db.execute("INSERT INTO personal_dictionary VALUES (?1)", [title])
                .map_err(|_| DISK)?;
            Book::Personal(Uuid::new_v4())
        } else {
            self.book
        };
        Ok(Staged { book, dir })
    }
    // Runs on a dedicated worker, never on the GPUI thread. A temporary
    // directory on the destination volume keeps publication atomic.
    pub async fn fetch(&self, root: &Path) -> Result<Staged> {
        if let Some(source) = self
            .personal
            .as_ref()
            .or_else(|| personal::builtin(self.book))
        {
            return source.stage(self, root).await;
        }
        self.fetch_with_package(root, self.book.package()).await
    }
    async fn fetch_with_package(&self, root: &Path, package: Option<&Package>) -> Result<Staged> {
        self.check()?;
        if self.book.assets().is_empty() {
            return Err(MISSING);
        }
        fs::create_dir_all(root).map_err(|_| DISK)?;
        let dir = tempfile::tempdir_in(root).map_err(|_| DISK)?;
        let client = reqwest::Client::builder()
            .https_only(true)
            .redirect(redirect_policy())
            .connect_timeout(Duration::from_secs(12))
            .read_timeout(Duration::from_secs(25))
            .timeout(Duration::from_secs(300))
            .user_agent("LightDict/0.1")
            .build()
            .map_err(|_| NET)?;
        if let Some(package) = package {
            match self.fetch_index(&client, package, dir.path()).await {
                Ok(()) => {
                    self.check()?;
                    return Ok(Staged {
                        book: self.book,
                        dir,
                    });
                }
                Err(NET | SOURCE | INVALID) => {
                    // Discard the entire attempt before rebuilding from the
                    // independently pinned sources. Never retry a user cancel.
                    self.check()?;
                    self.received.store(0, Ordering::Relaxed);
                    self.fallback.store(true, Ordering::Release);
                }
                Err(e) => return Err(e),
            }
        }
        for (i, Asset(path, len, digest)) in self.book.assets().iter().enumerate() {
            self.check()?;
            let url = if path.starts_with("https://") {
                path.to_string()
            } else {
                format!("https://raw.githubusercontent.com/{path}")
            };
            self.download(&client, &url, &dir.path().join(i.to_string()), *len, digest)
                .await?;
        }
        self.check()?;
        build(self.book, dir.path(), &self.cancelled)?;
        self.check()?;
        Ok(Staged {
            book: self.book,
            dir,
        })
    }
    async fn download(
        &self,
        client: &reqwest::Client,
        url: &str,
        path: &Path,
        len: u64,
        digest: &str,
    ) -> Result<()> {
        self.check()?;
        let mut res = client.get(url).send().await.map_err(|_| NET)?;
        if !res.status().is_success() {
            return Err(NET);
        }
        if res.content_length().is_some_and(|n| n != len) {
            return Err(SOURCE);
        }
        let mut file = BufWriter::new(File::create(path).map_err(|_| DISK)?);
        let mut sha = Sha256::new();
        let mut size = 0;
        while let Some(chunk) = res.chunk().await.map_err(|_| NET)? {
            self.check()?;
            size += chunk.len() as u64;
            if size > len {
                return Err(SOURCE);
            }
            file.write_all(&chunk).map_err(|_| DISK)?;
            sha.update(&chunk);
            self.received
                .fetch_add(chunk.len() as u64, Ordering::Relaxed);
        }
        file.flush().map_err(|_| DISK)?;
        verify(size, len, sha, digest)
    }
    async fn fetch_index(
        &self,
        client: &reqwest::Client,
        package: &Package,
        dir: &Path,
    ) -> Result<()> {
        let tmp = tempfile::tempdir_in(dir).map_err(|_| DISK)?;
        let archive = tmp.path().join("package.zip");
        self.download(
            client,
            &package.url,
            &archive,
            package.bytes,
            &package.sha256,
        )
        .await?;
        self.check()?;
        let db = tmp.path().join("verified.sqlite");
        self.unpack_index(package, &archive, &db)?;
        fs::rename(db, dir.join("index.sqlite")).map_err(|_| DISK)
    }
    fn unpack_index(&self, package: &Package, archive: &Path, db: &Path) -> Result<()> {
        let mut zip =
            zip::ZipArchive::new(File::open(archive).map_err(|_| DISK)?).map_err(|_| INVALID)?;
        let mut member = zip
            .by_name(&format!("{}.sqlite", self.book.id()))
            .map_err(|_| INVALID)?;
        if member.size() != package.database_bytes {
            return Err(SOURCE);
        }
        let mut file = BufWriter::new(File::create(db).map_err(|_| DISK)?);
        let mut buf = [0; 32 * 1024];
        let mut size = 0;
        let mut sha = Sha256::new();
        loop {
            self.check()?;
            let n = member.read(&mut buf).map_err(|_| INVALID)?;
            if n == 0 {
                break;
            }
            size += n as u64;
            if size > package.database_bytes {
                return Err(SOURCE);
            }
            sha.update(&buf[..n]);
            file.write_all(&buf[..n]).map_err(|_| DISK)?;
        }
        file.flush().map_err(|_| DISK)?;
        drop(file);
        verify(size, package.database_bytes, sha, &package.database_sha256)?;
        let count = Dictionary::open(db)
            .and_then(|db| db.count())
            .map_err(|_| INVALID)?;
        if count == 0 || count != package.entries {
            return Err(INVALID);
        }
        Ok(())
    }
}
fn redirect_policy() -> reqwest::redirect::Policy {
    reqwest::redirect::Policy::custom(|attempt| {
        if release_redirect(attempt.previous(), attempt.url()) {
            attempt.follow()
        } else {
            attempt.stop()
        }
    })
}
fn release_redirect(previous: &[reqwest::Url], next: &reqwest::Url) -> bool {
    github_asset_redirect(
        previous,
        next,
        "/yankoqiu/light-dict-data/releases/download/",
    )
}
pub(crate) fn github_asset_redirect(
    previous: &[reqwest::Url],
    next: &reqwest::Url,
    prefix: &str,
) -> bool {
    matches!(previous, [from] if from.scheme() == "https"
        && from.host_str() == Some("github.com")
        && from.path().starts_with(prefix))
        && next.scheme() == "https"
        && next.port().is_none()
        && next.username().is_empty()
        && next.password().is_none()
        && matches!(
            next.host_str(),
            Some("release-assets.githubusercontent.com" | "objects.githubusercontent.com")
        )
}
pub(crate) fn verify(size: u64, expected: u64, sha: Sha256, digest: &str) -> Result<()> {
    if size != expected
        || !sha.finalize().iter().enumerate().all(|(i, b)| {
            digest
                .get(2 * i..2 * i + 2)
                .and_then(|s| u8::from_str_radix(s, 16).ok())
                == Some(*b)
        })
        || digest.len() != 64
    {
        return Err(SOURCE);
    }
    Ok(())
}
struct SourceFile<'a>(File, &'a AtomicBool);
impl std::io::Read for SourceFile<'_> {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        if self.1.load(Ordering::Relaxed) {
            return Err(std::io::Error::other(CANCELED));
        }
        self.0.read(buf)
    }
}
// WordNet data.* stores one synset per line. The word count is hexadecimal
// and each lemma is followed by a lexical ID. Pointers precede the gloss.
fn wordnet(
    input: impl BufRead,
    entries: &mut std::collections::BTreeMap<String, String>,
) -> Result<()> {
    for line in input.lines() {
        let line = line.map_err(|_| INVALID)?;
        if line.is_empty() || line.starts_with(' ') {
            continue; // blank separator or license header
        }
        let (record, gloss) = line.split_once('|').ok_or(INVALID)?;
        let mut fields = record.split_ascii_whitespace();
        let pos = match fields.nth(2) {
            Some("n") => "n.",
            Some("v") => "v.",
            Some("a" | "s") => "adj.",
            Some("r") => "adv.",
            _ => return Err(INVALID),
        };
        let count = u8::from_str_radix(fields.next().ok_or(INVALID)?, 16).map_err(|_| INVALID)?;
        for _ in 0..count {
            let lemma = fields.next().ok_or(INVALID)?;
            fields.next().ok_or(INVALID)?;
            let word = ["(a)", "(p)", "(ip)"]
                .iter()
                .find_map(|suffix| lemma.strip_suffix(suffix))
                .unwrap_or(lemma)
                .replace('_', " ");
            let senses = entries.entry(word).or_default();
            if !senses.is_empty() {
                senses.push('\n');
            }
            senses.push_str(pos);
            senses.push(' ');
            senses.push_str(gloss.trim());
        }
    }
    Ok(())
}
// Only read the four expected data files from the verified release. Never
// use archive paths as output paths. Reuse the WNDB importer for both editions.
fn unpack_oewn(dir: &Path, stop: &AtomicBool) -> Result<()> {
    let file = File::open(dir.join("0")).map_err(|_| DISK)?;
    let mut archive = zip::ZipArchive::new(file).map_err(|_| INVALID)?;
    for part in ["noun", "verb", "adj", "adv"] {
        let name = format!("data.{part}");
        let mut member = archive
            .by_name(&format!("oewn2026/{name}"))
            .map_err(|_| INVALID)?;
        if member.size() > 32 * 1024 * 1024 {
            return Err(INVALID);
        }
        let mut dest = File::create(dir.join(name)).map_err(|_| DISK)?;
        if stop.load(Ordering::Relaxed) {
            return Err(CANCELED);
        }
        std::io::copy(&mut member, &mut dest).map_err(|_| INVALID)?;
    }
    Ok(())
}
fn build(book: Book, dir: &Path, stop: &AtomicBool) -> Result<()> {
    let path = dir.join("index.sqlite");
    let open = |name: &str| {
        File::open(dir.join(name))
            .map(|f| SourceFile(f, stop))
            .map_err(|_| DISK)
    };
    if book == Book::Ec {
        dictionary::import_with_ipa(open("0")?, &path, Some([open("1")?, open("2")?]))?;
    } else {
        let mut csv = csv::Writer::from_path(dir.join("import.csv")).map_err(|_| DISK)?;
        csv.write_record(["word", "translation"])
            .map_err(|_| DISK)?;
        let mut emit = |word: &str, sense: &str| {
            csv.write_record([word.trim(), sense.trim()])
                .map_err(|_| DISK)
        };
        let wn_files = match book {
            Book::OpenWordNet => {
                unpack_oewn(dir, stop)?;
                Some(["data.noun", "data.verb", "data.adj", "data.adv"])
            }
            Book::WordNet => Some(["0", "1", "2", "3"]),
            _ => None,
        };
        if let Some(files) = wn_files {
            let mut entries = std::collections::BTreeMap::new();
            for file in files {
                wordnet(BufReader::new(open(file)?), &mut entries)?;
            }
            for (word, senses) in entries {
                emit(&word, &senses)?;
            }
        } else if book == Book::Webster {
            let words: std::collections::BTreeMap<String, String> =
                serde_json::from_reader(BufReader::new(open("0")?)).map_err(|_| INVALID)?;
            for (word, sense) in words {
                emit(&word, &sense)?
            }
        } else {
            let words = fs::read_to_string(dir.join("0")).map_err(|_| INVALID)?;
            for line in words.lines().filter(|s| !s.trim().is_empty()) {
                let (word, sense) = line
                    .trim_start_matches('\u{feff}')
                    .split_once(" - ")
                    .ok_or(INVALID)?;
                emit(word, sense)?
            }
        }
        csv.flush().map_err(|_| DISK)?;
        drop(csv);
        dictionary::import(open("import.csv")?, &path)?;
        let notice = if let Some(files) = wn_files {
            // Keep the original copyright and license in the installed copy.
            let notice = BufReader::new(open(files[0])?)
                .lines()
                .map_while(|line| line.ok().filter(|s| s.starts_with(' ')))
                .collect::<Vec<_>>()
                .join("\n");
            if notice.is_empty() {
                return Err(INVALID);
            }
            Some(notice)
        } else if book == Book::Webster {
            Some(include_str!("../data/webster.txt").to_owned())
        } else {
            None
        };
        if let Some(notice) = notice {
            let db = rusqlite::Connection::open(&path).map_err(|_| DISK)?;
            db.execute("CREATE TABLE license(notice TEXT)", [])
                .map_err(|_| DISK)?;
            db.execute("INSERT INTO license VALUES(?1)", [notice])
                .map_err(|_| DISK)?;
        }
    }
    if Dictionary::open(&path)?.count()? == 0 {
        return Err(INVALID);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn manifest_pins_only_the_supported_indexes() {
        assert_eq!(RELEASE.books.len(), 3);
        for b in [Book::OpenWordNet, Book::WordNet, Book::Webster] {
            let p = b.package().unwrap();
            assert!(p.bytes > 0 && p.database_bytes > 0 && p.entries > 0);
            assert_eq!(b.bytes(), p.bytes);
            assert!(
                p.url
                    .starts_with("https://github.com/yankoqiu/light-dict-data/releases/download/")
            );
            assert!(p.url.ends_with(&format!("/{}.sqlite.zip", b.id())));
            for digest in [&p.sha256, &p.database_sha256] {
                assert_eq!(digest.len(), 64);
                assert!(digest.bytes().all(|b| b.is_ascii_hexdigit()));
            }
        }
    }

    #[test]
    fn only_release_downloads_can_redirect_to_the_asset_host_once() {
        let url = |s: &str| reqwest::Url::parse(s).unwrap();
        let from = url(&Book::OpenWordNet.package().unwrap().url);
        let to = url("https://release-assets.githubusercontent.com/download");
        let first = std::slice::from_ref(&from);
        assert!(release_redirect(first, &to));
        for destination in [
            "http://release-assets.githubusercontent.com/file",
            "https://objects.githubusercontent.com:8080/file",
            "https://release-assets.githubusercontent.com.example.org/file",
        ] {
            assert!(!release_redirect(first, &url(destination)));
        }
        assert!(!release_redirect(
            &[url("https://en-word.net/downloads/file")],
            &to
        ));
        assert!(!release_redirect(&[from, to.clone()], &to));
    }

    #[test]
    fn index_is_verified_before_sqlite_is_opened() {
        let root = tempfile::tempdir().unwrap();
        let task = Download::new(Book::WordNet);
        let mut manifest: Manifest =
            serde_json::from_str(include_str!("../data/releases.json")).unwrap();
        let p = manifest
            .books
            .iter_mut()
            .find(|p| p.id == task.book.id())
            .unwrap();
        let archive = root.path().join("book.zip");
        let db = root.path().join("index.sqlite");
        let mut writer = zip::ZipWriter::new(File::create(&archive).unwrap());
        writer
            .start_file("wordnet.sqlite", zip::write::SimpleFileOptions::default())
            .unwrap();
        writer.write_all(b"bad").unwrap();
        drop(writer.finish().unwrap());
        assert_eq!(task.unpack_index(p, &archive, &db), Err(SOURCE));
        assert!(!db.exists());
        p.database_bytes = 3;
        assert_eq!(task.unpack_index(p, &archive, &db), Err(SOURCE));
        task.cancel();
        assert_eq!(task.unpack_index(p, &archive, &db), Err(CANCELED));
    }

    #[tokio::test]
    #[ignore = "Downloads both WordNet packages and rebuilds them from pinned sources"]
    async fn live_release_fallback() {
        check_packages(&[Book::OpenWordNet, Book::WordNet]).await;
    }

    #[tokio::test]
    #[ignore = "Downloads the historical Webster index and its original JSON"]
    async fn live_webster_fallback() {
        check_packages(&[Book::Webster]).await;
    }

    async fn check_packages(books: &[Book]) {
        let mut manifest: Manifest =
            serde_json::from_str(include_str!("../data/releases.json")).unwrap();
        for &b in books {
            let root = tempfile::tempdir().unwrap();
            let task = Download::new(b);
            let original = task.fetch(root.path()).await.unwrap();
            assert!(!task.using_fallback(), "{b:?} release unavailable");
            let bad = manifest.books.iter_mut().find(|p| p.id == b.id()).unwrap();
            if b == Book::OpenWordNet {
                bad.database_sha256 = "0".repeat(64);
            } else {
                bad.url.push_str(".missing");
            }
            let retry = Download::new(b);
            let rebuilt = retry
                .fetch_with_package(root.path(), Some(bad))
                .await
                .unwrap();
            assert!(retry.using_fallback());
            assert_eq!(retry.fraction(), 1.);
            let db = rusqlite::Connection::open(original.dir.path().join("index.sqlite")).unwrap();
            db.execute(
                "ATTACH DATABASE ?1 AS rebuilt",
                [rebuilt.dir.path().join("index.sqlite").to_str().unwrap()],
            )
            .unwrap();
            for table in ["entry", "form", "accent", "zh_term"] {
                let sql = format!(
                    "SELECT NOT EXISTS(SELECT * FROM main.{table} EXCEPT SELECT * FROM rebuilt.{table}) AND NOT EXISTS(SELECT * FROM rebuilt.{table} EXCEPT SELECT * FROM main.{table})"
                );
                assert!(
                    db.query_row(&sql, [], |row| row.get::<_, bool>(0)).unwrap(),
                    "{b:?} {table} differs"
                );
            }
            let license: String = db
                .query_row("SELECT notice FROM main.license", [], |row| row.get(0))
                .unwrap();
            assert!(license.contains("Source: https://"));
            if b == Book::Webster {
                let rebuilt: String = db
                    .query_row("SELECT notice FROM rebuilt.license", [], |row| row.get(0))
                    .unwrap();
                assert!(license.contains("GNU GENERAL PUBLIC LICENSE"));
                assert_eq!(license.replace("\r\n", "\n"), rebuilt.replace("\r\n", "\n"));
                let dict = Dictionary::open(&original.dir.path().join("index.sqlite")).unwrap();
                assert_eq!(dict.count().unwrap(), 102_217);
                assert!(!dict.lookup("rain").unwrap().is_empty());
            } else {
                assert!(license.contains("Copyright 2011"));
            }
            eprintln!("{b:?} verified release and fallback match");
        }
    }

    #[test]
    fn wordnet_groups_senses_and_decodes_phrases() {
        let mut words = std::collections::BTreeMap::new();
        wordnet(b"  1 License\n000001 00 s 02 ready(p) 0 all_set(ip) 1 000 | prepared\n000002 00 v 01 ready 0 000 | prepare for use\n".as_slice(), &mut words).unwrap();
        assert_eq!(words["all set"], "adj. prepared");
        assert_eq!(words["ready"], "adj. prepared\nv. prepare for use");
        // Each data file in the 2026 WNDB archive ends with a blank line.
        wordnet(
            b"000003 00 n 01 test 0 000 | an example\n\n".as_slice(),
            &mut words,
        )
        .unwrap();
        assert_eq!(words["test"], "n. an example");
        assert!(wordnet(b"bad record".as_slice(), &mut words).is_err());
    }
    #[test]
    fn corrupt_or_truncated_downloads_are_rejected() {
        let digest = "BA7816BF8F01CFEA414140DE5DAE2223B00361A396177A9CB410FF61F20015AD";
        assert!(verify(3, 3, Sha256::new_with_prefix(b"abc"), digest).is_ok());
        assert!(verify(3, 3, Sha256::new_with_prefix(b"xyz"), digest).is_err());
        assert!(verify(2, 3, Sha256::new_with_prefix(b"abc"), digest).is_err());
    }
    #[test]
    fn indexed_browser_and_additive_lookup_survive_restart() {
        let root = tempfile::tempdir().unwrap();
        let base = root.path().join("base.sqlite");
        dictionary::import(
            "word,translation\nword,单词\nname,n. 名字；姓名\n".as_bytes(),
            &base,
        )
        .unwrap();
        let load = || Library::open(root.path().to_owned(), Some(&base)).unwrap();
        let mut lib = load();
        let b = Book::Phrases;
        let stage = || {
            let dir = tempfile::tempdir_in(root.path()).unwrap();
            fs::write(
                dir.path().join("0"),
                "work out - 锻炼\nwork on - 努力\nword - 文字\nfirst name - 名字\n",
            )
            .unwrap();
            build(b, dir.path(), &AtomicBool::new(false)).unwrap();
            Staged { dir, book: b }
        };
        lib.install(stage()).unwrap();
        assert!(lib.install(stage()).is_err());
        let db = lib.database(b).unwrap();
        assert_eq!(db.browse(" WORK ", 1, 1).unwrap()[0].0, "work out");
        assert_eq!(db.browse("%", 0, 10).unwrap().len(), 0);
        let query::Route::Found(hits) = lib.lookup("word", Source::Input).unwrap() else {
            panic!()
        };
        assert_eq!(hits.len(), 2);
        assert_eq!(hits[0].book, Book::Local.name());
        assert_eq!(hits[1].book, b.name());
        let query::Route::Found(hits) = lib.lookup("名字", Source::Input).unwrap() else {
            panic!()
        };
        assert_eq!(hits.len(), 2);
        assert_eq!(hits[0].word, "name");
        assert_eq!(hits[1].word, "first name");
        assert!(matches!(
            lib.lookup("work out", Source::Input),
            Ok(query::Route::Found(_))
        ));
        lib.toggle(b).unwrap();
        assert!(lib.toggle(Book::Local).is_err());
        drop(lib);
        let mut lib = load();
        assert!(matches!(
            lib.lookup("work out", Source::Input),
            Ok(query::Route::Translate(_))
        ));
        assert!(lib.remove(Book::Local).is_err());
        lib.remove(b).unwrap();
        assert_eq!(load().list().len(), 1);
    }
}
