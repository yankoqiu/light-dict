use super::*;

// ECDICT puts part-of-speech and subject markers at the beginning of a line.
// Leave unrecognized abbreviations and the original copyable text intact.
fn split_label(line: &str) -> (&str, &str) {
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

fn short(text: &str, limit: usize) -> String {
    let mut width = 0;
    for (i, c) in text.char_indices() {
        width += if c.is_ascii() { 1 } else { 2 };
        if width > limit {
            let head = &text[..i];
            let start = if matches!(c, '；' | '、' | ',' | '，' | ' ') {
                head
            } else {
                head.rsplit_once(['；', '、', ',', '，', ' '])
                    .map_or(head, |(phrase, _)| phrase)
            };
            let start = if start.is_empty() { head } else { start };
            return format!("{}…", start.trim_end_matches(['；', '、', ',', '，', ' ']));
        }
    }
    text.to_string()
}
fn punctuate(text: &str) -> String {
    if text.contains(query::is_han) {
        text.replace(", ", "；").replace("; ", "；")
    } else {
        text.into()
    }
}

impl Panel {
    pub(super) fn audio_pill(
        &self,
        e: &Entry,
        accent: Accent,
        cx: &Context<Self>,
    ) -> Stateful<Div> {
        let c = palette(cx);
        let (label, ipa, hint, missing) = match accent {
            Accent::Us => ("US", e.us.as_deref(), "播放美式发音", "系统未安装美式语音"),
            Accent::Uk => ("UK", e.uk.as_deref(), "播放英式发音", "系统未安装英式语音"),
        };
        let enabled = accent.available(&self.voices);
        let word = e.word.clone();
        let phonetic = ipa.map_or_else(|| "暂无音标".to_owned(), |s| format!("/{s}/"));
        let pill = |text: String| {
            row()
                .gap_1()
                .rounded_full()
                .bg(rgb(c.soft))
                .px_2()
                .min_h(px(26.))
                .text_color(rgb(c.text))
                .text_size(px(13.))
                .child(text)
        };
        row()
            .id(label)
            .gap(px(4.))
            .max_w_full()
            .tooltip(move |w, cx| {
                gpui_component::tooltip::Tooltip::new(if enabled { hint } else { missing })
                    .build(w, cx)
            })
            .child(
                pill(label.to_owned())
                    .px_1p5()
                    .text_size(px(11.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .flex_shrink_0(),
            )
            .child(
                pill(phonetic)
                    .min_w_0()
                    .when(enabled, |v| v.hover(move |s| s.bg(rgb(c.tint))))
                    .child(icon(
                        if enabled {
                            Glyph::Speaker
                        } else {
                            Glyph::Silent
                        },
                        14.,
                        if enabled { c.icon } else { c.faint },
                    )),
            )
            .when(enabled, |v| {
                v.cursor_pointer().on_click(cx.listener(move |p, _, _, _| {
                    let word = word.clone();
                    let tx = p.updates.clone();
                    std::thread::spawn(move || {
                        if let Err(e) = native::speak(&word, accent) {
                            let _ = tx.send_blocking(Update::Alert(e));
                        }
                    });
                }))
            })
    }

    pub(super) fn definitions(&self, e: &Entry, cx: &Context<Self>) -> Div {
        let c = palette(cx);
        let mut block = column().gap_2().mt_0p5();
        let mut more = false;
        // Keep three labeled senses on the first screen, with room for the phrase.
        let compact = e.senses.lines().nth(2).is_some();
        for (i, line) in e
            .senses
            .lines()
            .map(str::trim)
            .filter(|l| !l.is_empty())
            .enumerate()
        {
            if !self.expanded && i >= 3 {
                more = true;
                break;
            }
            let (mut tag, meaning) = split_label(line);
            if tag.is_empty() && i == 0 && !e.pos.contains(':') && e.pos.chars().count() <= 16 {
                tag = e.pos.trim()
            }
            let full = punctuate(meaning);
            let limit = match (compact, tag.is_empty()) {
                (true, false) => 30,
                (true, true) => 34,
                (false, false) => 56,
                (false, true) => 70,
            };
            let text = if self.expanded {
                full.clone()
            } else {
                short(&full, limit)
            };
            more |= text != full;
            block = block.child(
                row()
                    .id(("definition", i))
                    .items_start()
                    .gap_2()
                    .when(!tag.is_empty(), |v| {
                        v.child(
                            row()
                                .justify_center()
                                .min_w(px(37.))
                                .min_h(px(22.))
                                .flex_shrink_0()
                                .px_1p5()
                                .rounded(px(6.))
                                .bg(rgb(c.highlight))
                                .text_color(rgb(c.accent))
                                .text_size(px(12.))
                                .font_weight(FontWeight::SEMIBOLD)
                                .child(tag.to_owned()),
                        )
                    })
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .text_color(rgb(c.ink))
                            .text_size(px(15.))
                            .line_height(px(22.))
                            .child(Label::new(text).selectable(true)),
                    ),
            );
        }
        block.when(more || self.expanded, |v| {
            v.child(
                row().child(
                    small(
                        cx,
                        if self.expanded {
                            "收起"
                        } else {
                            "展开全部"
                        },
                    )
                    .id("show-senses")
                    .text_color(rgb(c.accent))
                    .cursor_pointer()
                    .hover(|s| s.underline())
                    .on_click(cx.listener(|p, _, _, cx| {
                        p.toggle_definitions();
                        cx.notify()
                    })),
                ),
            )
        })
    }
    pub(crate) fn toggle_definitions(&mut self) {
        self.expanded = !self.expanded;
    }
    fn context_for_word(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let Some(e) = self.entries.get(self.selected) else {
            return;
        };
        let word = e.word.clone();
        if self.focus.as_ref() == Some(&word) {
            self.focus = None;
            self.input.update(cx, |s, cx| s.focus(w, cx));
        } else {
            self.focus = Some(word);
            self.analysis.clear();
            self.context.update(cx, |s, cx| {
                s.set_value("", w, cx);
                s.focus(w, cx);
            });
        }
    }
    pub(crate) fn switch_entry(&mut self, direction: isize) {
        if self.entries.is_empty() {
            return;
        }
        self.transition += 1;
        self.selected =
            (self.selected as isize + direction).rem_euclid(self.entries.len() as isize) as usize;
        self.expanded = false;
        self.focus = None;
        self.analysis.clear();
        self.notice.clear();
        self.stop_request();
    }
    pub(super) fn word_footer(&self, e: &Entry, cx: &Context<Self>) -> Div {
        let c = palette(cx);
        let many = self.entries.len() > 1;
        row()
            .gap_1()
            .child(action(
                "copy-meaning",
                Glyph::Clipboard,
                "复制释义",
                cx,
                |p, _, cx| {
                    if let Some(e) = p.entries.get(p.selected) {
                        p.copy(e.senses.clone(), cx)
                    }
                },
            ))
            .child(action(
                "sense",
                Glyph::Spark,
                "上下文释义",
                cx,
                Panel::context_for_word,
            ))
            .child(action(
                "translate",
                Glyph::Translate,
                "整句翻译",
                cx,
                |p, _, _| p.request(Action::Translate),
            ))
            .child(action(
                "explain",
                Glyph::Globe,
                "学习解析",
                cx,
                |p, _, _| p.request(Action::Explain),
            ))
            .when(many, |v| {
                v.child(action(
                    "prev-entry",
                    Glyph::Back,
                    "上一条释义",
                    cx,
                    |p, _, _| p.switch_entry(-1),
                ))
                .child(
                    small(cx, format!("{}/{}", self.selected + 1, self.entries.len()))
                        .text_color(rgb(c.accent)),
                )
                .child(action(
                    "next-entry",
                    Glyph::Right,
                    "下一条释义",
                    cx,
                    |p, _, _| p.switch_entry(1),
                ))
            })
            .child(
                row()
                    .id("book-source")
                    .ml_1()
                    .gap_1()
                    .min_w_0()
                    .cursor_pointer()
                    .rounded_full()
                    .px_1p5()
                    .h(px(22.))
                    .text_color(rgb(c.accent))
                    .bg(rgb(c.tint))
                    .hover(move |s| s.bg(rgb(c.highlight)))
                    .child(icon(
                        if self.notice == "已复制" {
                            Glyph::Check
                        } else {
                            Glyph::Book
                        },
                        13.,
                        c.accent,
                    ))
                    .child(
                        div()
                            .min_w_0()
                            .overflow_hidden()
                            .whitespace_nowrap()
                            .text_ellipsis()
                            .text_size(px(11.))
                            .child(if self.notice == "已复制" {
                                "已复制"
                            } else {
                                e.book
                            }),
                    )
                    .tooltip(|w, cx| gpui_component::tooltip::Tooltip::new("我的词典").build(w, cx))
                    .on_click(cx.listener(|p, _, w, cx| p.show_library(w, cx))),
            )
            .child(div().flex_1().min_w_0())
    }
    pub(super) fn word(&self, e: &Entry, cx: &Context<Self>) -> Div {
        let c = palette(cx);
        // The original already appears in the shared text editor.
        let lemma = !e.word.eq_ignore_ascii_case(self.original.trim());
        let mut head = row().gap_2().flex_wrap();
        if lemma {
            head = head.child(
                div()
                    .text_size(px(15.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(Label::new(e.word.clone()).selectable(true)),
            );
        }
        if !e.relation.is_empty() {
            head = head.child(small(cx, e.relation.clone()).text_color(rgb(c.accent)));
        } else if !e.variants.is_empty() {
            head = head.child(small(cx, format!("亦作 {}", e.variants)));
        }
        let audio = row().flex_wrap().gap_2().children(
            self.config
                .accents()
                .iter()
                .map(|&accent| self.audio_pill(e, accent, cx)),
        );
        column()
            .gap_3()
            .when(
                lemma || !e.relation.is_empty() || !e.variants.is_empty(),
                |v| v.child(head),
            )
            .child(audio)
            .child(self.definitions(e, cx))
            .when_some(e.phrase.as_ref(), |v, phrase| {
                let text = phrase.text.clone();
                let meaning =
                    punctuate(split_label(phrase.meaning.lines().next().unwrap_or_default()).1);
                v.child(
                    row()
                        .id("related")
                        .cursor_pointer()
                        .px_3()
                        .py_2()
                        .gap_2()
                        .bg(rgb(c.wash))
                        .rounded(px(10.))
                        .hover(move |v| v.bg(rgb(c.tint)))
                        .child(
                            column()
                                .flex_1()
                                .min_w_0()
                                .gap(px(1.))
                                .child(
                                    div()
                                        .text_size(px(15.))
                                        .font_weight(FontWeight::MEDIUM)
                                        .child(text.clone()),
                                )
                                .child(
                                    small(cx, short(&meaning, 40))
                                        .text_color(rgb(c.muted))
                                        .text_size(px(13.)),
                                ),
                        )
                        .child(icon(Glyph::Right, 15., c.muted))
                        .on_click(
                            cx.listener(move |p, _, w, cx| p.lookup_suggestion(&text, w, cx)),
                        ),
                )
            })
    }
}

#[cfg(test)]
mod tests {
    use super::{punctuate, short, split_label};
    #[test]
    fn lexical_labels_preserve_the_definition() {
        assert_eq!(split_label("vt. 预订"), ("vt.", "预订"));
        assert_eq!(split_label(" [医] 医学 "), ("医", "医学"));
        assert_eq!(split_label("U.S. currency"), ("", "U.S. currency"));
        assert_eq!(split_label("a phrase."), ("", "a phrase."));
        assert_eq!(punctuate("早晨, 上午"), "早晨；上午");
        assert_eq!(punctuate("morning, noon"), "morning, noon");
        assert_eq!(short("早晨；上午", 5), "早晨…");
        assert_eq!(short("光；光亮；日光", 12), "光；光亮…");
    }
}
