use super::*;
use gpui_component::{
    button::{Button, ButtonCustomVariant, ButtonVariants as _},
    popover::Popover,
};

/// Scoped to one service editor. The saved model remains editable even
/// when a server omits it or doesn't implement model discovery.
pub(super) struct ModelPicker {
    filter: Field,
    items: Vec<SharedString>,
    pub(super) open: bool,
    loading: bool,
    index: usize,
    scroll: UniformListScrollHandle,
}

impl ModelPicker {
    pub(super) fn new(
        w: &mut Window,
        cx: &mut Context<Panel>,
        subscriptions: &mut Vec<Subscription>,
    ) -> Self {
        let filter = field("", "搜索模型", false, w, cx);
        subscriptions.push(cx.subscribe(&filter, |p, _, event: &InputEvent, cx| {
            if matches!(event, InputEvent::Change) && p.model_menu_open() {
                p.editing().models.reset_cursor();
                cx.notify();
            }
        }));
        Self {
            filter,
            items: vec![],
            open: false,
            loading: false,
            index: 0,
            scroll: UniformListScrollHandle::new(),
        }
    }

    fn reset_cursor(&mut self) {
        self.index = 0;
        self.scroll.scroll_to_item(0, ScrollStrategy::Top);
    }

    fn filtered(&self, cx: &App) -> Vec<SharedString> {
        let query = value(&self.filter, cx).to_lowercase();
        self.items
            .iter()
            .filter(|s| query.is_empty() || s.to_lowercase().contains(&query))
            .cloned()
            .collect()
    }

    pub(super) fn button(&self, model: &Field, cx: &Context<Panel>) -> impl IntoElement + use<> {
        let c = palette(cx);
        let label = if self.loading {
            "获取中…"
        } else if self.items.is_empty() {
            "获取模型"
        } else {
            "选择模型"
        };
        let trigger = Button::new("get-models")
            .custom(
                ButtonCustomVariant::new(cx)
                    .foreground(rgb(c.accent).into())
                    .hover(rgb(c.highlight).into())
                    .active(rgb(c.highlight).into()),
            )
            .bg(rgb(c.tint))
            .rounded(px(9.))
            .h(px(38.))
            .px_3()
            .child(
                row()
                    .gap_1p5()
                    .text_size(px(13.))
                    .text_color(rgb(c.accent))
                    .child(icon(
                        if self.items.is_empty() {
                            Glyph::Download
                        } else {
                            Glyph::Down
                        },
                        15.,
                        c.accent,
                    ))
                    .child(label),
            );
        Popover::new("model-menu")
            .trigger(trigger)
            .open(self.open)
            .anchor(Anchor::TopRight)
            .track_focus(&self.filter.focus_handle(cx))
            .on_open_change(cx.listener(|p, open: &bool, w, cx| {
                if *open {
                    p.show_models(w, cx)
                } else {
                    p.close_models(cx)
                }
            }))
            .w(px(326.))
            .when(self.open, |v| v.child(self.list(model, cx)))
    }

    fn list(&self, model: &Field, cx: &Context<Panel>) -> Div {
        let c = palette(cx);
        let items = self.filtered(cx);
        let selected = value(model, cx);
        let active = self.index;
        let panel = cx.entity().downgrade();
        let rows = items.len();
        column()
            .gap_2()
            .child(
                row()
                    .child(
                        div()
                            .min_w_0()
                            .flex_1()
                            .child(Input::new(&self.filter).small().focus_bordered(false)),
                    )
                    .when(!self.loading, |v| {
                        v.child(action(
                            "refresh-models",
                            Glyph::Retry,
                            "重新获取",
                            cx,
                            Panel::fetch_models,
                        ))
                    }),
            )
            .child(if self.loading || rows == 0 {
                small(
                    cx,
                    if self.loading {
                        "正在获取模型…"
                    } else {
                        "没有匹配的模型"
                    },
                )
                .py_2()
                .into_any_element()
            } else {
                uniform_list("models", rows, move |range, _, _| {
                    range
                        .map(|index| {
                            let name = items[index].clone();
                            let current = name.as_ref() == selected;
                            let target = panel.clone();
                            let title = name.clone();
                            row()
                                .id(("model", index))
                                .w_full()
                                .h(px(30.))
                                .gap_1()
                                .rounded(px(6.))
                                .px_2()
                                .cursor_pointer()
                                .when(index == active, |v| v.bg(rgb(c.tint)))
                                .hover(move |v| v.bg(rgb(c.highlight)))
                                .child(
                                    div()
                                        .flex_1()
                                        .min_w_0()
                                        .text_size(px(13.))
                                        .whitespace_nowrap()
                                        .text_ellipsis()
                                        .overflow_hidden()
                                        .child(name.clone()),
                                )
                                .when(current, |v| v.child(icon(Glyph::Check, 15., c.accent)))
                                .tooltip(move |w, cx| {
                                    gpui_component::tooltip::Tooltip::new(title.clone())
                                        .build(w, cx)
                                })
                                .on_click(move |_, w, cx| {
                                    let _ = target.update(cx, |p, cx| p.choose_model(&name, w, cx));
                                })
                        })
                        .collect::<Vec<_>>()
                })
                .track_scroll(&self.scroll)
                .w_full()
                .h(px(30. * rows.min(5) as f32))
                .into_any_element()
            })
    }
}

