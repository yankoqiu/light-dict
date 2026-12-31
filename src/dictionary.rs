mod article;
pub use article::Sense;
pub(crate) mod mdict;
mod reverse;

use crate::Result;
use rusqlite::{Connection, OpenFlags, OptionalExtension, params};
use std::{
    io::{BufRead, BufReader, Read},
    path::{Path, PathBuf},
};

/// Prefer an explicit per-user install over data shipped beside the executable.
pub fn installed_path() -> Result<Option<PathBuf>> {
    let user = crate::data_dir()?.join("dict.sqlite");
    if user.is_file() {
        return Ok(Some(user));
    }
    let local = std::env::current_exe()
        .map_err(|_| BAD)?
        .with_file_name("dict.sqlite");
    Ok(local.is_file().then_some(local))
}

#[derive(Debug, Clone)]
pub struct Entry {
    pub original: String,
    pub book: String,
    pub word: String,
    pub relation: String,
    pub pos: String,
    pub senses: String,
    pub readings: Vec<Sense>,
    pub uk: Option<String>,
    pub us: Option<String>,
    pub variants: String,
    pub phrase: Option<Phrase>,
    pub illustration: Option<Vec<u8>>,
}

#[derive(Debug, Clone)]
pub struct Phrase {
    pub text: String,
    pub meaning: String,
}

pub struct Dictionary(Connection, bool, bool);

pub fn normalize(text: &str) -> String {
    text.split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .replace('’', "'")
        .to_lowercase()
}
// ECDICT puts part-of-speech and subject markers at the beginning of a line.
// Leave unrecognized abbreviations and the original copyable text intact.
pub fn split_label(line: &str) -> (&str, &str) {
    let line = line.trim();
    if line.starts_with('[')
        && let Some((domain, rest)) = line.split_once(']')
        && domain.chars().count() <= 5
        && !rest.trim().is_empty()
    {
        return (&line[1..domain.len()], rest.trim_start());
    }
    if let Some((tag, rest)) = line.split_once(char::is_whitespace)
        && matches!(
            tag,
            "n." | "v."
                | "vi."
                | "vt."
                | "a."
                | "adj."
                | "ad."
                | "adv."
                | "prep."
                | "pron."
                | "conj."
                | "art."
                | "interj."
                | "int."
                | "num."
                | "abbr."
                | "aux."
                | "pl."
                | "phr."
                | "det."
                | "pref."
                | "suf."
                | "web."
                | "modal."
                | "vbl."
        )
    {
        return (tag, rest.trim_start());
    }
    ("", line)
}

// Notes such as 安迪（名字） are a fallback when there is no direct hit.
pub(crate) fn entries(hits: Vec<(i64, Entry)>) -> Vec<Entry> {
    let has_meaning = hits.iter().any(|(rank, _)| *rank < reverse::NOTE);
    hits.into_iter()
        .filter(|(rank, _)| !has_meaning || *rank < reverse::NOTE)
        .map(|(_, entry)| entry)
        .collect()
}

