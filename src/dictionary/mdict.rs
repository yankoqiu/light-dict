//! Local MDict imports. Only plain text and re-encoded raster illustrations
//! enter the index. Never follow document URLs or write resource names to disk.
use super::article::Article;
use super::{BAD, finish_index, index_terms, normalize};
use crate::Result;
use html5ever::tokenizer::{
    BufferQueue, CharacterTokens, EndTag, StartTag, TagToken, Token, TokenSink, TokenSinkResult,
    Tokenizer,
};
use mdictlib::{ChecksumPolicy, Limits, MddFile, MdxFile, OpenOptions};
use rusqlite::{Connection, Transaction, params};
use std::{io::Cursor, path::Path};

const MDX: &str = "无法读取 MDX，请选择完整、无需解密的词典";
const MDD: &str = "无法读取配套 MDD，请检查文件或仅导入 MDX";
const MAX_IMAGE: u64 = 4 * 1024 * 1024;

fn resource_key(path: &str) -> Option<String> {
    let key = path.trim().replace('\\', "/");
    let key = key.trim_start_matches('/').trim_start_matches("./");
    if key.is_empty()
        || key.len() > 512
        || key.contains([':', '?', '#'])
        || key.split('/').any(|s| s == "..")
    {
        return None;
    }
    let lower = key.to_lowercase();
    matches!(lower.rsplit('.').next(), Some("png" | "jpg" | "jpeg")).then_some(lower)
}

#[derive(Default)]
struct Definition {
    text: String,
    image: Option<String>,
    skip: Option<(String, usize)>,
    article: Article,
}

impl TokenSink for Definition {
    type Handle = ();
    fn process_token(&mut self, token: Token, _: u64) -> TokenSinkResult<()> {
        match token {
            TagToken(tag) => {
                let name = tag.name.as_ref();
                let start = tag.kind == StartTag;
                let class = tag
                    .attrs
                    .iter()
                    .find(|a| a.name.local.as_ref() == "class")
                    .map_or("", |a| a.value.as_ref());
                if let Some((skip, depth)) = &mut self.skip {
                    if name == skip {
                        if start && !tag.self_closing {
                            *depth += 1;
                        } else if tag.kind == EndTag {
                            if *depth == 0 {
                                self.skip = None;
                            } else {
                                *depth -= 1;
                            }
                        }
                    }
                    return TokenSinkResult::Continue;
                }
                if start
                    && (self.article.hide(name, class)
                        || matches!(
                            name,
                            "script" | "style" | "head" | "iframe" | "template" | "svg"
                        ))
                {
                    if !tag.self_closing
                        && !matches!(name, "img" | "br" | "hr" | "input" | "link" | "meta")
                    {
                        self.skip = Some((name.to_owned(), 0));
                    }
                    return TokenSinkResult::Continue;
                }
                if self.article.tag(name, class, start) {
                    self.text.push('\n');
                }
                if name == "img" && self.image.is_none() {
                    self.image = tag
                        .attrs
                        .iter()
                        .find(|a| a.name.local.as_ref() == "src")
                        .and_then(|a| resource_key(&a.value));
                } else if matches!(
                    name,
                    "br" | "xhtml:br"
                        | "xhtml:li"
                        | "li"
                        | "p"
                        | "div"
                        | "tr"
                        | "h1"
                        | "h2"
                        | "h3"
                        | "hr"
                        | "dt"
                        | "dd"
                        | "section"
                ) {
                    self.text.push('\n');
                } else if name == "td" {
                    self.text.push(' ');
                }
            }
            CharacterTokens(chunk) if self.skip.is_none() => {
                self.article.text(&chunk);
                self.text.push_str(&chunk)
            }
            _ => {}
        }
        TokenSinkResult::Continue
    }
}

fn definition(raw: &str) -> Definition {
    let mut input = BufferQueue::default();
    input.push_back(raw.trim_matches(['\u{feff}', '\0']).into());
    let mut tokenizer = Tokenizer::new(
        Definition {
            article: Article::new(raw),
            ..Default::default()
        },
        Default::default(),
    );
    let _ = tokenizer.feed(&mut input);
    tokenizer.end();
    let mut body = tokenizer.sink;
    body.text = body
        .text
        .lines()
        .map(|s| s.split_whitespace().collect::<Vec<_>>().join(" "))
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join("\n");
    body.article.finish(&body.text);
    body
}

fn thumbnail(data: &[u8]) -> Option<Vec<u8>> {
    use image::{ImageFormat, ImageReader};
    let format = image::guess_format(data).ok()?;
    if !matches!(format, ImageFormat::Png | ImageFormat::Jpeg) {
        return None;
    }
    let mut reader = ImageReader::with_format(Cursor::new(data), format);
    let mut limits = image::Limits::default();
    limits.max_alloc = Some(32 * 1024 * 1024);
    limits.max_image_width = Some(4096);
    limits.max_image_height = Some(4096);
    reader.limits(limits);
    let picture = reader.decode().ok()?;
    let mut png = Cursor::new(Vec::new());
    picture
        .thumbnail(360, 200)
        .write_to(&mut png, ImageFormat::Png)
        .ok()?;
    Some(png.into_inner())
}

fn options() -> OpenOptions {
    OpenOptions::new()
        .with_checksum_policy(ChecksumPolicy::Verify)
        .with_limits(Limits::new().with_materialized_record_bytes(MAX_IMAGE as usize))
}

