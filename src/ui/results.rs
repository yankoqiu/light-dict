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
                && self.analysis.is_none()
                && self.focus.is_none())
        {
            return body;
        }
        let mut results = column().gap_3();
        if let Some(entry) = self.current_entry() {
            results = results.child(self.word(entry, cx));
        }
        if self.entries.is_empty() || self.focus.is_some() || self.analysis.is_some() || self.busy {
            results = results.child(self.results(cx));
        }
        body.child(appear(
            results,
            ("lookup", self.transition),
            self.config.motion,
        ))
    }
    fn results(&self, cx: &Context<Self>) -> Div {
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
        if let Some(analysis) = &self.analysis {
            out = out.child(self.analysis_card(analysis, cx));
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
