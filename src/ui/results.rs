use super::*;
impl Panel {
    pub(super) fn dictionary_results(&self, mut body: Div, cx: &Context<Self>) -> Div {
        if !self.notice.is_empty() && self.notice != "已复制" {
            body = body.child(small(cx, self.notice.clone()));
        }
        if self.original.is_empty()
            || (self.entries.is_empty()
                && !self.busy
                && self.analysis.is_none()
                && self.sense.is_none())
        {
            return body;
        }
        let mut results = column().gap_3();
        if let Some(entry) = self.current_entry() {
            results = results.child(self.word(entry, cx));
        }
        if self.entries.is_empty() || self.analysis.is_some() || (self.busy && self.sense.is_none())
        {
            results = results.child(self.results(cx));
        }
        body.child(motion::enter(
            results,
            ("lookup", self.transition),
            self.config.motion,
            if self.entry_step == 0 {
                point(0., 3.)
            } else {
                point(self.entry_step as f32 * 8., 0.)
            },
        ))
    }
    fn results(&self, cx: &Context<Self>) -> Div {
        let mut out = column();
        if let Some(analysis) = &self.analysis {
            out = out.child(appear(
                self.analysis_card(analysis, cx),
                "dictionary-lesson",
                self.config.motion,
            ));
        }
        out.when(self.busy && self.sense.is_none(), |s| {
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
