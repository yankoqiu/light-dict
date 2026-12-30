use super::*;
impl Panel {
    pub(super) fn word(&self, i: usize, e: &Entry, cx: &Context<Self>) -> Stateful<Div> {
        let mut audio = row().flex_wrap().gap_3();
        for &accent in self.config.accents() {
            let (name, ipa) = match accent {
                Accent::Us => ("美", &e.us),
                Accent::Uk => ("英", &e.uk),
            };
            let parts = row()
                .gap_1p5()
                .px_1()
                .py_1()
                .rounded_md()
                .child(small(name).text_color(rgb(MUTED)))
                .child(
                    div().text_color(rgb(0x50556a)).child(
                        ipa.as_ref()
                            .map(|s| format!("/{s}/"))
                            .unwrap_or_else(|| "暂无音标".into()),
                    ),
                );
            if accent.available(&self.voices) {
                let text = e.word.clone();
                audio = audio.child(
                    parts
                        .id((name, i))
                        .cursor_pointer()
                        .hover(|s| s.bg(rgb(TINT)))
                        .child(icon(Glyph::Speaker, 16., ACCENT))
                        .on_click(cx.listener(move |p, _, _, _| {
                            let word = text.clone();
                            let tx = p.updates.clone();
                            std::thread::spawn(move || {
                                if let Err(e) = native::speak(&word, accent) {
                                    let _ = tx.send_blocking(Update::Alert(e));
                                }
                            });
                        })),
                );
            } else {
                audio = audio.child(parts.child(small("无语音").text_size(px(11.))));
            }
        }
        let word = e.word.clone();
        let translation = e.senses.clone();
        column()
            .id(("entry", i))
            .gap_2()
            .child(
                row()
                    .flex_wrap()
                    .gap_2()
                    .child(
                        div()
                            .text_size(px(29.))
                            .line_height(px(36.))
                            .font_weight(FontWeight::BOLD)
                            .child(Label::new(e.word.clone()).selectable(true)),
                    )
                    .when(!e.book.is_empty(), |v| {
                        v.child(
                            small(e.book)
                                .text_size(px(11.))
                                .text_color(rgb(MUTED))
                                .rounded(px(6.))
                                .bg(rgb(SOFT))
                                .px_2()
                                .py_0p5(),
                        )
                    })
                    .when(!e.pos.is_empty(), |s| s.child(small(e.pos.clone())))
                    .when(!e.relation.is_empty(), |s| {
                        s.child(
                            small(format!("{} · {}", e.original, e.relation))
                                .text_color(rgb(ACCENT))
                                .bg(rgb(TINT))
                                .rounded(px(5.))
                                .px_2()
                                .py_0p5(),
                        )
                    })
                    .when(
                        !e.variants.is_empty() && e.relation != "拼写变体",
                        |s| s.child(small(format!("亦作 {}", e.variants))),
                    ),
            )
            .when(
                e.uk.is_some() || e.us.is_some() || self.entries.len() == 1 || i == 0,
                |v| v.child(audio),
            )
            .child(
                div()
                    .text_size(px(16.))
                    .line_height(px(25.))
                    .py_1()
                    .child(Label::new(e.senses.clone()).selectable(true)),
            )
            .child(
                row()
                    .gap_1()
                    .flex_wrap()
                    .mt_1()
                    .border_t_1()
                    .border_color(rgb(LINE))
                    .pt_2()
                    .child(tool(
                        ("sense", i),
                        Glyph::Spark,
                        "上下文释义",
                        cx,
                        move |p, w, cx| {
                            if p.source == Source::Pick {
                                p.send(Command::Edit(p.original.clone(), Some(word.clone())));
                                return;
                            }
                            p.focus = Some(word.clone());
                            p.analysis.clear();
                            p.context.update(cx, |s, cx| {
                                s.set_value("", w, cx);
                                s.focus(w, cx);
                            });
                        },
                    ))
                    .child(tool(
                        ("copy", i),
                        Glyph::Copy,
                        "复制释义",
                        cx,
                        move |p, _, cx| p.copy(translation.clone(), cx),
                    ))
                    .when(
                        self.source != Source::Pick && i + 1 == self.entries.len(),
                        |s| s.child(div().flex_1()).child(self.query_actions(cx)),
                    ),
            )
    }
}
