use super::*;
use gpui_component::input::TextDecoration;
use std::ops::Range;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Side {
    Original,
    Translation,
}

#[derive(Clone, PartialEq, Eq, Debug)]
struct Mark {
    side: Side,
    range: Range<usize>,
}

// GPUI text positions are UTF-8 byte offsets, including across wrapped lines.
// Only join punctuation when it sits between letters in the same word.
fn word_at(text: &str, index: usize) -> Option<Range<usize>> {
    let latin = |c: char| c.is_ascii_alphabetic() || matches!(c,'À'..='Ö'|'Ø'..='ö'|'ø'..='ɏ');
    let mut start = None;
    let mut iter = text.char_indices().peekable();
    while let Some((i, c)) = iter.next() {
        if latin(c) {
            start.get_or_insert(i);
        } else if start.is_some()
            && matches!(c, '\'' | '’' | '-' | '‐' | '‑' | '.')
            && iter.peek().is_some_and(|(_, next)| latin(*next))
        {
            continue;
        } else {
            if i >= index {
                return start.filter(|_| index < i).map(|s| s..i);
            }
            start = None;
        }
    }
    start
        .filter(|&s| s <= index && index < text.len())
        .map(|s| s..text.len())
}

struct Lookup {
    mark: Mark,
    word: String,
    items: Vec<Entry>,
    index: usize,
    status: &'static str,
}

#[derive(Default)]
pub(super) struct Reader {
    pub(super) active: bool,
    hover: Option<Mark>,
    selection: Option<Mark>,
    anchor: Option<(Side, usize)>,
    lookup: Option<Lookup>,
    sequence: u64,
    pub(super) scroll: ScrollHandle,
    pub(super) reveal_end: std::rc::Rc<std::cell::Cell<bool>>,
    before_lookup: Point<Pixels>,
}

impl Reader {
    pub(super) fn reset(&mut self) {
        let sequence = self.sequence.wrapping_add(1);
        *self = Self {
            sequence,
            ..Default::default()
        };
    }
    pub(super) fn clear_hover(&mut self) {
        self.hover = None;
        self.anchor = None;
    }
    pub(super) fn receive(&mut self, id: u64, result: Result<Route>) {
        let Some(word) = self.lookup.as_mut().filter(|_| self.sequence == id) else {
            return;
        };
        match result {
            Ok(Route::Found(entries)) if !entries.is_empty() => word.items = entries,
            Err(e) => word.status = e,
            _ => word.status = "已启用的词典中没有这个词",
        }
        self.reveal_end.set(true);
    }
    fn cycle(&mut self, by: isize) {
        if let Some(word) = &mut self.lookup
            && word.items.len() > 1
        {
            word.index = (word.index as isize + by).rem_euclid(word.items.len() as isize) as usize;
            self.reveal_end.set(true);
        }
    }
}

impl Panel {
    pub(super) fn open_reader(&mut self) {
        self.reader.reset();
        self.reader.active = true;
        self.transition += 1;
        self.definition_view = DefinitionView::Brief;
    }
    pub(crate) fn dismiss_word(&mut self, cx: &mut Context<Self>) -> bool {
        if self.editor.is_some() || self.reader.lookup.take().is_none() {
            return false;
        }
        self.discard_sense();
        self.playback = None;
        self.reader.clear_hover();
        self.reader.reveal_end.set(false);
        self.reader.scroll.set_offset(self.reader.before_lookup);
        self.definition_view = DefinitionView::Brief;
        cx.notify();
        true
    }
    fn find_in_sentence(&mut self, mark: Mark, cx: &App) {
        self.discard_sense();
        self.playback = None;
        let text = match mark.side {
            Side::Original => self
                .input
                .read(cx)
                .value()
                .get(mark.range.clone())
                .map(str::to_owned),
            Side::Translation => self.translation.get(mark.range.clone()).map(str::to_owned),
        };
        let Some(word) = text else {
            return;
        };
        if self.reader.lookup.is_none() {
            self.reader.before_lookup = self.reader.scroll.offset();
        }
        self.reader.clear_hover();
        self.reader.selection = None;
        self.definition_view = DefinitionView::Brief;
        self.reader.sequence = self.reader.sequence.wrapping_add(1);
        let id = self.reader.sequence;
        self.reader.lookup = Some(Lookup {
            mark,
            word: word.clone(),
            items: vec![],
            index: 0,
            status: "正在查词…",
        });
        self.reader.reveal_end.set(true);
        let tx = self.updates.clone();
        let services = self.services.clone();
        if self.voices.is_none() {
            self.refresh_voices();
        }
        std::thread::spawn(move || {
            // A word click is always offline, independently of a streaming translation.
            let result = services.lookup(&word, Source::Pick);
            let _ = tx.send_blocking(Update::Word(id, result));
        });
    }
    pub(super) fn copy_selection(&mut self, e: &KeyDownEvent, cx: &mut Context<Self>) -> bool {
        let k = &e.keystroke;
        let modifier = if cfg!(target_os = "macos") {
            k.modifiers.platform
        } else {
            k.modifiers.control
        };
        if !modifier || k.key != "c" || k.modifiers.alt {
            return false;
        }
        let Some(mark) = self.reader.selection.as_ref() else {
            return false;
        };
        let Some(text) = self
            .translation
            .get(mark.range.clone())
            .filter(|s| !s.is_empty())
        else {
            return false;
        };
        self.copy(text.to_owned(), cx);
        true
    }

