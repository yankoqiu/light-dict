use super::*;
impl Panel {
    pub(super) fn search(&self, cx: &Context<Self>) -> Div {
        let result = !self.original.is_empty();
        let field = row()
            .gap_3()
            .rounded(px(17.))
            .border_1()
            .border_color(rgb(0xdde6f3))
            .bg(rgb(0xf6f9fd))
            .p(px(10.))
            .pl(px(16.))
            .min_h(px(58.))
            .child(icon(Glyph::Search, 22., ACCENT))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .text_size(px(16.))
                    .child(Textarea::new(&self.input).appearance(false).bordered(false)),
            )
            .child(
                row()
                    .id("search")
                    .justify_center()
                    .cursor_pointer()
                    .bg(rgb(ACCENT))
                    .rounded_full()
                    .w(px(36.))
                    .h(px(36.))
                    .tooltip(|w, cx| {
                        gpui_component::tooltip::Tooltip::new("查询  Enter").build(w, cx)
                    })
                    .hover(|s| s.bg(rgb(0x0759be)))
                    .child(icon(Glyph::Return, 19., PAPER))
                    .on_click(cx.listener(|p, _, w, cx| {
                        p.search_text(p.input.read(cx).value().to_string(), w);
                        cx.notify()
                    })),
            );
        let mut search = column().gap_3().child(field);
        if result {
            let choices = row()
                .gap_0p5()
                .p(px(3.))
                .bg(rgb(SOFT))
                .rounded_lg()
                .children(
                    [
                        (None, "自动"),
                        (Some(Direction::EnZh), "英 → 中"),
                        (Some(Direction::ZhEn), "中 → 英"),
                    ]
                    .map(|(d, name)| {
                        segment(name, name, d == self.direction, cx, move |p, _, cx| {
                            if p.direction == d {
                                return;
                            }
                            p.direction = d;
                            p.jobs.cancel();
                            p.busy = false;
                            p.streaming = false;
                            p.translation.clear();
                            p.analysis.clear();
                            cx.notify()
                        })
                    }),
                );
            return search
                .child(
                    row()
                        .justify_between()
                        .child(choices)
                        .child(small("Shift + Enter 换行")),
                )
                .child(rule());
        }
        let examples = row().gap_2().child(small("试试").mr_1()).children(
            ["went", "colour", "give up", "运行"].map(|t| {
                div()
                    .id(t)
                    .text_size(px(13.))
                    .text_color(rgb(0x334862))
                    .bg(rgb(SOFT))
                    .px_2()
                    .py_1()
                    .rounded_full()
                    .cursor_pointer()
                    .hover(|s| s.bg(rgb(TINT)).text_color(rgb(ACCENT)))
                    .child(t)
                    .on_click(cx.listener(move |p, _, w, cx| {
                        p.input.update(cx, |v, cx| v.set_value(t, w, cx));
                        p.search_text(t.into(), w);
                        cx.notify()
                    }))
            }),
        );
        let hints = row().justify_between().flex_wrap().children(
            [
                (
                    Glyph::Pointer,
                    "点词",
                    if cfg!(windows) {
                        "Alt+单击"
                    } else {
                        "Option+单击"
                    },
                ),
                (Glyph::Scan, "框选", &self.config.shortcuts[1]),
                (Glyph::Clipboard, "剪贴板", &self.config.shortcuts[2]),
            ]
            .map(|(g, label, chord)| {
                row()
                    .flex_shrink_0()
                    .gap_1p5()
                    .child(icon(g, 15., MUTED))
                    .child(small(label))
                    .child(small(chord.replace("+", " + ")).text_color(rgb(0x49586b)))
            }),
        );
        search = search.child(examples);
        search.child(rule()).child(hints)
    }
}