fn illustrations(tx: &Transaction<'_>, path: &Path, check: &impl Fn() -> Result<()>) -> Result<()> {
    let mdd = MddFile::open_with_options(path, &options()).map_err(|_| MDD)?;
    tx.execute_batch(
        "CREATE TABLE illustration(entry_id INTEGER PRIMARY KEY, png BLOB NOT NULL);
        CREATE INDEX picture_name ON picture(name)",
    )
    .map_err(|_| BAD)?;
    let mut wanted = tx
        .prepare("SELECT EXISTS(SELECT 1 FROM picture WHERE name=?1)")
        .map_err(|_| BAD)?;
    let mut save = tx
        .prepare("INSERT OR IGNORE INTO illustration SELECT id,?2 FROM picture WHERE name=?1")
        .map_err(|_| BAD)?;
    for key in mdd.keys() {
        check()?;
        let key = key.map_err(|_| MDD)?;
        let Some(name) = resource_key(key.key()) else {
            continue;
        };
        if !wanted
            .query_row([&name], |r| r.get::<_, bool>(0))
            .map_err(|_| BAD)?
        {
            continue;
        }
        let span = mdd.span_at(key.ordinal()).map_err(|_| MDD)?.ok_or(MDD)?;
        if span.len() > MAX_IMAGE {
            continue;
        }
        if let Some(png) = thumbnail(span.read().map_err(|_| MDD)?.bytes()) {
            save.execute(params![name, png]).map_err(|_| BAD)?;
        }
    }
    Ok(())
}

pub(crate) fn import(
    path: &Path,
    mdd: Option<&Path>,
    dest: &Path,
    check: impl Fn() -> Result<()>,
) -> Result<()> {
    let source = MdxFile::open_with_options(path, &options()).map_err(|_| MDX)?;
    let mut db = Connection::open(dest).map_err(|_| BAD)?;
    let tx = db.transaction().map_err(|_| BAD)?;
    tx.execute_batch(include_str!("../../data/schema.sql"))
        .map_err(|_| BAD)?;
    tx.execute_batch(
        "CREATE TABLE mdx_article(entry_id INTEGER PRIMARY KEY, data TEXT NOT NULL);
        CREATE TEMP TABLE alias(surface TEXT, target TEXT);
        CREATE TEMP TABLE picture(name TEXT, id INTEGER);
        CREATE TABLE license(notice TEXT)",
    )
    .map_err(|_| BAD)?;
    for (key, value) in source.header().attributes() {
        if matches!(key, "Title" | "Description" | "Copyright" | "License") {
            tx.execute("INSERT INTO license VALUES(?1)", [value])
                .map_err(|_| BAD)?;
        }
    }
    {
        let mut entry = tx
            .prepare("INSERT INTO entry VALUES(NULL,?1,?2,'',?3)")
            .map_err(|_| BAD)?;
        let mut zh = tx
            .prepare("INSERT INTO zh_term VALUES(?1,?2)")
            .map_err(|_| BAD)?;
        let mut layout = tx
            .prepare("INSERT INTO mdx_article VALUES(?1,?2)")
            .map_err(|_| BAD)?;
        let mut accent = tx
            .prepare("INSERT INTO accent VALUES(?1,?2,?3,'MDX')")
            .map_err(|_| BAD)?;
        let mut alias = tx
            .prepare("INSERT INTO alias VALUES (?1,?2)")
            .map_err(|_| BAD)?;
        let mut picture = tx
            .prepare("INSERT INTO picture VALUES (?1,?2)")
            .map_err(|_| BAD)?;
        for item in source.entries() {
            check()?;
            let item = item.map_err(|_| MDX)?;
            let word = item.key().trim();
            let key = normalize(word);
            if key.is_empty() || key.len() > 256 {
                continue;
            }
            let raw = item.text().trim_matches(['\0', '\u{feff}']).trim();
            if let Some(target) = raw.strip_prefix("@@@LINK=") {
                let target = normalize(target);
                if !target.is_empty() && key != target && target.len() <= 256 {
                    alias.execute(params![key, target]).map_err(|_| BAD)?;
                }
                continue;
            }
            let body = definition(raw);
            if body.text.is_empty() {
                continue;
            }
            entry
                .execute(params![word, key, body.text])
                .map_err(|_| BAD)?;
            let id = tx.last_insert_rowid();
            if !body.article.senses.is_empty() {
                layout
                    .execute(params![
                        id,
                        serde_json::to_string(&body.article.senses).map_err(|_| BAD)?
                    ])
                    .map_err(|_| BAD)?;
            }
            for (locale, ipa) in ["en-GB", "en-US"].into_iter().zip(body.article.ipa) {
                if let Some(ipa) = ipa {
                    accent.execute(params![id, locale, ipa]).map_err(|_| BAD)?;
                }
            }
            index_terms(&mut zh, &body.text, id)?;
            if mdd.is_some()
                && let Some(name) = body.image
            {
                picture.execute(params![name, id]).map_err(|_| BAD)?;
            }
        }
    }
    if !tx
        .query_row("SELECT EXISTS(SELECT 1 FROM entry)", [], |r| {
            r.get::<_, bool>(0)
        })
        .map_err(|_| BAD)?
    {
        return Err("MDX 中没有可用的文字释义");
    }
    check()?;
    finish_index(&tx, false)?;
    // Resolve alias chains by walking backwards from real entries. UNION
    // deduplicates visited pairs, so broken and cyclic links cannot loop.
    tx.execute_batch(
        "CREATE INDEX alias_target ON alias(target);
        WITH RECURSIVE resolved(surface,id) AS (
            SELECT a.surface,e.id FROM alias a JOIN entry e ON a.target=e.normalized
            UNION SELECT a.surface,r.id FROM alias a JOIN resolved r ON a.target=r.surface
        ) INSERT INTO form SELECT surface,id,'参见' FROM resolved",
    )
    .map_err(|_| BAD)?;
    if let Some(path) = mdd {
        illustrations(&tx, path, &check)?;
    }
    check()?;
    tx.commit().map_err(|_| BAD)
}