    fn highlights(&self, side: Side, text: &str, cx: &App) -> Vec<(Range<usize>, HighlightStyle)> {
        let c = palette(cx);
        let valid = |m: &&Mark| m.side == side && text.get(m.range.clone()).is_some();
        let selected = self.reader.selection.as_ref().filter(valid);
        let chosen = self.reader.lookup.as_ref().map(|l| &l.mark).filter(valid);
        let hover = self.reader.hover.as_ref().filter(valid);
        let mut highlights = Vec::new();
        let mut add = |m: &Mark, bg| {
            highlights.push((
                m.range.clone(),
                HighlightStyle {
                    background_color: Some(rgb(bg).into()),
                    ..Default::default()
                },
            ))
        };
        if let Some(mark) = selected {
            add(mark, c.selection)
        } else {
            if let Some(mark) = chosen {
                add(mark, c.highlight)
            }
            if let Some(mark) = hover
                && chosen.is_none_or(|m| {
                    m.range.end <= mark.range.start || mark.range.end <= m.range.start
                })
            {
                add(mark, c.tint)
            }
        }
        highlights.sort_by_key(|(r, _)| r.start);
        highlights
    }

    // Textarea resolves the caret nearest the pointer. The right half of
    // a glyph maps to the offset after it, including the last letter of a word.
    fn input_word(&self, position: Point<Pixels>, cx: &App) -> Option<Mark> {
        let input = self.input.read(cx);
        if input.is_composing() {
            return None;
        }
        input.hit_test(position)?;
        let (offset, at_wrap) = input.index_for_mouse_position(position);
        let caret = input.range_to_bounds(&(offset..offset))?;
        let index = if at_wrap
            || (position.y >= caret.top()
                && position.y < caret.bottom()
                && position.x < caret.left())
        {
            offset.checked_sub(1)?
        } else {
            offset
        };
        let text = input.value();
        let range = word_at(&text, index)?;
        if !self.reader.active
            && self.current_entry().is_some()
            && &text[range.clone()] == text.trim()
        {
            return None;
        }
        if let Some(bounds) = input.range_to_bounds(&range)
            && bounds.size.height <= caret.size.height
            && !bounds.contains(&position)
        {
            return None;
        }
        Some(Mark {
            side: Side::Original,
            range,
        })
    }

    pub(super) fn sync_input_highlight(&self, cx: &mut Context<Self>) {
        let input = self.input.read(cx);
        if self.reader.hover.is_none()
            && self.reader.lookup.is_none()
            && input.decorations().is_empty()
        {
            return;
        }
        let styles = self
            .highlights(Side::Original, &input.value(), cx)
            .into_iter()
            .map(|(range, style)| TextDecoration::new(range, style))
            .collect::<Vec<_>>();
        if input.decorations() != styles {
            self.input
                .update(cx, |input, cx| input.set_decorations(styles, cx));
        }
    }

