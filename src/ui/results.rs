use super::*;
use gpui_component::input::Input;
impl Panel {
    pub(super) fn results(&self, cx: &Context<Self>) -> Div {
        let mut out = column();
        if let Some(word) = &self.focus {
            let word = word.clone();
            out = out
                .child(small(format!("只发送目标词「{word}」和下方核对过的一句话")))
                .child(Input::new(&self.context))
                .child(button(
                    "confirm",
                    "确认并发送",
                    true,
                    cx,
                    move |p, _, cx| {
                        let Ok(profile) = p.config.selected(Action::WordSense) else {
                            p.notice = "请先在设置中启用 AI 讲解".into();
                            return;
                        };
                        let mut r = Request::translation(
                            p.context.read(cx).value().to_string(),
                            Direction::EnZh,
                        );
                        r.action = Action::WordSense;
                        r.focus_word = Some(word.clone());
                        p.start(profile.clone(), r);
                    },
                ));
        }
        if !self.translation.is_empty() {
            out = out.child(
                column()
                    .bg(rgb(TINT))
                    .rounded_lg()
                    .p_3()
                    .child(small(if self.streaming {
                        "译文 · 生成中"
                    } else {
                        "译文"
                    }))
                    .child(Label::new(self.translation.clone()).selectable(true)),
            );
        }
        if !self.analysis.is_empty() {
            out = out.child(
                column()
                    .p_3()
                    .bg(rgb(SOFT))
                    .rounded_md()
                    .child(small("AI 生成 · 内容可能有误"))
                    .child(Label::new(self.analysis.clone()).selectable(true)),
            );
        }
        out.when(self.entries.is_empty(), |s| s.child(self.query_actions(cx)))
            .when(!self.translation.is_empty() && !self.busy, |s| {
                s.child(row().child(tool(
                    "copy-output",
                    Glyph::Copy,
                    "复制译文",
                    cx,
                    |p, _, cx| p.copy(p.translation.clone(), cx),
                )))
            })
    }
    pub(super) fn query_actions(&self, cx: &Context<Self>) -> Div {
        let card = self.source == Source::Pick;
        row()
            .gap_1()
            .flex_wrap()
            .when(card, |s| {
                s.child(tool("edit", Glyph::Edit, "编辑原文", cx, |p, _, _| {
                    p.send(Command::Edit(p.original.clone(), None))
                }))
            })
            .when(!card, |s| {
                s.child(button(
                    "translate",
                    "整句翻译",
                    self.entries.is_empty(),
                    cx,
                    |p, _, _| p.request(Action::Translate),
                ))
            })
            .when(self.entries.is_empty(), |v| {
                v.child(tool(
                    "original",
                    Glyph::Copy,
                    "复制原文",
                    cx,
                    |p, _, cx| p.copy(p.original.clone(), cx),
                ))
            })
            .when(!card, |s| {
                s.child(tool(
                    "explain",
                    Glyph::Spark,
                    "学习解析",
                    cx,
                    |p, _, _| p.request(Action::Explain),
                ))
            })
            .when(self.busy, |s| {
                s.child(button("stop", "停止", false, cx, |p, _, _| {
                    p.stop_request();
                }))
            })
    }
}
