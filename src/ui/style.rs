use super::*;
use std::time::Duration;

pub(super) const ACCENT: u32 = 0x1266da;
pub(super) const INK: u32 = 0x192230;
pub(super) const MUTED: u32 = 0x657181;
pub(super) const SOFT: u32 = 0xf3f5f8;
pub(super) const TINT: u32 = 0xe8f2ff;
pub(super) const LINE: u32 = 0xe5e9ee;
pub(super) const PAPER: u32 = 0xffffff;

pub(super) fn row() -> Div {
    div().flex().items_center().gap_2()
}
pub(super) fn column() -> Div {
    div().flex().flex_col().gap_3()
}
pub(super) fn small(s: impl Into<SharedString>) -> Div {
    div()
        .text_color(rgb(MUTED))
        .text_size(px(12.))
        .line_height(px(18.))
        .child(s.into())
}
pub(super) fn heading(text: &'static str) -> Div {
    div()
        .text_size(px(14.))
        .font_weight(FontWeight::SEMIBOLD)
        .child(text)
}
pub(super) fn rule() -> Div {
    div().h(px(1.)).flex_shrink_0().w_full().bg(rgb(LINE))
}

#[derive(Clone, Copy)]
pub(super) enum Glyph {
    Book,
    Search,
    Return,
    Settings,
    Close,
    Back,
    Speaker,
    Copy,
    Edit,
    Scan,
    Clipboard,
    Pointer,
    Spark,
    Keyboard,
    Library,
    Translate,
    Download,
    Right,
    Down,
    Globe,
    Trash,
}
pub(super) fn icon(g: Glyph, side: f32, color: u32) -> Svg {
    use Glyph::*;
    let d = match g {
        Library => "M3.5 4h4v16h-4zM7.5 6h4v14h-4zM13 5l3.5-1 4.5 15-3.5 1zM4 8h3",
        Translate => "M2 5h12M8 2v3M12 5c-1 6-5 10-10 12M5 9c1 3 3 5 6 6M12 21l5-13 5 13m-8-4h6",
        Download => "M12 3v12m-5-5 5 5 5-5M4 15v3a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2v-3",
        Right => "M9 5l7 7-7 7",
        Down => "M5 9l7 7 7-7",
        Trash => "M3 6h18M5 6l1 14h12l1-14M9 6V3h6v3m-5 4v6m4-6v6",
        Globe => "M21 12a9 9 0 1 1-18 0 9 9 0 1 1 18 0M3 12h18M12 3c5 5 5 13 0 18-5-5-5-13 0-18",
        Book => {
            "M12 6C9 3.8 5.5 3.5 2 4.5V19c3.5-1 7-.7 10 1.5 3-2.2 6.5-2.5 10-1.5V4.5C18.5 3.5 15 3.8 12 6Zm0 0v14.5M5.5 8c1 0 2.5.2 3.3.7M5.5 11.5c1 0 2.5.2 3.3.7"
        }
        Search => "M17.5 10a7.5 7.5 0 1 1-15 0 7.5 7.5 0 1 1 15 0M15.5 15.5 21 21",
        Return => "M20 5v7a2 2 0 0 1-2 2H4m5-5-5 5 5 5",
        Settings => {
            "M3 7h3m5 0h10M3 17h10m5 0h3M11 7a2.5 2.5 0 1 1-5 0 2.5 2.5 0 1 1 5 0M18 17a2.5 2.5 0 1 1-5 0 2.5 2.5 0 1 1 5 0"
        }
        Close => "M6 6l12 12M18 6 6 18",
        Back => "M14 5l-7 7 7 7",
        Speaker => "M3 9h4l5-4v14l-5-4H3ZM16 8a6 6 0 0 1 0 8M19 5a10 10 0 0 1 0 14",
        Copy => {
            "M9 8h10a2 2 0 0 1 2 2v9a2 2 0 0 1-2 2H9a2 2 0 0 1-2-2v-9a2 2 0 0 1 2-2ZM16 5a2 2 0 0 0-2-2H5a2 2 0 0 0-2 2v9a2 2 0 0 0 2 2"
        }
        Edit => "M4 16 16 4a2.8 2.8 0 0 1 4 4L8 20l-5 1Zm10-10 4 4",
        Scan => "M3 8V5q0-2 2-2h3m8 0h3q2 0 2 2v3m0 8v3q0 2-2 2h-3M8 21H5q-2 0-2-2v-3m1-4h16",
        Clipboard => {
            "M9 5H6a2 2 0 0 0-2 2v12a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2V7a2 2 0 0 0-2-2h-3M9 3h6v4H9ZM8 12h8m-8 4h5"
        }
        Pointer => "M4 3l16 8-7 2 5 6-2 2-5-6-4 6Z",
        Spark => "M10 4c1 6 2 8 8 9-6 1-7 3-8 9-1-6-2-8-8-9 6-1 7-3 8-9Zm9-2v6m-3-3h6",
        Keyboard => {
            "M4 5h16a2 2 0 0 1 2 2v10a2 2 0 0 1-2 2H4a2 2 0 0 1-2-2V7a2 2 0 0 1 2-2Zm2 4h.1m3.9 0h.1m3.9 0h.1m3.9 0h.1M6 12h.1m3.9 0h.1m3.9 0h.1m3.9 0h.1M9 15h6"
        }
    };
    let data = format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24" fill="none" stroke="black" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round"><path d="{d}"/></svg>"#
    );
    svg()
        .data(data.as_bytes())
        .size(px(side))
        .flex_shrink_0()
        .text_color(rgb(color))
}

