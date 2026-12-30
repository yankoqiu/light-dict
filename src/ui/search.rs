use super::*;
use gpui_component::{
    Sizable as _,
    button::{Button, ButtonCustomVariant, ButtonVariants as _},
    menu::{DropdownMenu as _, PopupMenuItem},
};

impl Panel {
    pub(super) fn lookup_suggestion(&mut self, text: &str, w: &mut Window, cx: &mut Context<Self>) {
        self.input.update(cx, |v, cx| {
            v.set_value(text, w, cx);
            v.focus(w, cx)
        });
        self.search_text(text.into());
        cx.notify()
    }

    fn choose_direction(
        &mut self,
        direction: Option<Direction>,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.direction == direction {
            return;
        }
        self.direction = direction;
        // A direction change is an edit. Network requests still require submission.
        if self.reader.active {
            self.reset();
            self.original.clear();
            self.input.update(cx, |s, cx| s.focus(w, cx));
        }
        cx.notify()
    }
    fn pin_action(&self, cx: &Context<Self>) -> Stateful<Div> {
        let c = palette(cx);
        let floating = self.floating;
        row()
            .id("pin")
            .size(px(28.))
            .justify_center()
            .flex_shrink_0()
            .rounded_lg()
            .cursor_pointer()
            .hover(move |s| s.bg(rgb(c.tint)))
            .child(icon(
                Glyph::Pin,
                17.,
                if floating { c.accent } else { c.muted },
            ))
            .tooltip(move |w, cx| {
                gpui_component::tooltip::Tooltip::new(if floating {
                    "取消置顶"
                } else {
                    "窗口置顶"
                })
                .build(w, cx)
            })
            .on_click(cx.listener(|p, _, w, cx| {
                p.floating = !p.floating;
                p.apply_floating(w, cx);
                cx.notify()
            }))
    }

    pub(super) fn editor_field(&self, cx: &App) -> Div {
        let c = palette(cx);
        // The submit-on-enter action propagates after it emits PressEnter.
        // Consume it here so the platform cannot insert a second, literal newline.
        div()
            .w_full()
            .on_action(|_: &gpui_component::input::Enter, w, cx| {
                w.prevent_default();
                cx.stop_propagation();
            })
            .child(
                Textarea::new(&self.input)
                    .with_size(gpui_component::Size::Small)
                    .appearance(false)
                    .bordered(false)
                    .text_size(px(15.))
                    .line_height(px(23.))
                    .text_color(rgb(c.text)),
            )
    }

    #[cfg(feature = "visual-tests")]
    pub(crate) fn check_direction(&self, w: &Window, cx: &App) {
        assert!(!self.direction_open);
        assert_eq!(self.direction, Some(Direction::EnZh));
        self.check_draft(cx);
        assert!(
            self.input.focus_handle(cx).is_focused(w),
            "direction selection returns focus to the original"
        );
    }

    fn direction_button(&self, cx: &Context<Self>) -> impl IntoElement + use<> {
        let c = palette(cx);
        let current = self.direction;
        let label = match current {
            None => "自动",
            Some(Direction::EnZh) => "英 → 中",
            Some(Direction::ZhEn) => "中 → 英",
        };
        let panel = cx.entity().downgrade();
        let listener = panel.clone();
        let style = ButtonCustomVariant::new(cx)
            .foreground(rgb(c.accent).into())
            .hover(rgb(c.highlight).into())
            .active(rgb(c.highlight).into());
        Button::new("direction")
            .custom(style)
            .small()
            .compact()
            .rounded_full()
            .bg(rgb(c.tint))
            .child(
                row()
                    .gap_1()
                    .px_2()
                    .h(px(24.))
                    .font_weight(FontWeight::MEDIUM)
                    .text_size(px(12.))
                    .text_color(rgb(c.accent))
                    .child(label)
                    .child(icon(Glyph::Down, 11., c.accent)),
            )
            .dropdown_menu_with_anchor(Anchor::TopRight, move |mut menu, _, _| {
                menu = menu.min_w(px(110.)).max_w(px(126.));
                for (direction, name) in [
                    (None, "自动检测"),
                    (Some(Direction::EnZh), "英 → 中"),
                    (Some(Direction::ZhEn), "中 → 英"),
                ] {
                    let weak = panel.clone();
                    menu = menu.item(
                        PopupMenuItem::element(move |_, _| {
                            row()
                                .h(px(24.))
                                .w_full()
                                .justify_between()
                                .text_size(px(12.))
                                .text_color(rgb(if current == direction {
                                    c.accent
                                } else {
                                    c.text
                                }))
                                .child(name)
                                .when(current == direction, |v| {
                                    v.child(icon(Glyph::Check, 14., c.accent))
                                })
                        })
                        .accessibility_label(name)
                        .on_click(move |_, w, cx| {
                            let _ = weak.update(cx, |p, cx| p.choose_direction(direction, w, cx));
                        }),
                    );
                }
                menu
            })
            .on_open_change(move |open, _, cx| {
                let _ = listener.update(cx, |p, _| p.direction_open = *open);
            })
    }