const BAD: &str = "无法读取词库，请检查词库格式或重新导入";
const CSV: &str = "需要含 word、translation 列的 UTF-8 CSV";
impl Dictionary {
    pub fn open(path: &Path) -> Result<Self> {
        let db =
            Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY).map_err(|_| BAD)?;
        Self::configure(db)
    }
    pub fn sample() -> Result<Self> {
        let mut db = Connection::open_in_memory().map_err(|_| BAD)?;
        fill(
            &mut db,
            include_bytes!("../data/sample.csv").as_slice(),
            true,
        )?;
        Self::configure(db)
    }
    fn configure(db: Connection) -> Result<Self> {
        db.execute_batch("PRAGMA query_only=ON; PRAGMA cache_size=-512; PRAGMA trusted_schema=OFF")
            .map_err(|_| BAD)?;
        use rusqlite::functions::FunctionFlags;
        db.create_scalar_function(
            "reverse_rank",
            3,
            FunctionFlags::SQLITE_UTF8 | FunctionFlags::SQLITE_DETERMINISTIC,
            |ctx| {
                Ok(reverse::rank(
                    ctx.get_raw(0).as_str()?,
                    ctx.get_raw(1).as_str()?,
                    ctx.get_raw(2).as_str()?,
                ))
            },
        )
        .map_err(|_| BAD)?;
        let pictures = db.table_exists(None, "illustration").map_err(|_| BAD)?;
        let articles = db.table_exists(None, "mdx_article").map_err(|_| BAD)?;
        Ok(Self(db, pictures, articles))
    }
    pub(crate) fn personal_name(&self) -> Result<String> {
        self.0
            .query_row("SELECT name FROM personal_dictionary", [], |row| row.get(0))
            .map_err(|_| BAD)
    }
    pub fn count(&self) -> Result<usize> {
        // The importer assigns contiguous row IDs and dictionaries are immutable.
        self.0
            .query_row("SELECT coalesce(max(id),0) FROM entry", [], |r| r.get(0))
            .map_err(|_| BAD)
    }
    pub fn browse(
        &self,
        prefix: &str,
        offset: usize,
        size: usize,
    ) -> Result<Vec<(String, String)>> {
        let start = normalize(prefix);
        let end = format!("{start}{}", char::MAX);
        let mut stmt=self.0.prepare_cached("SELECT headword,substr(senses,1,140) FROM entry WHERE normalized >= ?1 AND normalized < ?2 ORDER BY normalized,id LIMIT ?3 OFFSET ?4").map_err(|_|BAD)?;
        stmt.query_map(params![start, end, size.min(100), offset], |r| {
            Ok((r.get(0)?, r.get(1)?))
        })
        .map_err(|_| BAD)?
        .collect::<rusqlite::Result<_>>()
        .map_err(|_| BAD)
    }
    /// Resolve a real collocation in this dictionary using the headword index.
    /// Keep these probes bounded even when a dictionary has millions of entries.
    pub fn related_phrase(&self, word: &str) -> Result<Option<Phrase>> {
        let key = normalize(word);
        if key.len() < 2 || key.len() > 48 || !key.bytes().all(|b| b.is_ascii_alphabetic()) {
            return Ok(None);
        }
        let mut stmt = self
            .0
            .prepare_cached(
                "
        WITH candidates(priority, phrase) AS (VALUES
            (1,'good '||?1),(2,?1||' up'),(3,?1||' out'),(4,?1||' off'),
            (5,?1||' on'),(6,?1||' in'),(7,?1||' down'),(8,?1||' over'),
            (9,?1||' away'),(10,?1||' back'),(11,?1||' into'),(12,?1||' for'),
            (13,'in the '||?1),(14,'take '||?1),(15,'make '||?1),(16,'have '||?1),
            (17,?1||' time'),(18,?1||' club'),(19,?1||' day'),(20,?1||' morning'),
            (21,?1||' night'),(22,?1||' world'),(23,?1||' language'),(24,?1||' of')
        )
        SELECT headword, senses FROM candidates CROSS JOIN entry
        WHERE normalized=phrase AND length(senses) BETWEEN 1 AND 160
        ORDER BY priority,entry.id LIMIT 1",
            )
            .map_err(|_| BAD)?;
        stmt.query_row([key], |r| {
            Ok(Phrase {
                text: r.get(0)?,
                meaning: r.get(1)?,
            })
        })
        .optional()
        .map_err(|_| BAD)
    }
    pub fn lookup(&self, text: &str) -> Result<Vec<Entry>> {
        self.ranked_lookup(text).map(entries)
    }
    pub(crate) fn ranked_lookup(&self, text: &str) -> Result<Vec<(i64, Entry)>> {
        let key = normalize(text);
        if key.is_empty() || key.len() > 256 {
            return Ok(Vec::new());
        }
        let mut stmt = self
            .0
            .prepare_cached(
                "
            WITH matches(id, relation, priority) AS (
                SELECT id, '', CASE WHEN senses LIKE '%的过去式' OR senses LIKE '%的复数'
                    THEN 2 ELSE 0 END FROM entry WHERE normalized = ?1
                UNION ALL SELECT entry_id, relation, 1 FROM form WHERE surface = ?1
                UNION ALL SELECT z.entry_id, '中文反查', reverse_rank(?1, e.headword, e.senses)
                    FROM zh_term z JOIN entry e ON e.id = z.entry_id WHERE z.term = ?1
            ), hits AS (
                SELECT id, relation, min(priority) AS rank FROM matches
                GROUP BY id HAVING rank IS NOT NULL ORDER BY rank, id LIMIT 12
            )
            SELECT headword, relation, pos, senses, rank,
                (SELECT ipa FROM accent WHERE entry_id = e.id AND locale = 'en-GB'),
                (SELECT ipa FROM accent WHERE entry_id = e.id AND locale = 'en-US'),
                COALESCE((SELECT group_concat(surface, ' / ') FROM form
                          WHERE entry_id = e.id AND relation = '拼写变体'), ''), e.id
            FROM hits JOIN entry e ON e.id = hits.id ORDER BY rank, e.id
        ",
            )
            .map_err(|_| BAD)?;
        stmt.query_map([key], |r| {
            Ok((
                r.get(4)?,
                Entry {
                    original: text.to_owned(),
                    book: String::new(),
                    phrase: None,
                    illustration: if self.1 {
                        self.0
                            .query_row(
                                "SELECT png FROM illustration WHERE entry_id=?1",
                                [r.get::<_, i64>(8)?],
                                |row| row.get(0),
                            )
                            .optional()?
                    } else {
                        None
                    },
                    word: r.get(0)?,
                    relation: r.get(1)?,
                    pos: r.get(2)?,
                    senses: r.get(3)?,
                    readings: if self.2 {
                        self.0
                            .query_row(
                                "SELECT data FROM mdx_article WHERE entry_id=?1",
                                [r.get::<_, i64>(8)?],
                                |row| row.get::<_, String>(0),
                            )
                            .optional()?
                            .and_then(|s| serde_json::from_str(&s).ok())
                            .unwrap_or_default()
                    } else {
                        Vec::new()
                    },
                    uk: r.get(5)?,
                    us: r.get(6)?,
                    variants: r.get(7)?,
                },
            ))
        })
        .map_err(|_| BAD)?
        .collect::<rusqlite::Result<_>>()
        .map_err(|_| BAD)
    }
}

