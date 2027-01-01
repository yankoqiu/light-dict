use super::*;
use light_dict::learning::Point as LearningPoint;

fn section(label: &'static str, content: Div, cx: &App) -> Div {
    let c = palette(cx);
    row()
        .items_start()
        .gap_3()
        .child(
            small(cx, label)
                .flex_shrink_0()
                .line_height(px(21.))
                .text_color(rgb(c.accent))
                .font_weight(FontWeight::MEDIUM),
        )
        .child(content.min_w_0().flex_1())
}

fn line(id: impl Into<ElementId>, text: &str) -> Label {
    Label::new(text.to_owned())
        .id(id)
        .selectable(true)
        .line_height(px(21.))
}

fn point_section(label: &'static str, point: &LearningPoint, cx: &App) -> Div {
    let c = palette(cx);
    let content = column()
        .gap_0p5()
        .when(!point.title.is_empty(), |v| {
            v.child(
                line(label, &point.title)
                    .text_color(rgb(c.ink))
                    .font_weight(FontWeight::SEMIBOLD),
            )
        })
        .child(line((label, 1usize), &point.detail).text_color(rgb(c.text)));
    section(label, content, cx)
}

impl Panel {
    pub(super) fn analysis_card(&self, analysis: &Analysis, cx: &Context<Self>) -> Div {
        let c = palette(cx);
        let sense = matches!(analysis, Analysis::Sense { .. });
        let word_only = sense && self.sense.as_ref().is_some_and(|s| s.word_only);
        let header = row()
            .gap_1p5()
            .child(icon(Glyph::Spark, 15., c.accent))
            .child(
                heading(if word_only {
                    "单词讲解"
                } else if sense {
                    "语境释义"
                } else {
                    "学习解析"
                })
                .text_color(rgb(c.ink)),
            )
            .child(small(cx, "AI 生成"))
            .when(sense, |s| {
                s.child(div().flex_1()).child(
                    small(
                        cx,
                        if word_only {
                            "结合句子"
                        } else {
                            "修改句子"
                        },
                    )
                    .id("edit-sense")
                    .cursor_pointer()
                    .text_color(rgb(c.accent))
                    .hover(|s| s.underline())
                    .on_click(cx.listener(|p, _, w, cx| {
                        p.edit_sense(w, cx);
                        cx.notify();
                    })),
                )
            });
        let card = column()
            .w_full()
            .gap_2p5()
            .rounded_lg()
            .bg(rgb(c.wash))
            .text_color(rgb(c.text))
            .px_3()
            .pt_2p5()
            .pb_3()
            .child(header)
            .when(sense && !word_only, |s| {
                s.child(small(cx, self.context.read(cx).value().to_string()))
            })
            .child(rule(cx));
        match analysis {
            Analysis::Lesson {
                phrase,
                grammar,
                example_en,
                example_zh,
            } => card
                .when_some(phrase.as_ref(), |v, p| {
                    v.child(point_section("短语", p, cx))
                })
                .child(point_section("语法", grammar, cx))
                .child(section(
                    "例句",
                    column()
                        .gap_0p5()
                        .child(line("example-en", example_en).text_color(rgb(c.ink)))
                        .child(line("example-zh", example_zh).text_color(rgb(c.muted))),
                    cx,
                )),
            Analysis::Sense {
                meaning,
                part_of_speech,
                reason,
            } => card
                .child(
                    column()
                        .gap_1()
                        .child(
                            row()
                                .items_start()
                                .child(small(cx, part_of_speech.clone()).line_height(px(21.)))
                                .child(
                                    div().flex_1().min_w_0().child(
                                        line("sense-meaning", meaning)
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .text_color(rgb(c.ink)),
                                    ),
                                ),
                        )
                        .child(line("sense-reason", reason).text_color(rgb(c.text))),
                )
                .child(small(cx, "AI 生成的内容可能有误")),
        }
    }
}
