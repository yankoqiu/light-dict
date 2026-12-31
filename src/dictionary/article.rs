//! Extract a reading view while the MDX tokenizer produces the complete plain text.
//! Only interpret known lexical elements. Styles, scripts and links remain inert.
use crate::query::is_han;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Sense {
    pub pos: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub phrase: String,
    pub en: String,
    pub zh: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub example: Option<(String, String)>,
}

#[derive(Default, Clone, Copy, PartialEq)]
enum Format {
    #[default]
    Plain,
    Oxford,
    Webster,
    Cambridge,
}

#[derive(Clone, Copy)]
enum Field {
    Pos,
    Uk,
    Us,
    Definition,
    Example,
    Phrase,
}

struct Capture {
    tag: String,
    depth: usize,
    field: Field,
    en: String,
    zh: String,
    translated: bool,
}

#[derive(Default)]
pub(super) struct Article {
    format: Format,
    capture: Option<Capture>,
    pos: String,
    phrase: String,
    british: bool,
    pub(super) ipa: [Option<String>; 2],
    pub(super) senses: Vec<Sense>,
}

fn normalize(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn label(text: &str) -> Option<&'static str> {
    Some(match text {
        "noun" | "plural noun" | "proper noun" | "noun plural" => "n.",
        "verb" | "modal verb" | "auxiliary verb" | "linking verb" => "v.",
        "adjective" => "adj.",
        "adverb" => "adv.",
        "preposition" => "prep.",
        "pronoun" => "pron.",
        "determiner" => "det.",
        "article" | "definite article" | "indefinite article" => "art.",
        "interjection" | "exclamation" => "interj.",
        "conjunction" | "conjunctive" => "conj.",
        "abbreviation" => "abbr.",
        "phrasal verb" | "phrase" | "idiom" => "phr.",
        "number" | "ordinal number" => "num.",
        "prefix" => "前缀",
        "suffix" => "后缀",
        _ => return None,
    })
}

impl Article {
    pub(super) fn new(raw: &str) -> Self {
        let format = if raw.contains("oalecd9.css")
            || (raw.contains("<sn-g") && raw.contains("<chn"))
        {
            Format::Oxford
        } else if raw.contains("mwalecd.css") || (raw.contains("mw_zh") && raw.contains("def_text"))
        {
            Format::Webster
        } else if raw.contains("<font color=gray>") && raw.contains("<br>") && raw.contains("* ") {
            Format::Cambridge
        } else {
            Format::Plain
        };
        Self {
            format,
            ..Self::default()
        }
    }

    pub(super) fn hide(&self, name: &str, class: &str) -> bool {
        match self.format {
            Format::Oxford => {
                name.starts_with("audio-")
                    || matches!(name, "hkey" | "symbol" | "xsymb")
                    || class == "cixing_tiaozhuan"
            }
            // The responsive wrapper can be unclosed and contain the whole entry.
            // Skip the navigation itself, never the surrounding ld_xs_hidden div.
            Format::Webster => {
                name == "h1"
                    || class.split_ascii_whitespace().any(|c| {
                        matches!(
                            c,
                            "jumpcontent"
                                | "hw_m"
                                | "hw_infs_m"
                                | "dline"
                                | "bc"
                                | "homograph"
                                | "sn_block_num"
                                | "sn_letter"
                                | "o_list"
                                | "o_count"
                        )
                    })
            }
            _ => false,
        }
    }

    pub(super) fn text(&mut self, s: &str) {
        if let Some(field) = &mut self.capture {
            if field.translated {
                field.zh.push_str(s)
            } else {
                field.en.push_str(s)
            }
        }
    }

    // Return whether this tag starts a new line in the complete transcript.
    pub(super) fn tag(&mut self, name: &str, class: &str, start: bool) -> bool {
        if matches!(self.format, Format::Plain | Format::Cambridge) {
            return false;
        }
        let is = |c: &str| class.split_ascii_whitespace().any(|v| v == c);
        let translation = name == "chn" || is("mw_zh");
        if let Some(active) = &mut self.capture {
            if start && translation {
                active.translated = true;
            }
            if name == active.tag {
                if start {
                    active.depth += 1;
                } else if active.depth > 0 {
                    active.depth -= 1;
                } else {
                    let done = self.capture.take().unwrap();
                    self.push(done.field, normalize(&done.en), normalize(&done.zh));
                    return name != "phon";
                }
            }
            return start && translation;
        }
        if !start {
            return false;
        }
        let field = match self.format {
            Format::Oxford => match name {
                "pos" => Field::Pos,
                "brelabel" | "namelabel" => {
                    self.british = name == "brelabel";
                    return true;
                }
                "phon" => {
                    if self.british {
                        Field::Uk
                    } else {
                        Field::Us
                    }
                }
                "def" => Field::Definition,
                "x" => Field::Example,
                "idm" | "pv" => Field::Phrase,
                _ => {
                    return matches!(
                        name,
                        "sn-g"
                            | "sn-blk"
                            | "x-g-blk"
                            | "top-g"
                            | "unbox"
                            | "xr-g"
                            | "cf-blk"
                            | "idm-g"
                            | "title"
                            | "chn"
                            | "vp"
                            | "shcut"
                    );
                }
            },
            Format::Webster => {
                if is("hw_d") {
                    self.british = false;
                }
                if is("hpron_label_b") {
                    self.british = true;
                }
                if is("fl") {
                    Field::Pos
                } else if is("hpron_word") {
                    if self.british { Field::Uk } else { Field::Us }
                } else if is("def_text") || is("un_text") {
                    Field::Definition
                } else if is("vi_content") {
                    Field::Example
                } else if is("dre") {
                    Field::Phrase
                } else {
                    return translation || is("hw_txt") || is("i_label");
                }
            }
            _ => return false,
        };
        self.capture = Some(Capture {
            tag: name.to_owned(),
            depth: 0,
            field,
            en: String::new(),
            zh: String::new(),
            translated: false,
        });
        // Let the surrounding pronunciation markup keep its own slashes.
        !matches!(field, Field::Us | Field::Uk)
    }