    fn editable_source(&self, cx: &Context<Self>) -> Stateful<Div> {
        let c = palette(cx);
        let size = gpui_component::Size::Small;
        div()
            .id("source-passage")
            .flex_shrink_0()
            .mx(-size.input_px())
            .my(-size.input_py())
            .rounded(px(8.))
            .hover(move |s| s.bg(rgb(c.wash)))
            .child(self.editor_field(cx))
            .on_mouse_move(cx.listener(|p, e: &MouseMoveEvent, _, cx| {
                let hover = if e.pressed_button.is_none() {
                    p.input_word(e.position, cx)
                } else {
                    None
                };
                if p.reader.hover != hover {
                    p.reader.hover = hover;
                    cx.notify();
                }
            }))
            .on_hover(cx.listener(|p, inside: &bool, _, cx| {
                if !inside
                    && p.reader
                        .hover
                        .as_ref()
                        .is_some_and(|m| m.side == Side::Original)
                {
                    p.reader.hover = None;
                    cx.notify();
                }
            }))
            .on_scroll(cx.listener(|p, _, _, cx| {
                if p.reader.hover.take().is_some() {
                    cx.notify()
                }
            }))
            .capture_any_mouse_down(cx.listener(|p, e: &MouseDownEvent, w, cx| {
                if e.button != MouseButton::Left {
                    return;
                }
                p.reader.selection = None;
                p.reader.clear_hover();
                if e.modifiers.alt
                    && !e.modifiers.control
                    && let Some(mark) = p.input_word(e.position, cx)
                {
                    // Consume only lookup presses, before the editor moves the caret.
                    w.prevent_default();
                    cx.stop_propagation();
                    p.find_in_sentence(mark, cx);
                }
                cx.notify();
            }))
    }