// Build alongside the destination. A failed import never replaces an existing dictionary.
pub fn import(input: impl Read, path: &Path) -> Result<()> {
    import_with_ipa(input, path, None::<[&[u8]; 2]>)
}
pub fn import_with_ipa(input: impl Read, path: &Path, ipa: Option<[impl Read; 2]>) -> Result<()> {
    let tmp = tempfile::NamedTempFile::new_in(path.parent().unwrap_or(Path::new(".")))
        .map_err(|_| "无法创建临时词库")?;
    {
        let mut db = Connection::open(tmp.path()).map_err(|_| BAD)?;
        fill(&mut db, input, false)?;
        if let Some(sources) = ipa {
            let tx = db.transaction().map_err(|_| BAD)?;
            {
                let mut add=tx.prepare("INSERT OR REPLACE INTO accent SELECT id,?1,?2,'ipa-dict' FROM entry WHERE normalized=?3").map_err(|_|BAD)?;
                for (locale, reader) in ["en-GB", "en-US"].into_iter().zip(sources) {
                    let mut matched = 0;
                    for line in BufReader::new(reader).lines() {
                        let line = line.map_err(|_| "无法读取 IPA 文件")?;
                        let Some((word, ipa)) = line.split_once('\t') else {
                            continue;
                        };
                        let ipa = ipa.trim().trim_matches('/');
                        if !ipa.is_empty() {
                            matched += add
                                .execute(params![locale, ipa, normalize(word)])
                                .map_err(|_| BAD)?;
                        }
                    }
                    if matched == 0 {
                        return Err("IPA 文件中没有匹配词条");
                    }
                }
            }
            tx.commit().map_err(|_| BAD)?;
        }
    }
    tmp.persist(path)
        .map_err(|_| "无法安装词库，请先退出轻词")?;
    Ok(())
}

