use super::*;
use gpui_component::Sizable as _;
use light_dict::dictionary::normalize;
use std::ops::Range;

pub(super) struct Composer {
    pub(super) word: String,
    original: Option<String>,
    examples: Vec<(String, String)>,
    draft: String,
    error: Option<&'static str>,
    pub(super) word_only: bool,
    result: Option<Analysis>,
}

fn valid_line(text: &str) -> bool {
    !text.trim().is_empty() && !text.contains(['\r', '\n']) && text.chars().count() <= 400
}

// Match a whole word or phrase, not e.g. "name" in "surname".
fn mentions(text: &str, word: &str) -> bool {
    let text = normalize(text);
    let word = normalize(word);
    let letter = |c: char| c.is_alphanumeric() && !query::is_han(c);
    !word.is_empty()
        && text.match_indices(&word).any(|(i, _)| {
            !text[..i].ends_with(letter) && !text[i + word.len()..].starts_with(letter)
        })
}

// Keep the occurrence the user actually clicked, even when a word repeats.
pub(super) fn sentence_at(text: &str, mark: Range<usize>) -> Option<&str> {
    let word = text.get(mark.clone())?;
    let boundary = |i: usize, c: char| match c {
        '.' => text[i + 1..].starts_with(char::is_whitespace) || i + 1 == text.len(),
        '!' | '?' | '。' | '！' | '？' | '\r' | '\n' => true,
        _ => false,
    };
    let start = text[..mark.start]
        .char_indices()
        .rev()
        .find(|&(i, c)| boundary(i, c))
        .map_or(0, |(i, c)| i + c.len_utf8());
    let end = text[mark.end..]
        .char_indices()
        .find(|&(i, c)| boundary(mark.end + i, c))
        .map_or(text.len(), |(i, c)| mark.end + i + c.len_utf8());
    let sentence = text[start..end].trim();
    (valid_line(sentence) && sentence != word).then_some(sentence)
}

impl Composer {
    pub(super) fn new(word: &str, original: Option<&str>, entry: Option<&Entry>) -> Self {
        let mut examples = Vec::new();
        if let Some(entry) = entry {
            // Prefer the same example the reader can already see in the brief definition.
            for sense in card::brief_example(entry)
                .into_iter()
                .chain(&entry.readings)
            {
                let Some((en, zh)) = &sense.example else {
                    continue;
                };
                let en = en.trim();
                if valid_line(en)
                    && mentions(en, word)
                    && en != word
                    && Some(en) != original
                    && !examples.iter().any(|(s, _)| s == en)
                {
                    examples.push((en.to_owned(), zh.trim().to_owned()));
                    if examples.len() == 12 {
                        break;
                    }
                }
            }
        }
        Self {
            word: word.to_owned(),
            original: original.map(str::to_owned),
            examples,
            draft: String::new(),
            error: None,
            word_only: false,
            result: None,
        }
    }

    pub(super) fn editing(&self) -> bool {
        self.result.is_none()
    }

    fn is_preset(&self, text: &str) -> bool {
        self.original.as_deref() == Some(text) || self.examples.iter().any(|(s, _)| s == text)
    }

    fn request(&self, text: &str, only_word: bool) -> Result<Request> {
        let text = text.trim();
        let bare = only_word || text.is_empty() || text.eq_ignore_ascii_case(&self.word);
        let mut request = Request::translation(
            if bare { self.word.clone() } else { text.into() },
            Direction::EnZh,
        );
        request.action = Action::WordSense;
        request.focus_word = Some(self.word.clone());
        // Run the same checks as the provider before incurring any network or budget cost.
        light_dict::prompts::messages(&request)?;
        Ok(request)
    }
}

impl Panel {
    pub(super) fn discard_sense(&mut self) {
        if self.sense.take().is_some() {
            self.reader.reveal_end.set(false);
            self.stop_request();
        }
    }

    pub(super) fn close_sense(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        self.discard_sense();
        self.input.update(cx, |s, cx| s.focus(w, cx));
    }

    pub(super) fn context_for_word(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let Some(entry) = self.current_entry() else {
            return;
        };
        let composer = Composer::new(&entry.word, None, Some(entry));
        self.toggle_sense(composer, w, cx);
    }

