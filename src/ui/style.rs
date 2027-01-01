use super::*;

pub(super) fn row() -> Div {
    div().flex().items_center().gap_2()
}
pub(super) fn column() -> Div {
    div().flex().flex_col().gap_3()
}
pub(super) fn small(cx: &App, s: impl Into<SharedString>) -> Div {
    let c = palette(cx);
    div()
        .text_color(rgb(c.muted))
        .text_size(px(12.))
        .line_height(px(18.))
        .child(s.into())
}
pub(super) fn heading(text: impl Into<SharedString>) -> Div {
    div()
        .text_size(px(14.))
        .font_weight(FontWeight::SEMIBOLD)
        .child(text.into())
}
pub(super) fn rule(cx: &App) -> Div {
    let c = palette(cx);
    div().h(px(1.)).flex_shrink_0().w_full().bg(rgb(c.line))
}

#[derive(Clone, Copy)]
pub(super) enum Glyph {
    Book,
    Retry,
    Search,
    Power,
    Appearance,
    Palette,
    Settings,
    Close,
    Back,
    Speaker,
    Stop,
    Copy,
    Grip,
    Scan,
    JoinLines,
    Selection,
    Info,
    Clipboard,
    Check,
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
        Retry => "M4 10a8.25 8.25 0 1 1 1.3 7M4 4v6h6",
        Search => "M17.5 10a7.5 7.5 0 1 1-15 0 7.5 7.5 0 1 1 15 0M15.5 15.5 21 21",
        Power => "M12 2v10M6.5 5.5a8.5 8.5 0 1 0 11 0",
        Appearance => {
            "M21 12a9 9 0 1 1-18 0 9 9 0 1 1 18 0ZM12 3v18m0-15 4 1m-4 2 6 1m-6 2 6 1m-6 2 5 1m-5 2 2 .5"
        }
        Palette => {
            "M12 3a9 9 0 1 0 0 18c2.5 0 1-2.6 1-3.8 0-1.5 1-2.2 2.5-2.2H17a4 4 0 0 0 4-4c0-4.5-4.5-8-9-8ZM7 12h.5m1.5-4h.5m4-1h.5m2 3h.5"
        }
        Settings => {
            "M3 7h3m5 0h10M3 17h10m5 0h3M11 7a2.5 2.5 0 1 1-5 0 2.5 2.5 0 1 1 5 0M18 17a2.5 2.5 0 1 1-5 0 2.5 2.5 0 1 1 5 0"
        }
        Close => "M6 6l12 12M18 6 6 18",
        Back => "M14 5l-7 7 7 7",
        Speaker => "M3 9h4l5-4v14l-5-4H3ZM16 8a6 6 0 0 1 0 8M19 5a10 10 0 0 1 0 14",
        Stop => "M7 5h10a2 2 0 0 1 2 2v10a2 2 0 0 1-2 2H7a2 2 0 0 1-2-2V7a2 2 0 0 1 2-2Z",
        Copy => {
            "M9 8h10a2 2 0 0 1 2 2v9a2 2 0 0 1-2 2H9a2 2 0 0 1-2-2v-9a2 2 0 0 1 2-2ZM16 5a2 2 0 0 0-2-2H5a2 2 0 0 0-2 2v9a2 2 0 0 0 2 2"
        }
        Grip => "M6 9h.35m5.65 0h.35m5.65 0h.35M6 15h.35m5.65 0h.35m5.65 0h.35",
        Info => "M21 12a9 9 0 1 1-18 0 9 9 0 1 1 18 0M12 11v5m0-9v.2",
        Selection => "M9 4h6M9 20h6M12 4v16M8 7H4v10h4m8-10h4v10h-4",
        JoinLines => "M3 5h18M3 12h10M3 19h6m12-9v5a4 4 0 0 1-4 4h-4m3-3-3 3 3 3",
        Scan => "M3 8V5q0-2 2-2h3m8 0h3q2 0 2 2v3m0 8v3q0 2-2 2h-3M8 21H5q-2 0-2-2v-3m1-4h16",
        Clipboard => {
            "M9 5H6a2 2 0 0 0-2 2v12a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2V7a2 2 0 0 0-2-2h-3M9 3h6v4H9ZM8 12h8m-8 4h5"
        }
        Check => "M4 12l5 5L20 6",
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
    let c = palette(cx);
    row()
        .id(id)
        .cursor_pointer()
        .justify_center()
        .rounded(px(7.))
        .px_3()
        .h(px(30.))
        .text_size(px(13.))
        .whitespace_nowrap()
        .bg(rgb(if active { c.button } else { c.soft }))
        .text_color(rgb(if active { 0xffffff } else { c.text }))
        .hover(move |s| s.bg(rgb(if active { c.pressed } else { c.hover })))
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
    let c = palette(cx);
    let tip = match g {
        Glyph::Settings => "设置",
        Glyph::Library => "我的词典",
        Glyph::Close => "关闭",
        Glyph::Back => "返回",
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
        .text_color(rgb(c.text))
        .hover(move |s| s.bg(rgb(c.soft)).text_color(rgb(c.ink)))
        .child(icon(g, if label.is_empty() { 18. } else { 15. }, c.icon))
        .when(!label.is_empty(), |s| s.child(label))
        .on_click(cx.listener(move |p, _, w, cx| {
            action(p, w, cx);
            cx.notify()
        }))
}
pub(super) fn keycaps(cx: &App, chord: &str) -> Div {
    let c = palette(cx);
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
                .bg(rgb(c.soft))
                .border_1()
                .border_color(rgb(c.line))
                .text_color(rgb(c.text))
                .text_size(px(12.))
                .child(name.to_owned())
        }))
}
pub(super) fn appear(view: Div, id: impl Into<ElementId>, on: bool) -> AnyElement {
    motion::enter(view, id, on, point(0., 3.))
}
pub(super) fn logo(height: f32) -> impl IntoElement {
    static WING: std::sync::LazyLock<Arc<Image>> = std::sync::LazyLock::new(|| {
        Arc::new(Image::from_bytes(
            ImageFormat::Png,
            include_bytes!("../../assets/wing.png").to_vec(),
        ))
    });
    img(WING.clone())
        .w(px(height * 0.87))
        .h(px(height))
        .flex_shrink_0()
}