fn fill(db: &mut Connection, input: impl Read, sample: bool) -> Result<()> {
    let mut csv = csv::Reader::from_reader(input);
    let header = csv.headers().map_err(|_| CSV)?.clone();
    let column = |name| header.iter().position(|h| h == name);
    let word = column("word").ok_or(CSV)?;
    let translation = column("translation").ok_or(CSV)?;
    let ecdict = ["definition", "collins", "oxford", "bnc", "frq", "exchange"]
        .iter()
        .all(|name| column(name).is_some());
    let tx = db.transaction().map_err(|_| BAD)?;
    tx.execute_batch(include_str!("../data/schema.sql"))
        .map_err(|_| BAD)?;
    let mut count = 0;
    {
        let mut entry = tx
            .prepare("INSERT INTO entry VALUES(NULL,?1,?2,?3,?4)")
            .map_err(|_| BAD)?;
        let mut form = tx
            .prepare("INSERT INTO form VALUES(?1,?2,?3)")
            .map_err(|_| BAD)?;
        let mut zh = tx
            .prepare("INSERT INTO zh_term VALUES(?1,?2)")
            .map_err(|_| BAD)?;
        for row in csv.records() {
            let row = row.map_err(|_| CSV)?;
            let get = |name| column(name).and_then(|i| row.get(i)).unwrap_or("").trim();
            let head = row[word].trim();
            let key = normalize(head);
            // Match the old ECDICT gloss exactly. Preserve newer revisions and
            // build the reverse index from the same text shown in the card.
            let raw = &row[translation];
            let senses = match (ecdict, head, raw) {
                (true, "download", "[计] 卸载, 下栽") => "v. 下载".to_owned(),
                (true, "upload", "[计] 上装, 加载, 储入") => "v. 上传".to_owned(),
                (true, "laptop", "[计] 膝上型的") => "n. 笔记本电脑".to_owned(),
                _ => raw.replace("\\n", "\n"),
            };
            if key.is_empty() || senses.trim().is_empty() {
                continue;
            }
            entry
                .execute(params![head, key, get("pos"), senses])
                .map_err(|_| BAD)?;
            count += 1;
            let id = tx.last_insert_rowid();
            for pair in get("exchange").split('/') {
                let Some((code, surface)) = pair.split_once(':') else {
                    continue;
                };
                let relation = match code {
                    "p" => "过去式",
                    "d" => "过去分词",
                    "i" => "现在分词",
                    "3" => "第三人称单数",
                    "s" => "复数",
                    "r" => "比较级",
                    "t" => "最高级",
                    "b" if sample => "拼写变体",
                    _ => continue,
                };
                let surface = normalize(surface);
                if !surface.is_empty() && surface != key {
                    form.execute(params![surface, id, relation])
                        .map_err(|_| BAD)?;
                }
            }
            index_terms(&mut zh, &senses, id)?;
            if sample {
                for (locale, ipa) in [("en-GB", get("uk")), ("en-US", get("us"))] {
                    if !ipa.is_empty() {
                        tx.execute(
                            "INSERT INTO accent VALUES(?1,?2,?3,'LightDict sample')",
                            params![id, locale, ipa],
                        )
                        .map_err(|_| BAD)?;
                    }
                }
            }
        }
    }
    if count == 0 {
        return Err(CSV);
    }
    finish_index(&tx, sample)?;
    tx.commit().map_err(|_| BAD)
}

fn index_terms(zh: &mut rusqlite::Statement<'_>, senses: &str, id: i64) -> Result<()> {
    for term in senses
        .split(|c: char| !crate::query::is_han(c))
        .filter(|t| !t.is_empty() && t.chars().count() <= 12)
    {
        zh.execute(params![term, id]).map_err(|_| BAD)?;
    }
    Ok(())
}

fn finish_index(tx: &rusqlite::Transaction<'_>, sample: bool) -> Result<()> {
    tx.execute_batch(include_str!("../data/indexes.sql"))
        .map_err(|_| BAD)?;
    if !sample {
        for (a, b) in [
            ("color", "colour"),
            ("center", "centre"),
            ("favorite", "favourite"),
            ("organize", "organise"),
            ("theater", "theatre"),
            ("behavior", "behaviour"),
        ] {
            tx.execute("INSERT INTO form SELECT CASE normalized WHEN ?1 THEN ?2 ELSE ?1 END,id,'拼写变体' FROM entry WHERE normalized IN (?1,?2)",[a,b]).map_err(|_|BAD)?;
        }
    }
    Ok(())
}