    pub(super) fn toggle_sense(
        &mut self,
        composer: Composer,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.sense.is_some() {
            self.close_sense(w, cx);
            return;
        }
        if self.busy {
            return;
        }
        self.notice.clear();
        let first = composer
            .original
            .clone()
            .or_else(|| composer.examples.first().map(|(en, _)| en.clone()))
            .unwrap_or_default();
        self.sense = Some(composer);
        self.set_sentence(first, w, cx);
    }

    fn set_sentence(&mut self, value: String, w: &mut Window, cx: &mut Context<Self>) {
        let preset = self.sense.as_ref().is_some_and(|s| s.is_preset(&value));
        self.context.update(cx, |input, cx| {
            input.set_value(value, w, cx);
            input.focus(w, cx);
            if preset {
                input.select_all(w, cx);
            }
        });
        self.reader.reveal_end.set(true);
    }

    pub(super) fn context_changed(&mut self, cx: &App) {
        if let Some(sense) = self.sense.as_mut() {
            sense.error = None;
            let text = self.context.read(cx).value();
            if !sense.is_preset(&text) {
                sense.draft = text.to_string();
            }
        }
    }

    pub(super) fn send_sense(&mut self, only_word: bool, w: &mut Window, cx: &mut Context<Self>) {
        let Some(sense) = &mut self.sense else { return };
        if self.busy
            || self.editor.is_some()
            || sense.result.is_some()
            || self.context.read(cx).is_composing()
        {
            return;
        }
        let request = match sense.request(&self.context.read(cx).value(), only_word) {
            Ok(request) => request,
            Err(e) => {
                sense.error = Some(e);
                return;
            }
        };
        let Ok(profile) = self.config.selected(Action::WordSense) else {
            sense.error = Some("请先启用 AI 讲解");
            return;
        };
        if self.services.preview {
            return;
        }
        sense.word_only = request.text == sense.word;
        sense.error = None;
        self.input.update(cx, |s, cx| s.focus(w, cx));
        self.start(profile.clone(), request);
        self.reader.reveal_end.set(true);
    }

    pub(super) fn finish_sense(&mut self, result: Result<Reply>) {
        let Some(sense) = &mut self.sense else { return };
        match result {
            Ok(Reply::Analysis(value)) => sense.result = Some(value),
            Err(error) => sense.error = Some(error),
            _ => sense.error = Some("解析失败，请重试"),
        }
        self.reader.reveal_end.set(true);
    }

    pub(super) fn edit_sense(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if let Some(sense) = &mut self.sense {
            sense.result = None;
            self.context.update(cx, |s, cx| s.focus(w, cx));
            self.reader.reveal_end.set(true);
        }
    }

