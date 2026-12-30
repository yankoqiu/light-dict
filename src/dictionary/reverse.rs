use super::split_label;

// Older installed databases contain just the word, not the source CSV's
// frequency columns. Share the same small, offline list across dictionaries.
fn frequency(word: &str) -> Option<u16> {
    use std::{collections::HashMap, sync::LazyLock};
    static WORDS: LazyLock<HashMap<&str, u16>> = LazyLock::new(|| {
        include_str!("../../data/frequency.txt")
            .lines()
            .filter(|line| !line.starts_with('#'))
            .flat_map(str::split_ascii_whitespace)
            .enumerate()
            .map(|(i, word)| (word, i as u16))
            .collect()
    });
    if word.bytes().any(|c| c.is_ascii_uppercase()) {
        WORDS.get(word.to_ascii_lowercase().as_str()).copied()
    } else {
        WORDS.get(word).copied()
    }
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Meaning {
    Primary,
    Secondary,
    Qualified,
    Domain,
    Inflection,
    Note,
}

// A reverse index hit can be anything from a direct translation to a tag
// like [医]. Check all lines, keeping the strongest independent meaning.
fn meaning(term: &str, line: &str) -> Option<Meaning> {
    let (label, text) = split_label(line);
    if !text.contains(term) {
        return None;
    }
    let domain = line.starts_with('[') || text.starts_with('[') || label == "abbr.";
    for (i, part) in text.split([',', '，', ';', '；', '、']).enumerate() {
        let part = part.trim().trim_end_matches(['。', '.']);
        let Some(rest) = part.strip_prefix(term) else {
            continue;
        };
        if !rest.is_empty() && !rest.starts_with(['(', '（']) {
            continue;
        }
        return Some(
            if [
                "的复数",
                "的名词复数",
                "的过去式",
                "的过去分词",
                "的现在分词",
                "的最高级",
                "的比较级",
            ]
            .iter()
            .any(|suffix| text.contains(suffix))
            {
                Meaning::Inflection
            } else if domain {
                Meaning::Domain
            } else if !rest.is_empty() {
                Meaning::Qualified
            } else if i == 0 {
                Meaning::Primary
            } else {
                Meaning::Secondary
            },
        );
    }
    Some(Meaning::Note)
}

// Leave 0..=2 for exact headword and inflection lookups. The low 16 bits
// break ties by frequency; unknown words retain dictionary order.
const GROUP: i64 = 1 << 16;
pub(super) const NOTE: i64 = 10 * GROUP;

pub(super) fn rank(term: &str, word: &str, senses: &str) -> Option<i64> {
    let best = senses
        .lines()
        .filter(|line| line.contains(term))
        .filter_map(|line| meaning(term, line.trim()))
        .min()?;
    let freq = frequency(word);
    let single = word.bytes().all(|c| c.is_ascii_alphabetic());
    let tier = match best {
        Meaning::Primary if freq.is_some() => 1,
        Meaning::Secondary if freq.is_some() => 2,
        Meaning::Domain if freq.is_some() && word.len() > 2 => 3,
        Meaning::Primary if single => 4,
        Meaning::Secondary if single => 5,
        Meaning::Primary | Meaning::Secondary => 6,
        Meaning::Qualified => 7,
        Meaning::Domain => 8,
        Meaning::Inflection => 9,
        Meaning::Note => return Some(NOTE),
    };
    Some(tier * GROUP + i64::from(freq.unwrap_or(u16::MAX)))
}