impl Panel {
    pub(crate) fn model_menu_open(&self) -> bool {
        self.editor.as_ref().is_some_and(|e| e.models.open)
    }

    pub(in crate::ui) fn close_models(&mut self, cx: &mut Context<Self>) {
        if !self.model_menu_open() {
            return;
        }
        let picker = &mut self.editing().models;
        picker.open = false;
        if picker.loading {
            picker.loading = false;
            self.jobs.cancel();
        }
        cx.notify();
    }

    pub(super) fn invalidate_models(&mut self, cx: &mut Context<Self>) {
        self.close_models(cx);
        self.editing().models.items.clear();
    }

    fn show_models(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let picker = &mut self.editing().models;
        picker.filter.update(cx, |v, cx| v.set_value("", w, cx));
        picker.reset_cursor();
        if picker.items.is_empty() {
            self.fetch_models(w, cx);
        } else {
            picker.open = true;
            cx.notify();
        }
    }

    fn fetch_models(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let e = self.editing();
        if e.models.loading {
            return;
        }
        let profile = e.draft(cx);
        if profile.kind != Kind::Chat {
            return;
        }
        if let Some((field, msg)) = e
            .issues(cx)
            .into_iter()
            .find(|(f, _)| f == &e.url || f == &e.key)
        {
            field.update(cx, |v, cx| v.focus(w, cx));
            self.flash(msg, cx);
            return;
        }
        let key = value(&e.key, cx);
        e.models.loading = true;
        e.models.open = true;
        self.stop_request();
        self.notice.clear();
        cx.notify();
        let (id, cancel) = self.jobs.begin();
        if self.services.preview {
            let models = [
                "deepseek-chat",
                "deepseek-reasoner",
                "local/translate-small",
            ]
            .map(String::from);
            self.models_received(id, Ok(models.into()), cx);
            return;
        }
        let runtime = match self.services.runtime() {
            Ok(runtime) => runtime,
            Err(e) => {
                self.models_received(id, Err(e), cx);
                return;
            }
        };
        let tx = self.updates.clone();
        runtime.spawn(async move {
            let result = light_dict::http::list_models(&profile, &key, &Vault, cancel).await;
            let _ = tx.send(Update::Models(id, result)).await;
        });
    }

    pub(in crate::ui) fn models_received(
        &mut self,
        id: u64,
        result: Result<Vec<String>>,
        cx: &mut Context<Self>,
    ) {
        if !self.jobs.current(id) || !self.model_menu_open() {
            return;
        }
        self.jobs.cancel();
        let picker = &mut self.editing().models;
        picker.loading = false;
        match result {
            Ok(items) => {
                picker.items = items.into_iter().map(SharedString::from).collect();
                picker.reset_cursor();
            }
            Err(msg) => {
                picker.open = false;
                self.flash(msg, cx);
            }
        }
        cx.notify();
    }

    #[cfg(feature = "visual-tests")]
    pub(crate) fn preview_filter(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let picker = &self.editing().models;
        assert!(picker.open);
        picker
            .filter
            .update(cx, |v, cx| v.replace_text_in_range(None, "CHAT", w, cx));
        assert_eq!(picker.filtered(cx).len(), 1);
    }

    fn choose_model(&mut self, name: &SharedString, w: &mut Window, cx: &mut Context<Self>) {
        self.reset_test();
        let e = self.editing();
        e.extra.update(cx, |v, cx| v.set_value(name.clone(), w, cx));
        w.focus(&e.focus, cx);
        self.close_models(cx);
    }

    pub(in crate::ui) fn model_key(
        &mut self,
        event: &KeyDownEvent,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        if !self.model_menu_open() {
            return false;
        }
        let picker = &mut self.editing().models;
        if picker.filter.read(cx).is_composing() {
            return false;
        }
        let key = event.keystroke.key.as_str();
        match key {
            "escape" => self.close_models(cx),
            "up" | "down" if !picker.loading => {
                let last = picker.filtered(cx).len().saturating_sub(1);
                picker.index = if key == "up" {
                    picker.index.saturating_sub(1)
                } else {
                    (picker.index + 1).min(last)
                };
                picker
                    .scroll
                    .scroll_to_item(picker.index, ScrollStrategy::Center);
                cx.notify();
            }
            "enter" if !picker.loading => {
                if let Some(name) = picker.filtered(cx).get(picker.index) {
                    self.choose_model(name, w, cx);
                }
            }
            _ => return false,
        }
        true
    }
}