    pub(super) fn sense_card(&self, sense: &Composer, cx: &Context<Self>) -> Div {
        if let Some(result) = &sense.result {
            return self.analysis_card(result, cx);
        }
        let c = palette(cx);
        let text = self.context.read(cx).value();
        let card = column().w_full().rounded_lg().gap_2().p_3().bg(rgb(c.wash));
        let mut header = row()
            .gap_1p5()
            .child(icon(Glyph::Spark, 15., c.accent))
            .child(heading("AI 解析").flex_shrink_0())
            .child(
                small(cx, sense.word.clone())
                    .min_w_0()
                    .flex_1()
                    .truncate()
                    .text_color(rgb(c.accent)),
            );
        let example = sense.examples.iter().position(|(s, _)| s == text.as_ref());
        let original = sense.original.as_deref() == Some(text.as_ref());
        let choice = if let Some(i) = example
            && let Some((next, _)) = sense.examples.get(i + 1)
        {
            Some(("换一句", next))
        } else if !original && let Some(raw) = &sense.original {
            Some(("用原句", raw))
        } else if example.is_some() {
            (sense.examples.len() > 1).then(|| ("换一句", &sense.examples[0].0))
        } else {
            sense.examples.first().map(|(s, _)| ("用词典例句", s))
        };
        if !self.busy
            && let Some((label, next)) = choice
        {
            let next = next.clone();
            header = header.child(
                small(cx, label)
                    .id("next-example")
                    .cursor_pointer()
                    .text_color(rgb(c.accent))
                    .hover(|s| s.underline())
                    .on_click(cx.listener(move |p, _, w, cx| {
                        p.set_sentence(next.clone(), w, cx);
                        cx.notify();
                    })),
            );
        }
        if !self.busy && (original || example.is_some()) {
            let draft = sense.draft.clone();
            header = header.child(
                small(
                    cx,
                    if draft.is_empty() {
                        "自己输入"
                    } else {
                        "我的句子"
                    },
                )
                .id("own-example")
                .ml_1()
                .cursor_pointer()
                .text_color(rgb(c.accent))
                .hover(|s| s.underline())
                .on_click(cx.listener(move |p, _, w, cx| {
                    p.set_sentence(draft.clone(), w, cx);
                    cx.notify();
                })),
            );
        }

        let field = div()
            .w_full()
            .rounded(px(8.))
            .border_1()
            .border_color(rgb(c.border))
            .bg(rgb(c.paper))
            .px_1()
            .py_1()
            .on_action(|_: &gpui_component::input::Enter, w, cx| {
                w.prevent_default();
                cx.stop_propagation();
            })
            .child(
                Textarea::new(&self.context)
                    .readonly(self.busy)
                    .with_size(gpui_component::Size::Small)
                    .appearance(false)
                    .bordered(false)
                    .text_size(px(14.))
                    .line_height(px(21.))
                    .text_color(rgb(c.ink)),
            );
        let bare = text.trim().is_empty() || text.trim().eq_ignore_ascii_case(&sense.word);
        let hint = if bare {
            "仅发送单词"
        } else if original {
            "仅发送单词和这句原文"
        } else if example.is_some() {
            "仅发送单词和英文例句"
        } else {
            "仅发送单词和上方句子"
        };
        let mut footer = row()
            .flex_wrap()
            .child(small(cx, hint).flex_1().min_w(px(80.)));
        if self.busy {
            // Preserve the editor height and the sentence while the reply is pending.
            footer = row()
                .child(
                    small(
                        cx,
                        if sense.word_only {
                            "正在讲解单词…"
                        } else {
                            "正在解析这句…"
                        },
                    )
                    .flex_1()
                    .text_color(rgb(c.accent)),
                )
                .child(button("sense-stop", "停止", false, cx, |p, w, cx| {
                    p.stop_request();
                    p.edit_sense(w, cx);
                }));
        } else if self.config.selected(Action::WordSense).is_err() && !self.services.preview {
            footer = footer.child(button(
                "setup-sense",
                "设置 AI 讲解",
                true,
                cx,
                |p, w, cx| {
                    p.show_settings(w, cx);
                    p.navigate(Page::Services, w, cx);
                },
            ));
        } else {
            if !bare {
                footer = footer.child(
                    button("word-only", "只讲单词", false, cx, |p, w, cx| {
                        p.send_sense(true, w, cx)
                    })
                    .bg(rgb(c.wash))
                    .text_color(rgb(c.accent))
                    .px_2(),
                );
            }
            footer = footer.child(button(
                "confirm-sense",
                if bare {
                    "讲解单词  ↵"
                } else {
                    "解析这句  ↵"
                },
                true,
                cx,
                |p, w, cx| p.send_sense(false, w, cx),
            ));
        }
        let translation = example
            .map(|i| &sense.examples[i].1)
            .filter(|zh| !zh.is_empty());
        card.child(header)
            .child(field)
            .when_some(translation, |s, zh| s.child(small(cx, zh.clone()).px_1()))
            .when_some(sense.error, |s, msg| {
                s.child(small(cx, msg).text_color(rgb(c.danger)))
            })
            .child(footer)
    }
}

