use super::*;
use light_dict::region::join_lines;

impl Panel {
    pub(crate) fn finish_scan(
        &mut self,
        result: Result<String>,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.scanning {
            return;
        }
        self.scanning = false;
        match result {
            Ok(text) => {
                self.input
                    .update(cx, |s, cx| s.set_value(text.clone(), w, cx));
                self.submit(text, Source::Region);
            }
            Err(msg) => self.notice = msg.into(),
        }
        if let Some(anchor) = self.anchor
            && !self.services.preview
        {
            native::resize_card(w, anchor, search_size(), cx);
        } else {
            w.resize(search_size());
        }
        cx.notify();
    }

    pub(super) fn scan_progress(&self, cx: &Context<Self>) -> Div {
        let c = palette(cx);
        let mark = div()
            .flex()
            .items_center()
            .justify_center()
            .size(px(34.))
            .rounded(px(11.))
            .bg(rgb(c.tint))
            .child(icon(Glyph::Scan, 20., c.accent));
        let mark = if self.config.motion {
            mark.with_animation(
                "recognizing",
                Animation::new(std::time::Duration::from_millis(1250)).repeat(),
                |v, t| v.opacity(0.78 + 0.22 * (t * std::f32::consts::TAU).cos()),
            )
            .into_any_element()
        } else {
            mark.into_any_element()
        };
        row()
            .size_full()
            .px_4()
            .gap_3()
            .child(mark)
            .child(div().flex_1().child("正在识别文字…"))
            .child(self.escape_key("取消", cx))
    }

    // Keep the raw line breaks available until the user edits or submits.
    // Changing layout is a local edit, not another paid translation.
    fn toggle_lines(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let text = self.input.read(cx).value().to_string();
        let next = if let Some(raw) = self.restore_lines.take() {
            raw
        } else {
            let joined = join_lines(&text);
            self.restore_lines = Some(text);
            joined
        };
        self.reset();
        self.original.clear();
        self.input.update(cx, |s, cx| {
            s.set_value(next, w, cx);
            s.focus(w, cx);
        });
        cx.notify();
    }

    #[cfg(feature = "visual-tests")]
    pub(crate) fn check_scan_lines(&self, wrapped: bool, cx: &App) {
        assert_eq!(self.source, Source::Region);
        assert_eq!(self.input.read(cx).value().contains('\n'), wrapped);
        assert_eq!(self.restore_lines.is_some(), !wrapped);
        assert!(self.original.is_empty() && self.translation.is_empty() && !self.busy);
    }

    #[cfg(feature = "visual-tests")]
    pub(crate) fn preview_scan_result(
        &mut self,
        success: bool,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        assert!(self.services.preview);
        self.set_appearance(Appearance::Dark, w, cx);
        if success {
            self.original = self.input.read(cx).value().to_string();
            self.translation = "阅读让我们即使身在原地，也能去往别处。".into();
            self.open_reader();
        } else {
            self.reset();
            self.original.clear();
            self.input.update(cx, |s, cx| s.set_value("", w, cx));
            self.scanning = true;
            self.finish_scan(Err("没有识别到文字，请重新框选或手动输入"), w, cx);
            w.resize(size(px(336.), px(140.)));
        }
        cx.notify();
    }

    #[cfg(feature = "visual-tests")]
    pub(crate) fn sample_ocr(&mut self, streaming: bool, w: &mut Window, cx: &mut Context<Self>) {
        assert!(self.services.preview);
        if streaming {
            self.original = "statistics, electrical engineering".into();
            self.input
                .update(cx, |s, cx| s.set_value(self.original.clone(), w, cx));
            self.open_reader();
        }
        self.translation = "统计学，电气工程".into();
        self.busy = streaming;
        self.streaming = streaming;
        cx.notify();
    }

    #[cfg(feature = "visual-tests")]
    pub(crate) fn scan_geometry(&self, w: &Window) -> [f32; 4] {
        let desired = self.measured.get().measurement.map_or(0., |m| m.0 as f32);
        let footer = f32::from(self.reader.scroll.bounds().bottom()) + FOOT;
        let viewport = f32::from(w.viewport_size().height);
        #[cfg(windows)]
        let actual = {
            use raw_window_handle::{HasWindowHandle, RawWindowHandle};
            use windows_sys::Win32::{Foundation::RECT, UI::WindowsAndMessaging::GetClientRect};
            let RawWindowHandle::Win32(handle) =
                HasWindowHandle::window_handle(w).unwrap().as_raw()
            else {
                unreachable!()
            };
            let mut rect = RECT::default();
            // This borrowed HWND belongs only to the synthetic preview.
            assert_ne!(
                unsafe { GetClientRect(handle.hwnd.get() as _, &mut rect) },
                0
            );
            rect.bottom as f32 / w.scale_factor()
        };
        #[cfg(not(windows))]
        let actual = viewport;
        [desired, footer, viewport, actual]
    }

    pub(super) fn scan_button(&self, compact: bool, cx: &Context<Self>) -> Stateful<Div> {
        let c = palette(cx);
        let title = "框选识别";
        let hint = format!("{}　{}", title, self.config.shortcuts[1]);
        row()
            .id("scan-region")
            .gap_1()
            .px_2()
            .h(px(26.))
            .bg(rgb(c.tint))
            .rounded(px(8.))
            .cursor_pointer()
            .hover(move |s| s.bg(rgb(c.highlight)))
            .child(icon(Glyph::Scan, 15., c.accent))
            .when(!compact, |r| {
                r.child(small(cx, title).text_color(rgb(c.accent)))
            })
            .tooltip(move |w, cx| gpui_component::tooltip::Tooltip::new(hint.clone()).build(w, cx))
            .on_click(cx.listener(|p, _, _, _| p.send(Command::Region)))
    }

    pub(super) fn line_action(&self, cx: &Context<Self>) -> Stateful<Div> {
        let (glyph, label) = if self.restore_lines.is_some() {
            (Glyph::Retry, "恢复换行")
        } else {
            (Glyph::JoinLines, "合并换行")
        };
        action("scan-lines", glyph, label, cx, Self::toggle_lines)
    }
}
