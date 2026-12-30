//! Fixed, user-initiated downloads and a multi-dictionary read-only library.
use crate::{
    Result,
    dictionary::{self, Dictionary, Entry},
    query,
    translator::Source,
};
use sha2::{Digest, Sha256};
use std::{
    fs::{self, File},
    io::{BufReader, BufWriter, Write},
    path::{Path, PathBuf},
    sync::{
        Mutex,
        atomic::{AtomicBool, AtomicU64, Ordering},
    },
    time::Duration,
};
use tempfile::TempDir;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Book {
    Local,
    Sample,
    Ec,
    Phrases,
    Idioms,
    Vocabulary,
    Webster,
}
pub const CATALOG: [Book; 5] = [
    Book::Ec,
    Book::Phrases,
    Book::Idioms,
    Book::Vocabulary,
    Book::Webster,
];

const LEARNING: &str = "https://github.com/tema4p/english-vocabulary";
const DISK: &str = "无法写入词典，请检查存储空间和目录权限";
const INVALID: &str = "词典数据异常，请稍后重试";
const CANCELED: &str = "已取消下载";
const NET: &str = "无法下载，请检查网络是否能访问 GitHub，再重试";
const SOURCE: &str = "词典文件大小或校验值不符，已停止安装";
const MISSING: &str = "未找到这部词典";

struct Asset(&'static str, u64, &'static str);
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
    pub fn id(self) -> &'static str {
        match self {
            Self::Local => "local",
            Self::Sample => "sample",
            Self::Ec => "ecdict",
            Self::Phrases => "phrasal-verbs",
            Self::Idioms => "idioms",
            Self::Vocabulary => "vocabulary",
            Self::Webster => "webster",
        }
    }
    pub fn name(self) -> &'static str {
        match self {
            Self::Ec => "ECDICT 英汉词典",
            Self::Webster => "韦氏英英词典",
            Self::Phrases => "英语短语动词",
            Self::Idioms => "英语习语",
            Self::Vocabulary => "核心英语词汇",
            Self::Local => "本地词典",
            Self::Sample => "轻词示例词典",
        }
    }
    pub fn description(self) -> &'static str {
        match self {
            Self::Ec => "英汉释义、词形变化与英美音标",
            Self::Webster => "英文原文释义 · 经典历史版本",
            Self::Phrases => "常用动词搭配与中文释义",
            Self::Idioms => "日常惯用语与中文释义",
            Self::Vocabulary => "常用英文单词与简明中译",
            Self::Local => "从本机导入的词典",
            Self::Sample => "内置示例",
        }
    }
    pub fn source(self) -> Option<(&'static str, &'static str)> {
        match self {
            Self::Ec => Some(("ECDICT + ipa-dict", "https://github.com/skywind3000/ECDICT")),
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
    pub fn bytes(self) -> u64 {
        self.assets().iter().map(|a| a.1).sum()
    }
    fn path(self, dir: &Path) -> PathBuf {
        dir.join(format!("{}.sqlite", self.id()))
    }
}

#[derive(Clone, Copy)]
pub struct Info {
    pub book: Book,
    pub count: usize,
    pub enabled: bool,
    pub managed: bool,
}
struct Volume {
    info: Info,
    db: Dictionary,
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
        for book in CATALOG {
            let path = book.path(&lib.dir);
            if path.is_file() && !lib.installed(book) {
                lib.push(book, Dictionary::open(&path)?, true)?;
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
            count: db.count()?,
            enabled: !self.disabled(book).is_file(),
            managed,
        };
        self.volumes.push(Volume { info, db });
        self.volumes.sort_by_key(|v| match v.info.book {
            Book::Phrases | Book::Idioms => 0,
            Book::Local | Book::Ec => 1,
            Book::Vocabulary => 2,
            _ => 3,
        });
        Ok(())
    }
    pub fn installed(&self, b: Book) -> bool {
        self.volumes.iter().any(|v| v.info.book == b)
    }
    pub fn list(&self) -> Vec<Info> {
        self.volumes.iter().map(|v| v.info).collect()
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
            .ok_or("只能移除在线下载的词典")?;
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
                e.book = v.info.book.name();
                e.phrase = v.db.related_phrase(&e.word).unwrap_or_default();
                hits.push((rank, e));
            }
        }
        // A phrase book can precede the main dictionary. Preserve book
        // order for ties but compare reverse matches across enabled books.
        if self.volumes.len() > 1 && text.contains(query::is_han) {
            hits.sort_by_key(|(rank, _)| *rank);
        }
        Ok(query::route(dictionary::entries(hits), text, source))
    }
    pub fn install(&mut self, staged: Staged) -> Result<()> {
        let b = staged.book;
        let dest = b.path(&self.dir);
        if self.installed(b) || dest.exists() {
            return Err("这部词典已安装");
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
    received: AtomicU64,
    cancelled: AtomicBool,
    result: Mutex<Option<Result<()>>>,
}
impl Download {
    pub fn new(book: Book) -> Self {
        Self {
            book,
            received: AtomicU64::new(0),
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
            Err(CANCELED)
        } else {
            r
        });
    }
    pub fn fraction(&self) -> f32 {
        self.received.load(Ordering::Relaxed) as f32 / self.book.bytes().max(1) as f32
    }
    fn check(&self) -> Result<()> {
        if self.cancelled() {
            Err(CANCELED)
        } else {
            Ok(())
        }
    }
    // Runs on a dedicated worker, never on the GPUI thread. A temporary
    // directory on the destination volume keeps publication atomic.
    pub async fn fetch(&self, root: &Path) -> Result<Staged> {
        self.check()?;
        if self.book.assets().is_empty() {
            return Err(MISSING);
        }
        fs::create_dir_all(root).map_err(|_| DISK)?;
        let dir = tempfile::tempdir_in(root).map_err(|_| DISK)?;
        let client = reqwest::Client::builder()
            .https_only(true)
            .redirect(reqwest::redirect::Policy::none())
            .connect_timeout(Duration::from_secs(12))
            .read_timeout(Duration::from_secs(25))
            .timeout(Duration::from_secs(300))
            .user_agent("LightDict/0.1")
            .build()
            .map_err(|_| NET)?;
        for (i, Asset(path, len, digest)) in self.book.assets().iter().enumerate() {
            self.check()?;
            let mut res = client
                .get(format!("https://raw.githubusercontent.com/{path}"))
                .send()
                .await
                .map_err(|_| NET)?;
            if !res.status().is_success() {
                return Err(NET);
            }
            if res.content_length().is_some_and(|n| n != *len) {
                return Err(SOURCE);
            }
            let mut file =
                BufWriter::new(File::create(dir.path().join(i.to_string())).map_err(|_| DISK)?);
            let mut sha = Sha256::new();
            let mut size = 0;
            while let Some(chunk) = res.chunk().await.map_err(|_| NET)? {
                self.check()?;
                size += chunk.len() as u64;
                if size > *len {
                    return Err(SOURCE);
                }
                file.write_all(&chunk).map_err(|_| DISK)?;
                sha.update(&chunk);
                self.received
                    .fetch_add(chunk.len() as u64, Ordering::Relaxed);
            }
            file.flush().map_err(|_| DISK)?;
            verify(size, *len, sha, digest)?;
        }
        self.check()?;
        build(self.book, dir.path(), &self.cancelled)?;
        self.check()?;
        Ok(Staged {
            book: self.book,
            dir,
        })
    }
}
fn verify(size: u64, expected: u64, sha: Sha256, digest: &str) -> Result<()> {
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
        if book == Book::Webster {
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
        assert_eq!(hits[0].book, b.name());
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
