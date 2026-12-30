use super::*;
use gpui_component::input::Input;
impl Panel {
    pub(super) fn dictionary_results(&self, mut body: Div, cx: &Context<Self>) -> Div {
        if !self.notice.is_empty() && self.notice != "已复制" {
            body = body.child(small(cx, self.notice.clone()));
        }
        if self.original.is_empty()
            || (self.entries.is_empty()
                && !self.busy
                && self.analysis.is_empty()
                && self.focus.is_none())
        {
            return body;
        }
        let mut results = column().gap_3();
        if let Some(entry) = self.current_entry() {
            results = results.child(self.word(entry, cx));
        }
        if self.entries.is_empty() || self.focus.is_some() || !self.analysis.is_empty() || self.busy
        {
            results = results.child(self.results(cx));
        }
        body.child(appear(
            results,
            ("lookup", self.transition),
            self.config.motion,
        ))
    }
    fn results(&self, cx: &Context<Self>) -> Div {
        let c = palette(cx);
        let mut out = column();
        if let Some(word) = &self.focus {
            let word = word.clone();
            out = out
                .child(small(
                    cx,
                    format!("只发送目标词「{word}」和下方核对过的一句话"),
                ))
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
        if !self.analysis.is_empty() {
            out = out.child(
                column()
                    .id("analysis-text")
                    .p_3()
                    .bg(rgb(c.soft))
                    .rounded_md()
                    .child(small(cx, "AI 生成 · 内容可能有误"))
                    .child(Label::new(self.analysis.clone()).selectable(true)),
            );
        }
        out.when(self.busy, |s| {
            s.child(row().child(small(cx, "正在处理…")).child(button(
                "stop",
                "停止",
                false,
                cx,
                |p, _, _| p.stop_request(),
            )))
        })
    }
}