    fn push(&mut self, field: Field, en: String, zh: String) {
        if en.is_empty() && zh.is_empty() {
            return;
        }
        match field {
            Field::Us | Field::Uk => {
                let ipa = en.trim_matches('/').trim();
                if !ipa.is_empty() && !ipa.starts_with('-') && ipa.chars().count() <= 64 {
                    self.ipa[usize::from(matches!(field, Field::Us))]
                        .get_or_insert_with(|| ipa.to_owned());
                }
            }
            Field::Pos => {
                self.pos = label(&en)
                    .unwrap_or(if en.chars().count() <= 14 { &en } else { "" })
                    .to_owned();
                self.phrase.clear();
            }
            Field::Phrase => self.phrase = en,
            Field::Definition => {
                self.senses.push(Sense {
                    pos: self.pos.clone(),
                    phrase: self.phrase.clone(),
                    en,
                    zh,
                    example: None,
                });
            }
            Field::Example => {
                if let Some(last) = self.senses.last_mut()
                    && last.pos == self.pos
                    && last.phrase == self.phrase
                    && !en.is_empty()
                    && last
                        .example
                        .as_ref()
                        .is_none_or(|(_, z)| z.is_empty() && !zh.is_empty())
                {
                    last.example = Some((en, zh));
                }
            }
        }
    }

    pub(super) fn finish(&mut self, text: &str) {
        if self.format == Format::Cambridge {
            self.cambridge(text)
        }
        // Keep the original order within each section, but group the core meanings
        // before derived expressions so that a verb isn't buried under noun idioms.
        self.senses.sort_by_key(|s| !s.phrase.is_empty());
    }

    fn cambridge(&mut self, text: &str) {
        fn part(line: &str) -> &str {
            line.split(['[', '(', '/']).next().unwrap_or("").trim()
        }
        let lines: Vec<_> = text.lines().collect();
        for (i, line) in lines.iter().copied().enumerate() {
            let lead = part(line);
            if let Some(pos) = label(lead) {
                self.pos = pos.to_owned();
                self.phrase.clear();
            }
            if i <= 2 {
                for (accent, field) in [("[UK]/", Field::Uk), ("[US]/", Field::Us)] {
                    if let Some((_, s)) = line.split_once(accent)
                        && let Some((ipa, _)) = s.split_once('/')
                    {
                        self.push(field, ipa.into(), String::new());
                    }
                }
                let pronunciation = if label(lead).is_some() {
                    line.trim_start_matches(lead).trim_start()
                } else {
                    line
                };
                if let Some((ipa, _)) = pronunciation
                    .strip_prefix('/')
                    .and_then(|s| s.split_once('/'))
                    && !ipa.contains(' ')
                {
                    self.push(Field::Uk, ipa.into(), String::new());
                    self.push(Field::Us, ipa.into(), String::new());
                }
            }
            let zh = lines
                .get(i + 1)
                .copied()
                .filter(|s| s.contains(is_han))
                .unwrap_or("");
            if let Some(def) = line.strip_prefix("* ") {
                let prev = lines.get(i.wrapping_sub(1)).copied().unwrap_or("");
                self.phrase = if prev.len() > 2
                    && !prev.contains(is_han)
                    && !prev.starts_with(['[', '/', '*'])
                    && !matches!(prev.split_whitespace().next(), Some("E" | "I" | "A" | "U"))
                    && label(part(prev)).is_none()
                    && prev.contains(' ')
                    && !prev.ends_with(['.', '?', '!'])
                {
                    prev.to_owned()
                } else {
                    String::new()
                };
                self.push(Field::Definition, def.trim().into(), zh.into());
            } else if let Some((n, example)) = line.split_once(". ")
                && n.parse::<u16>().is_ok()
            {
                self.push(Field::Example, example.to_owned(), zh.to_owned());
            }
        }
    }
}