    pub(super) fn query_header(&self, cx: &Context<Self>) -> Div {
        let c = palette(cx);
        let blank = div()
            .h_full()
            .min_w_0()
            .flex_1()
            .cursor(CursorStyle::OpenHand)
            .window_control_area(WindowControlArea::Drag)
            .on_mouse_down(MouseButton::Left, |_, w, _| w.start_window_move());
        let library = row()
            .id("query-library")
            .size(px(28.))
            .justify_center()
            .cursor_pointer()
            .rounded_lg()
            .hover(move |s| s.bg(rgb(c.tint)))
            .child(logo(19.))
            .tooltip(|w, cx| gpui_component::tooltip::Tooltip::new("我的词典").build(w, cx))
            .on_click(cx.listener(|p, _, w, cx| p.show_library(w, cx)));
        // Center the visual grip on the window. Only the free space between
        // the buttons is a native caption hit target.
        let grip = div()
            .absolute()
            .inset_0()
            .flex()
            .items_center()
            .justify_center()
            .opacity(0.)
            .group_hover("query-title", |s| s.opacity(1.))
            .child(icon(Glyph::Grip, 18., c.faint));
        row()
            .relative()
            .group("query-title")
            .h(px(HEAD - 8.))
            .mt(px(6.))
            .mb(px(2.))
            .mx(px(6.))
            .px(px(6.))
            .flex_shrink_0()
            .gap_0()
            .rounded(px(10.))
            .hover(move |s| s.bg(rgb(c.wash)))
            .child(grip)
            .child(library)
            .child(blank)
            .child(
                row()
                    .gap_1()
                    .flex_shrink_0()
                    .child(self.direction_button(cx))
                    .child(action(
                        "prefs",
                        Glyph::Settings,
                        "设置",
                        cx,
                        Panel::show_settings,
                    ))
                    .child(action(
                        "copy-source",
                        Glyph::Copy,
                        "复制原文",
                        cx,
                        |p, _, cx| {
                            let value = p.input.read(cx).value();
                            if !value.is_empty() {
                                p.copy(value.to_string(), cx)
                            }
                        },
                    ))
                    .child(self.pin_action(cx)),
            )
    }
    pub(super) fn escape_key(&self, label: &'static str, cx: &Context<Self>) -> Stateful<Div> {
        let c = palette(cx);
        row()
            .id("exit")
            .flex_shrink_0()
            .h(px(28.))
            .gap_1p5()
            .cursor_pointer()
            .rounded_lg()
            .px_1()
            .hover(move |s| s.bg(rgb(c.soft)))
            .child(small(cx, label).text_color(rgb(c.muted)))
            .child(
                small(cx, "Esc")
                    .text_size(px(11.))
                    .px_1p5()
                    .rounded(px(4.))
                    .bg(rgb(c.tint))
                    .text_color(rgb(c.accent)),
            )
            .on_click(cx.listener(|p, _, w, cx| p.escape(w, cx)))
    }

    pub(super) fn footer_row(&self) -> Div {
        row()
            .gap_1()
            .h(px(FOOT))
            .flex_shrink_0()
            .px(px(14.))
            .pb_2p5()
    }
}