    fn translated_text(&self, cx: &Context<Self>) -> Stateful<Div> {
        let c = palette(cx);
        let text = &self.translation;
        let side = Side::Translation;
        let styled = StyledText::new(text.clone()).with_highlights(self.highlights(side, text, cx));
        let layout = styled.layout().clone();
        let hit = layout.clone();
        div()
            .id("translated-passage")
            .w_full()
            .flex_shrink_0()
            .role(gpui::Role::Label)
            .aria_value(text.to_owned())
            .line_height(px(23.))
            .text_size(px(15.5))
            .text_color(rgb(c.ink))
            .cursor_text()
            .child(styled)
            .on_mouse_move(cx.listener(move |p, e: &MouseMoveEvent, _, cx| {
                let offset = layout.index_for_position(e.position);
                if e.pressed_button == Some(MouseButton::Left)
                    && let Some((from, anchor)) = p.reader.anchor
                    && from == side
                {
                    let end = offset.unwrap_or_else(|i| i);
                    let range = anchor.min(end)..anchor.max(end);
                    p.reader.selection = (!range.is_empty()).then_some(Mark { side, range });
                    p.reader.hover = None;
                    cx.notify();
                    return;
                }
                let hover = offset
                    .ok()
                    .and_then(|pos| word_at(&p.translation, pos))
                    .map(|range| Mark { side, range });
                if p.reader.hover != hover {
                    p.reader.hover = hover;
                    cx.notify()
                }
            }))
            .on_hover(cx.listener(move |p, inside: &bool, _, cx| {
                if !inside && p.reader.hover.as_ref().is_some_and(|h| h.side == side) {
                    p.reader.hover = None;
                    cx.notify()
                }
            }))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |p, e: &MouseDownEvent, w, cx| {
                    let offset = hit.index_for_position(e.position);
                    p.reader.anchor = None;
                    p.reader.selection = None;
                    if e.modifiers.alt && !e.modifiers.control {
                        if let Ok(i) = offset
                            && let Some(range) = word_at(&p.translation, i)
                        {
                            p.find_in_sentence(Mark { side, range }, cx);
                            w.prevent_default();
                            cx.stop_propagation();
                        }
                    } else if let Ok(i) = offset {
                        if e.click_count >= 2 {
                            p.reader.selection =
                                word_at(&p.translation, i).map(|range| Mark { side, range });
                        } else {
                            p.reader.anchor = Some((side, i));
                        }
                    }
                    cx.notify()
                }),
            )
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|p, _, _, _| p.reader.anchor = None),
            )
            .on_mouse_up_out(
                MouseButton::Left,
                cx.listener(|p, _, _, _| p.reader.anchor = None),
            )
    }

    #[cfg(feature = "visual-tests")]
    pub(super) fn preview_inline_sense(
        &mut self,
        entry: Entry,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let line = "I know your name. Can you name that song?";
        let i = line.rfind("name").unwrap();
        self.open_reader();
        self.original = line.into();
        self.translation = "我知道你的名字。你能说出那首歌的歌名吗？".into();
        self.input.update(cx, |s, cx| s.set_value(line, w, cx));
        self.reader.lookup = Some(Lookup {
            word: "name".into(),
            mark: Mark {
                side: Side::Original,
                range: i..i + 4,
            },
            items: vec![entry],
            index: 0,
            status: "",
        });
        self.context_in_reader(w, cx);
        assert_eq!(
            self.context.read(cx).value().as_ref(),
            "Can you name that song?"
        );
    }

    fn context_in_reader(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let Some(lookup) = &self.reader.lookup else {
            return;
        };
        let text = match lookup.mark.side {
            Side::Original => &self.original,
            Side::Translation => &self.translation,
        };
        let sentence = sense::sentence_at(text, lookup.mark.range.clone());
        let composer = sense::Composer::new(&lookup.word, sentence, lookup.items.get(lookup.index));
        self.reader.selection = None;
        self.toggle_sense(composer, w, cx);
    }

    fn inline_word(&self, lookup: &Lookup, cx: &Context<Self>) -> Div {
        let c = palette(cx);
        let entry = lookup.items.get(lookup.index);
        let many = lookup.items.len() > 1;
        let mut panel = column()
            .gap_2()
            .px_3()
            .py_2p5()
            .rounded(px(12.))
            .bg(rgb(c.wash))
            .child(
                row()
                    .gap_1()
                    .child(
                        div()
                            .min_w_0()
                            .flex_1()
                            .text_size(px(18.))
                            .font_weight(FontWeight::BOLD)
                            .child(entry.map_or(&lookup.word, |e| &e.word).clone()),
                    )
                    .when_some(entry, |s, e| {
                        s.child(
                            small(cx, e.book.clone())
                                .max_w(px(160.))
                                .truncate()
                                .text_color(rgb(c.accent)),
                        )
                    })
                    .when(many, |s| {
                        s.child(action(
                            "previous-sense",
                            Glyph::Back,
                            "上一条",
                            cx,
                            |p, _, _| {
                                p.definition_view = DefinitionView::Brief;
                                p.playback = None;
                                p.discard_sense();
                                p.reader.cycle(-1)
                            },
                        ))
                        .child(small(
                            cx,
                            format!("{}/{}", lookup.index + 1, lookup.items.len()),
                        ))
                        .child(action(
                            "next-sense",
                            Glyph::Right,
                            "下一条",
                            cx,
                            |p, _, _| {
                                p.definition_view = DefinitionView::Brief;
                                p.playback = None;
                                p.discard_sense();
                                p.reader.cycle(1)
                            },
                        ))
                    })
                    .when(!self.busy || self.sense.is_some(), |v| {
                        v.child(action(
                            "sense-inline",
                            Glyph::Spark,
                            "解析单词在这句中的含义",
                            cx,
                            Panel::context_in_reader,
                        ))
                    })
                    .child(action(
                        "copy-inline",
                        Glyph::Copy,
                        "复制单词",
                        cx,
                        |p, _, cx| {
                            if let Some(data) = &p.reader.lookup {
                                p.copy(data.word.clone(), cx)
                            }
                        },
                    ))
                    .child(action(
                        "close-inline",
                        Glyph::Close,
                        "返回原句",
                        cx,
                        |p, _, cx| {
                            p.dismiss_word(cx);
                        },
                    )),
            );
        if let Some(entry) = entry {
            if !entry.relation.is_empty() {
                panel = panel.child(small(cx, format!("{} · {}", lookup.word, entry.relation)));
            }
            panel = panel
                .child(
                    row().flex_wrap().gap_2().children(
                        self.config
                            .accents()
                            .iter()
                            .map(|&a| self.audio_pill(entry, a, cx)),
                    ),
                )
                .child(motion::swap(
                    self.definitions(entry, cx),
                    "inline-entry",
                    lookup.index,
                    self.config.motion,
                ));
        } else {
            panel = panel.child(small(cx, lookup.status))
        }
        panel
    }

    fn query_footer(&self, compact: bool, cx: &Context<Self>) -> Div {
        let c = palette(cx);
        let detail = self.reader.lookup.is_some();
        let hint = if self.notice == "已复制" {
            "已复制"
        } else if self.source == Source::Region
            && self.original.is_empty()
            && !self.input.read(cx).value().is_empty()
        {
            "按 Enter 重新查询"
        } else if self.original.is_empty() && !detail {
            if compact {
                "Enter 提交　Shift + Enter 换行"
            } else if cfg!(target_os = "macos") {
                "Enter 提交　Shift + Enter 换行　⌥ + 单击查词"
            } else {
                "Enter 提交　Shift + Enter 换行　Alt + 单击查词"
            }
        } else if cfg!(target_os = "macos") {
            "⌥ + 单击查词"
        } else {
            "Alt + 单击查词"
        };
        let footer = self.footer_row().when(
            self.original.is_empty() && self.input.read(cx).value().is_empty(),
            |r| r.child(self.scan_button(compact, cx)),
        );
        let close = self.escape_key(
            if self.sense.is_some() {
                "收起"
            } else if detail {
                "返回原句"
            } else {
                "退出"
            },
            cx,
        );
        if !self.reader.active
            && let Some(e) = self.current_entry()
        {
            return footer
                .child(self.word_footer(e, cx).flex_1().min_w_0())
                .child(close);
        }
        footer
            .when(
                !detail
                    && (self.restore_lines.is_some() || self.input.read(cx).value().contains('\n')),
                |row| row.child(self.line_action(cx)),
            )
            .when(self.reader.active && !self.original.is_empty(), |v| {
                v.child(self.sentence_audio(false, compact, cx))
            })
            .when(
                self.reader.active && !self.translation.is_empty() && !self.streaming,
                |v| v.child(self.sentence_audio(true, compact, cx)),
            )
            .when(!self.translation.is_empty() && !self.streaming, |v| {
                v.child(action(
                    "copy-translation",
                    Glyph::Clipboard,
                    "复制译文",
                    cx,
                    |p, _, cx| p.copy(p.translation.clone(), cx),
                ))
            })
            .when(
                !self.reader.active && !self.original.is_empty() && !self.busy,
                |v| {
                    v.child(action(
                        "translate",
                        Glyph::Translate,
                        "整句翻译",
                        cx,
                        |p, _, _| p.request(Action::Translate),
                    ))
                },
            )
            .when(!self.original.is_empty() && !self.busy, |v| {
                v.child(action(
                    "explain",
                    Glyph::Spark,
                    "学习解析",
                    cx,
                    |p, _, _| p.request(Action::Explain),
                ))
            })
            .when(
                self.reader.active && self.busy && self.sense.is_none(),
                |v| {
                    v.child(
                        small(cx, "停止")
                            .id("stop")
                            .text_color(rgb(c.accent))
                            .cursor_pointer()
                            .px_2()
                            .on_click(cx.listener(|p, _, _, cx| {
                                p.stop_request();
                                cx.notify()
                            })),
                    )
                },
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .h(px(28.))
                    .flex()
                    .items_center()
                    .pl_2()
                    .child(
                        div()
                            .min_w_0()
                            .overflow_hidden()
                            .whitespace_nowrap()
                            .text_ellipsis()
                            .text_size(px(11.))
                            .text_color(rgb(if self.notice == "已复制" {
                                c.accent
                            } else {
                                c.muted
                            }))
                            .child(hint),
                    ),
            )
            .child(close)
    }

    fn translation_results(&self, mut text: Div, cx: &Context<Self>) -> Div {
        let c = palette(cx);
        if !self.translation.is_empty() {
            let translated = div().w_full().child(self.translated_text(cx));
            text = text.child(motion::enter(
                translated,
                ("translated", self.transition),
                self.config.motion,
                point(0., 0.),
            ));
        }
        if self.busy && self.sense.is_none() {
            text = text.child(
                small(
                    cx,
                    if self.streaming || self.translation.is_empty() {
                        "正在翻译…"
                    } else {
                        "正在解析…"
                    },
                )
                .line_height(px(23.))
                .text_color(rgb(c.accent)),
            );
        }
        if !self.notice.is_empty() && self.notice != "已复制" {
            text = text.child(small(cx, self.notice.clone()));
        }
        if !self.original.is_empty() && self.translation.is_empty() && !self.busy {
            let disabled = self.config.selected(Action::Translate).is_err();
            text = text.child(
                row().child(
                    row()
                        .id("translate-again")
                        .gap_1p5()
                        .cursor_pointer()
                        .rounded_lg()
                        .bg(rgb(c.tint))
                        .px_2p5()
                        .py_1p5()
                        .hover(move |s| s.bg(rgb(c.highlight)))
                        .child(icon(
                            if disabled {
                                Glyph::Settings
                            } else {
                                Glyph::Retry
                            },
                            14.,
                            c.accent,
                        ))
                        .child(
                            small(
                                cx,
                                if disabled {
                                    "设置翻译服务"
                                } else {
                                    "重新翻译"
                                },
                            )
                            .text_color(rgb(c.accent)),
                        )
                        .on_click(cx.listener(move |p, _, w, cx| {
                            if disabled {
                                p.show_settings(w, cx);
                                p.navigate(Page::Services, w, cx);
                            } else {
                                p.request(Action::Translate);
                                cx.notify();
                            }
                        })),
                ),
            );
        }
        if let Some(analysis) = &self.analysis {
            text = text.child(appear(
                self.analysis_card(analysis, cx),
                "lesson",
                self.config.motion,
            ));
        }
        text
    }

    pub(super) fn query_view(&self, compact: bool, cx: &Context<Self>) -> Div {
        let c = palette(cx);
        let body = column()
            .flex_shrink_0()
            .w_full()
            .when_some(self.measured.get().page_size(), |v, s| v.w(s.width))
            .gap_3()
            .px_5()
            .pt_1()
            .pb_3()
            .child(self.editable_source(cx));
        let mut text = if self.reader.active {
            self.translation_results(body, cx)
        } else {
            self.dictionary_results(body, cx)
        };
        if let Some(word) = &self.reader.lookup {
            text = text.child(appear(
                self.inline_word(word, cx),
                ("inline", self.reader.sequence as usize),
                self.config.motion,
            ));
        }
        if let Some(sense) = &self.sense {
            text = text.child(motion::enter(
                self.sense_card(sense, cx),
                if sense.editing() {
                    "sense-input"
                } else {
                    "sense-result"
                },
                self.config.motion,
                point(0., if sense.editing() { 0. } else { 3. }),
            ));
        }
        let scroller = self
            .fitted_body(text, cx)
            .track_scroll(&self.reader.scroll)
            .on_scroll(cx.listener(|p, _, _, cx| {
                if p.reader.hover.take().is_some() {
                    cx.notify();
                }
            }));
        column()
            .size_full()
            .gap_0()
            .bg(rgb(c.paper))
            .child(self.query_header(cx))
            .child(scroller)
            .child(self.query_footer(compact, cx))
    }
}