pub(super) fn brand() -> Div {
    row().gap_2p5().child(logo(27.)).child(
        div()
            .text_size(px(17.))
            .font_weight(FontWeight::SEMIBOLD)
            .child("轻词"),
    )
}
pub(super) fn well(cx: &App) -> Div {
    let c = palette(cx);
    column()
        .gap_0()
        .rounded(px(14.))
        .border_1()
        .border_color(rgb(c.line))
        .bg(rgb(c.paper))
        .p(px(6.))
}
pub(super) fn toggle(
    id: impl Into<ElementId>,
    on: bool,
    enabled: bool,
    cx: &Context<Panel>,
    action: impl Fn(&mut Panel, &mut Context<Panel>) + 'static,
) -> Stateful<Div> {
    let c = palette(cx);
    row()
        .id(id)
        .w(px(38.))
        .h(px(23.))
        .flex_shrink_0()
        .rounded_full()
        .cursor_pointer()
        .child(motion::glide(
            div().size_full().relative().rounded_full(),
            "switch-track",
            if on { 15. } else { 0. },
            enabled,
            move |track, x| {
                let shade = (x / 15.).clamp(0., 1.) * 100.;
                track
                    .bg(rgb(theme::mix(c.track, c.button, shade.round() as u32)))
                    .child(
                        div()
                            .absolute()
                            .top(px(2.))
                            .left(px(2. + x))
                            .size(px(19.))
                            .rounded_full()
                            .shadow_sm()
                            .bg(rgb(0xffffff)),
                    )
            },
        ))
        .on_click(cx.listener(move |p, _, _, cx| {
            action(p, cx);
            cx.notify()
        }))
}
pub(super) fn link(
    cx: &App,
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    url: &'static str,
) -> Stateful<Div> {
    let c = palette(cx);
    small(cx, label)
        .id(id)
        .cursor_pointer()
        .text_color(rgb(c.accent))
        .hover(|s| s.underline())
        .on_click(move |_, _, cx| cx.open_url(url))
}
pub(super) fn action(
    id: impl Into<ElementId>,
    glyph: Glyph,
    hint: &'static str,
    cx: &Context<Panel>,
    run: impl Fn(&mut Panel, &mut Window, &mut Context<Panel>) + 'static,
) -> Stateful<Div> {
    let c = palette(cx);
    row()
        .id(id)
        .justify_center()
        .size(px(28.))
        .flex_shrink_0()
        .cursor_pointer()
        .rounded(px(8.))
        .tooltip(move |w, cx| gpui_component::tooltip::Tooltip::new(hint).build(w, cx))
        .hover(move |s| s.bg(rgb(c.tint)))
        .child(icon(glyph, 17., c.icon))
        .on_click(cx.listener(move |p, _, w, cx| {
            run(p, w, cx);
            cx.notify()
        }))
}