pub(super) fn button(
    id: impl Into<ElementId>,
    text: impl Into<SharedString>,
    active: bool,
    cx: &Context<Panel>,
    action: impl Fn(&mut Panel, &mut Window, &mut Context<Panel>) + 'static,
) -> Stateful<Div> {
    row()
        .id(id)
        .cursor_pointer()
        .justify_center()
        .rounded(px(7.))
        .px_3()
        .h(px(30.))
        .text_size(px(13.))
        .whitespace_nowrap()
        .bg(rgb(if active { ACCENT } else { SOFT }))
        .text_color(rgb(if active { PAPER } else { 0x53576a }))
        .hover(move |s| s.bg(rgb(if active { 0x0759be } else { 0xe8eaf2 })))
        .child(text.into())
        .on_click(cx.listener(move |this, _, w, cx| {
            action(this, w, cx);
            cx.notify()
        }))
}
pub(super) fn tool(
    id: impl Into<ElementId>,
    g: Glyph,
    label: &'static str,
    cx: &Context<Panel>,
    action: impl Fn(&mut Panel, &mut Window, &mut Context<Panel>) + 'static,
) -> Stateful<Div> {
    let tip = match g {
        Glyph::Settings => "设置",
        Glyph::Library => "我的词典",
        Glyph::Close => "关闭",
        Glyph::Back => "返回",
        Glyph::Edit => "编辑原文",
        Glyph::Copy => "复制原文",
        _ => label,
    };
    row()
        .gap_1p5()
        .id(id)
        .when(label.is_empty(), |s| {
            s.tooltip(move |w, cx| gpui_component::tooltip::Tooltip::new(tip).build(w, cx))
        })
        .cursor_pointer()
        .justify_center()
        .rounded_md()
        .px_2()
        .h(px(30.))
        .text_size(px(12.))
        .text_color(rgb(0x405368))
        .hover(|s| s.bg(rgb(SOFT)).text_color(rgb(INK)))
        .child(icon(g, if label.is_empty() { 18. } else { 15. }, 0x536377))
        .when(!label.is_empty(), |s| s.child(label))
        .on_click(cx.listener(move |p, _, w, cx| {
            action(p, w, cx);
            cx.notify()
        }))
}
pub(super) fn keycaps(chord: &str) -> Div {
    row()
        .gap_1()
        .children(chord.split('+').filter(|s| !s.is_empty()).map(|k| {
            let name = match k {
                "Cmd" if cfg!(windows) => "Win",
                "Alt" if cfg!(target_os = "macos") => "Option",
                _ => k,
            };
            div()
                .flex()
                .justify_center()
                .items_center()
                .min_w(px(23.))
                .h(px(23.))
                .px_1p5()
                .rounded(px(5.))
                .bg(rgb(0xf8f9fb))
                .border_1()
                .border_color(rgb(0xe1e3eb))
                .text_color(rgb(0x565b70))
                .text_size(px(12.))
                .child(name.to_owned())
        }))
}
pub(super) fn appear(view: Div, id: impl Into<ElementId>, on: bool) -> AnyElement {
    if !on {
        return view.into_any_element();
    }
    view.with_animation(
        id,
        Animation::new(Duration::from_millis(175)).with_easing(ease_out_quint()),
        |v, t| v.relative().top(px((1. - t) * 5.)).opacity(0.35 + 0.65 * t),
    )
    .into_any_element()
}
pub(super) fn segment(
    id: &'static str,
    label: &'static str,
    selected: bool,
    cx: &Context<Panel>,
    action: impl Fn(&mut Panel, &mut Window, &mut Context<Panel>) + 'static,
) -> Stateful<Div> {
    row()
        .justify_center()
        .id(id)
        .cursor_pointer()
        .rounded(px(6.))
        .px_3()
        .h(px(27.))
        .text_size(px(13.))
        .whitespace_nowrap()
        .text_color(rgb(if selected { INK } else { MUTED }))
        .when(selected, |s| {
            s.bg(rgb(PAPER)).shadow_sm().font_weight(FontWeight::MEDIUM)
        })
        .hover(|s| s.text_color(rgb(ACCENT)))
        .child(label)
        .on_click(cx.listener(move |p, _, w, cx| action(p, w, cx)))
}
pub(super) fn brand() -> Div {
    row()
        .gap_2p5()
        .child(
            row()
                .justify_center()
                .size(px(30.))
                .rounded(px(9.))
                .bg(rgb(ACCENT))
                .child(icon(Glyph::Book, 21., PAPER)),
        )
        .child(
            div()
                .text_size(px(17.))
                .font_weight(FontWeight::SEMIBOLD)
                .child("轻词"),
        )
}
pub(super) fn surface() -> Div {
    column()
        .gap_0()
        .rounded(px(14.))
        .border_1()
        .border_color(rgb(LINE))
        .bg(rgb(PAPER))
        .p(px(6.))
}
pub(super) fn toggle(
    id: impl Into<ElementId>,
    on: bool,
    cx: &Context<Panel>,
    action: impl Fn(&mut Panel, &mut Context<Panel>) + 'static,
) -> Stateful<Div> {
    row()
        .id(id)
        .w(px(38.))
        .h(px(23.))
        .flex_shrink_0()
        .rounded_full()
        .p(px(2.))
        .cursor_pointer()
        .bg(rgb(if on { ACCENT } else { 0xc5cbd4 }))
        .when(on, |s| s.justify_end())
        .child(
            div()
                .size(px(19.))
                .rounded_full()
                .shadow_sm()
                .bg(rgb(PAPER)),
        )
        .on_click(cx.listener(move |p, _, _, cx| {
            action(p, cx);
            cx.notify()
        }))
}
pub(super) fn link(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    url: &'static str,
) -> Stateful<Div> {
    small(label)
        .id(id)
        .cursor_pointer()
        .text_color(rgb(ACCENT))
        .hover(|s| s.underline())
        .on_click(move |_, _, cx| cx.open_url(url))
}