impl Panel {
    pub(crate) fn preview_sentence(&mut self, page: i32, w: &mut Window, cx: &mut Context<Self>) {
        assert!(self.services.preview);
        if page == 27 {
            self.input.update(cx, |s, cx| {
                s.replace_text_in_range(None, "Add collaborators to this repository", w, cx)
            });
            cx.notify();
            return;
        }
        let (original, translation) = if matches!(page, 25 | 26) {
            ("how are you?", "你好吗？")
        } else if page == 51 {
            let reply = Reply::parse(Action::Explain, serde_json::json!({
                "phraseEn": "handle this",
                "phrase": "处理这件事。这里的 this 指上文提到的情况。",
                "grammarTitle": "现在进行时的疑问句",
                "grammar": "用 How 提问时，把 are 放在主语 people 前面。are handling 表示正在应对，强调目前的做法。",
                "exampleEn": "How are teams handling the new policy?",
                "exampleZh": "各个团队是如何应对新政策的？"
            }).to_string()).unwrap();
            let Reply::Analysis(analysis) = reply else {
                unreachable!()
            };
            self.analysis = Some(analysis);
            ("How are people handling this?", "人们是如何处理这件事的？")
        } else if page == 28 {
            (
                "New user registration has reopened following a security incident that has been resolved.",
                "安全事件已解决，新用户注册重新开放。",
            )
        } else if page == 19 {
            (
                "No issues found, try a different filter.",
                "未发现问题，请尝试不同的过滤器。",
            )
        } else {
            (
                "arXiv is a free distribution service and an open-access archive for more than 3.2 million scholarly articles in the fields of physics, mathematics, computer science, quantitative biology, quantitative finance, statistics, electrical engineering and systems science, and economics.\nMaterials on this site are not peer-reviewed by arXiv.",
                "arXiv 提供免费分发服务和开放获取的学术档案，收录了超过 320 万篇论文，涵盖物理学、数学、计算机科学、定量生物学、定量金融学、统计学、电气工程与系统科学以及经济学等领域。\n本站资料未经 arXiv 同行评审。",
            )
        };
        if page == 21 {
            self.input
                .update(cx, |s, cx| s.replace_text_in_range(None, original, w, cx));
        } else {
            self.original = original.replace('\n', " ");
            self.input
                .update(cx, |s, cx| s.set_value(self.original.clone(), w, cx));
            self.translation = translation.replace('\n', "");
            self.open_reader();
        }
        cx.notify();
    }
    pub(crate) fn has_translation(&self) -> bool {
        self.reader.active && !self.translation.is_empty()
    }
    pub(crate) fn check_newline(&self, cx: &App) {
        assert_eq!(self.input.read(cx).value().as_ref(), "how are you\n");
        self.check_draft(cx);
    }
    pub(crate) fn check_draft(&self, cx: &App) {
        assert!(self.original.is_empty() && self.translation.is_empty() && !self.busy);
        assert!(!self.input.read(cx).value().is_empty());
    }
    #[cfg(feature = "visual-tests")]
    pub(crate) fn input_selection(&self, cx: &App) -> Range<usize> {
        self.input.read(cx).selected_range()
    }
    #[cfg(feature = "visual-tests")]
    pub(crate) fn preview_pointer(&self, cx: &App) -> Point<Pixels> {
        let begin = self.input.read(cx).value().find("computer").unwrap();
        self.input
            .read(cx)
            .range_to_bounds(&(begin..begin + 8))
            .expect("visible input word")
            .center()
    }
    #[cfg(feature = "visual-tests")]
    pub(crate) fn check_word_preview(&self, clicked: bool, cx: &App) {
        let field = self.input.read(cx);
        assert!(
            field
                .decorations()
                .iter()
                .any(|d| &field.value()[d.range.clone()] == "computer")
        );
        if self.original.is_empty() {
            self.check_draft(cx)
        } else {
            assert_eq!(field.value().as_ref(), self.original);
        }

        if clicked {
            let item = self
                .reader
                .lookup
                .as_ref()
                .expect("alt-click retained lookup");
            assert_eq!(item.items[0].word, "computer");
            assert!(self.original.is_empty() || self.translation.contains("计算机科学"));
        } else {
            let mark = self.reader.hover.as_ref().expect("highlight a word");
            assert_eq!(&field.value()[mark.range.clone()], "computer");
            assert!(self.reader.lookup.is_none());
        }
    }
    #[cfg(feature = "visual-tests")]
    pub(crate) fn check_sentence_return(&self) {
        assert!(self.reader.lookup.is_none());
        assert_eq!(self.reader.scroll.offset(), self.reader.before_lookup);
        assert!(self.original.is_empty() || self.translation.contains("计算机科学"));
    }
}

#[cfg(test)]
mod tests {
    use super::word_at;
    #[test]
    fn words_use_utf8_positions_and_keep_internal_punctuation() {
        let text = "中文\n“don't”  open-access.\nWe’re in the U.S.A. 3.2 million.";
        for word in ["don't", "open-access", "We’re", "U.S.A", "million"] {
            let i = text.find(word).unwrap();
            for (off, _) in word.char_indices() {
                assert_eq!(word_at(text, i + off), Some(i..i + word.len()));
            }
        }
        for token in ["中", "\n", "”", "  ", "3.2", "2 million"] {
            assert_eq!(word_at(text, text.find(token).unwrap()), None);
        }
        assert_eq!(word_at(text, text.len() - 1), None);
        assert_eq!(word_at(text, text.len()), None);
    }
}