#[cfg(any(test, feature = "visual-tests"))]
fn sample() -> Entry {
    use light_dict::dictionary::Sense;
    let example = |pos: &str, zh: &str, line: &str, translation: &str| Sense {
        pos: pos.into(),
        zh: zh.into(),
        example: Some((line.into(), translation.into())),
        ..Default::default()
    };
    Entry {
        original: "name".into(),
        word: "name".into(),
        book: "示例词典".into(),
        uk: Some("neɪm".into()),
        us: Some("neɪm".into()),
        relation: String::new(),
        pos: String::new(),
        variants: String::new(),
        illustration: None,
        phrase: None,
        senses: "名字".into(),
        readings: vec![
            example("n.", "名字；名称", "What's your name?", "你叫什么名字？"),
            example(
                "v.",
                "给…取名",
                "What should we name our cat?",
                "我们该给猫取什么名字？",
            ),
        ],
    }
}

#[cfg(feature = "visual-tests")]
impl Panel {
    pub(crate) fn preview_sense(&mut self, page: i32, w: &mut Window, cx: &mut Context<Self>) {
        assert!(self.services.preview);
        if page == 66 {
            self.preview_inline_sense(sample(), w, cx);
            return;
        }
        self.original = "name".into();
        self.input.update(cx, |s, cx| s.set_value("name", w, cx));
        self.entries = vec![sample()];
        self.context_for_word(w, cx);
        if page == 64 {
            self.set_sentence(String::new(), w, cx);
        }
        if page == 65 {
            self.input.update(cx, |s, cx| s.focus(w, cx));
            self.finish_sense(Ok(Reply::Analysis(Analysis::Sense {
                meaning: "名字，姓名".into(),
                part_of_speech: "n.".into(),
                reason: "your 表示所属关系。问 What's your name? 就是在问对方叫什么名字。".into(),
            })));
        }
        cx.notify();
    }

    pub(crate) fn check_sense_preview(&self, after_escape: bool, cx: &App) {
        assert!(self.services.preview && !self.busy);
        assert_eq!(self.input.read(cx).value().as_ref(), self.original);
        if after_escape {
            assert!(self.sense.is_none());
        } else {
            // Preview settings intentionally lack a provider. Enter must reach the
            // sense editor, retain its draft, and never start a search or request.
            assert!(self.sense.as_ref().unwrap().error.is_some());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{Composer, mentions, sample, sentence_at};
    use light_dict::prompts::messages;

    #[test]
    fn dictionary_examples_are_relevant_and_distinct() {
        let mut entry = sample();
        let mut other = entry.readings[0].clone();
        other.example = Some(("My surname is Lin.".into(), "".into()));
        entry.readings.insert(0, other);
        let sense = Composer::new("name", None, Some(&entry));
        assert_eq!(
            sense
                .examples
                .iter()
                .map(|(en, _)| en.as_str())
                .collect::<Vec<_>>(),
            ["What's your name?", "What should we name our cat?"]
        );
        assert!(mentions("Don't give up!", "GIVE UP"));
        assert!(!mentions("username", "name"));
    }

    #[test]
    fn only_the_clicked_sentence_is_selected() {
        let text = "上文。My name is Jo. Can you name that tune? Another one.";
        let i = text.rfind("name").unwrap();
        assert_eq!(sentence_at(text, i..i + 4), Some("Can you name that tune?"));
        assert_eq!(sentence_at("name\nOther line.", 0..4), None);
        assert_eq!(sentence_at("Why 3.2 here?", 8..12), Some("Why 3.2 here?"));
        assert_eq!(sentence_at(&"x".repeat(401), 0..1), None);
    }

    #[test]
    fn only_explicit_context_is_sent() {
        let composer = Composer::new("name", Some("Private name."), Some(&sample()));
        let data = |line, only| {
            let request = composer.request(line, only).unwrap();
            let message = messages(&request).unwrap();
            serde_json::from_str::<serde_json::Value>(message[1]["content"].as_str().unwrap())
                .unwrap()
        };
        for bare in [data("", false), data("Private name.", true)] {
            assert_eq!(bare, serde_json::json!({"word":"name"}));
        }
        assert_eq!(
            data("  My name is Pat.  ", false),
            serde_json::json!({"word":"name","sentence":"My name is Pat."})
        );
        assert!(
            composer
                .request("My name is Pat.\nPrivate text", false)
                .is_err()
        );
        assert!(composer.request(&"x".repeat(401), false).is_err());
    }
}
