mod card;
mod results;
mod search;
mod settings;
mod shelf;
mod style;
#[derive(Clone, Copy, PartialEq, Eq)]
enum Page {
    General,
    Services,
    Library,
}
fn expand(w: &mut Window, target: Size<Pixels>) {
    #[cfg(windows)]
    let target = native::fit_expansion(w, target);
    w.resize(target);
}
pub(crate) fn preferences_size() -> Size<Pixels> {
    size(px(734.), px(548.))
}
use crate::app::{Command, Launch, Services};
use async_channel::Sender;
use gpui::AnimationExt as _;
use gpui::{prelude::*, *};
use gpui_component::{
    input::{InputEvent, InputState, Textarea, TextareaState},
    label::Label,
};
use light_dict::{
    Result,
    budget::Ledger,
    credentials::Vault,
    dictionary::Entry,
    platform::native,
    query::{self, Route},
    settings::Settings,
    speech::Accent,
    translator::{Action, Direction, Jobs, Request, Source},
};
use settings::Editor;
use std::sync::Arc;
use style::*;

pub(crate) fn search_size(results: bool) -> Size<Pixels> {
    size(px(560.), px(if results { 420. } else { 244. }))
}
enum Update {
    Lookup(u64, Result<Route>),
    Delta(u64, String),
    Finish(u64, Action, Result<String>),
    Voices(Vec<Accent>),
    Alert(&'static str),
}
pub struct Panel {
    tx: Sender<Command>,
    updates: Sender<Update>,
    services: Arc<Services>,
    jobs: Jobs,
    pub(crate) config: Settings,
    editor: Option<Editor>,
    return_size: Option<Size<Pixels>>,
    source: Source,
    input: Entity<TextareaState>,
    context: Entity<InputState>,
    original: String,
    pub(crate) entries: Vec<Entry>,
    direction: Option<Direction>,
    notice: String,
    voices: Vec<Accent>,
    translation: String,
    analysis: String,
    focus: Option<String>,
    busy: bool,
    streaming: bool,
    page: Page,
    browser: Option<shelf::Browser>,
    transition: usize,
}
impl Panel {
    pub fn new(
        launch: Launch,
        tx: Sender<Command>,
        services: Arc<Services>,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let (updates, rx) = async_channel::bounded(64);
        let input = cx.new(|cx| {
            TextareaState::new(w, cx)
                .auto_grow(1, 5)
                .submit_on_enter(true)
                .placeholder("输入单词、短语或句子")
                .default_value(launch.text.clone())
        });
        let context =
            cx.new(|cx| InputState::new(w, cx).placeholder("请填写并核对含目标词的一句话"));

        let settings = if services.preview {
            Ok(Settings::default())
        } else {
            light_dict::data_dir().and_then(|d| Settings::load(&d))
        };
        let mut notice = launch.notice;
        if let Err(e) = settings {
            notice = e.into()
        }
        let config = settings.unwrap_or_default();
        let editor = launch.settings.then(|| Editor::new(&config, w, cx));
        cx.subscribe_in(&input, w, |this, field, event: &InputEvent, w, cx| {
            match event {
                InputEvent::PressEnter { shift: false, .. } if !field.read(cx).is_composing() => {
                    this.search_text(field.read(cx).value().to_string(), w)
                }
                InputEvent::Change if field.read(cx).value().as_ref() != this.original => {
                    this.reset();
                    this.original.clear();
                }
                _ => return,
            }
            cx.notify();
        })
        .detach();
        if launch.point.is_none() {
            cx.observe_window_activation(w, |this, w, cx| {
                if w.is_window_active() {
                    return;
                }
                if let Some(ed) = &this.editor {
                    ed.protect_key(w, cx);
                    this.cancel_recording(cx);
                } else {
                    this.jobs.cancel();
                    w.remove_window()
                }
            })
            .detach();
            if let Some(ed) = &editor {
                w.focus(&ed.focus, cx);
            } else {
                input.update(cx, |v, cx| v.focus(w, cx));
            }
        }
        cx.spawn_in(w, async move |weak, cx| {
            while let Ok(msg) = rx.recv().await {
                if cx
                    .update(|_, cx| {
                        weak.update(cx, |this, cx| {
                            this.receive(msg);
                            cx.notify()
                        })
                    })
                    .is_err()
                {
                    break;
                }
            }
        })
        .detach();
        let mut this = Self {
            tx,
            updates,
            services,
            jobs: Jobs::default(),
            config,
            editor,
            return_size: None,
            source: launch.source,
            input,
            context,
            original: String::new(),
            entries: vec![],
            direction: None,
            notice,
            voices: vec![],
            translation: String::new(),
            analysis: String::new(),
            focus: None,
            busy: false,
            streaming: false,
            page: if launch.library {
                Page::Library
            } else {
                Page::General
            },
            browser: None,
            transition: 0,
        };
        if launch.library {
            this.watch_download(cx);
        }
        if !launch.text.is_empty() {
            let notice = std::mem::take(&mut this.notice);
            this.submit(launch.text, launch.source);
            if !notice.is_empty() {
                this.notice = notice;
            }
            this.focus = launch.context;
        }
        this
    }
    pub(crate) fn show_settings(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if self.source == Source::Pick {
            self.send(Command::Settings);
            return;
        }
        self.stop_request();
        self.notice.clear();
        let current = w.viewport_size();
        self.page = Page::General;
        self.return_size = Some(current);
        if current.height < preferences_size().height || current.width < preferences_size().width {
            expand(
                w,
                size(
                    current.width.max(preferences_size().width),
                    current.height.max(preferences_size().height),
                ),
            );
        }
        let e = Editor::new(&self.config, w, cx);
        w.focus(&e.focus, cx);
        self.editor = Some(e);
        cx.notify();
    }
    pub(crate) fn back_to_search(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        self.stop_request();
        self.editor = None;
        self.browser = None;
        self.page = Page::General;
        self.notice.clear();
        // Refresh offline hits only. Changing dictionaries must never submit a translation.
        if !self.original.is_empty()
            && self.translation.is_empty()
            && self.analysis.is_empty()
            && let Ok(route) = self.services.lookup(&self.original, self.source)
        {
            match route {
                Route::Found(entries) => self.entries = entries,
                _ if !self.entries.is_empty() => {
                    self.entries.clear();
                    self.notice = "已启用的词典中没有这个词".into()
                }
                _ => {}
            }
        }
        let previous = self
            .return_size
            .take()
            .unwrap_or_else(|| search_size(false));
        if previous != w.viewport_size() {
            w.resize(previous);
        }
        self.input.update(cx, |v, cx| v.focus(w, cx));
        cx.notify();
    }
    fn stop_request(&mut self) {
        self.jobs.cancel();
        self.busy = false;
        if self.streaming {
            self.translation.clear();
        }
        self.streaming = false;
    }
    fn reset(&mut self) {
        self.stop_request();
        self.entries.clear();
        self.translation.clear();
        self.analysis.clear();
        self.focus = None;
        self.notice.clear();
    }
    fn search_text(&mut self, text: String, w: &mut Window) {
        if w.viewport_size().height <= search_size(false).height + px(8.) && !text.trim().is_empty()
        {
            expand(w, size(w.viewport_size().width, search_size(true).height));
        }
        self.submit(text, Source::Input);
    }
    fn submit(&mut self, text: String, source: Source) {
        self.transition += 1;
        self.reset();
        self.original = text.clone();
        if let Err(e) = query::check_text(&text) {
            self.notice = e.into();
            return;
        }
        let (id, _) = self.jobs.begin();
        self.busy = true;
        let services = self.services.clone();
        let tx = self.updates.clone();
        std::thread::spawn(move || {
            let result = services.lookup(&text, source);
            let voice = matches!(result, Ok(Route::Found(_)));
            let _ = tx.send_blocking(Update::Lookup(id, result));
            if voice {
                let _ = tx.send_blocking(Update::Voices(native::voices()));
            }
        });
    }
    fn receive(&mut self, msg: Update) {
        match msg {
            Update::Voices(v) => self.voices = v,
            Update::Alert(e) => self.notice = e.into(),
            Update::Lookup(id, result) if self.jobs.current(id) => {
                self.jobs.cancel();
                self.busy = false;
                match result {
                    Err(e) => self.notice = e.into(),
                    Ok(Route::Found(entries)) => self.entries = entries,
                    Ok(Route::Manual) => {
                        self.notice = "本地未收录，可修改原文或手动选择翻译。".into()
                    }
                    Ok(Route::Translate(_)) => self.request(Action::Translate),
                }
            }
            Update::Delta(id, part) if self.jobs.current(id) => self.translation += &part,
            Update::Finish(id, action, r) if self.jobs.current(id) => {
                self.streaming = false;
                self.busy = false;
                self.jobs.cancel();
                match r {
                    Ok(_) if self.editor.is_some() => self.notice = "连接成功".into(),
                    Ok(text) if action == Action::Translate => self.translation = text,
                    Ok(text) => self.analysis = text,
                    Err(e) => {
                        if action == Action::Translate {
                            self.translation.clear()
                        }
                        self.notice = e.into()
                    }
                }
            }
            _ => {}
        }
    }
    fn request(&mut self, action: Action) {
        if self.streaming {
            self.translation.clear();
            self.streaming = false;
        }
        self.jobs.cancel();
        self.busy = false;
        match self.config.selected(action) {
            Ok(profile) => {
                let mut r = Request::translation(
                    self.original.clone(),
                    self.direction
                        .unwrap_or_else(|| query::direction(&self.original)),
                );
                r.action = action;
                self.start(profile.clone(), r);
            }
            Err(e) => self.notice = e.into(),
        }
    }
    fn start(&mut self, p: light_dict::settings::Profile, r: Request) {
        self.notice.clear();
        if self.streaming {
            self.translation.clear();
        }
        self.jobs.cancel();
        self.busy = false;
        let action = r.action;
        self.streaming = action == Action::Translate && p.stream;
        if action == Action::Translate {
            self.translation.clear();
            self.analysis.clear();
        }
        let Ok(runtime) = self.services.runtime() else {
            self.notice = "无法启动翻译任务".into();
            return;
        };
        let (id, cancel) = self.jobs.begin();
        self.busy = true;
        let tx = self.updates.clone();
        runtime.spawn(async move {
            let result = match light_dict::data_dir() {
                Ok(dir) => {
                    light_dict::http::execute(&p, &r, &Vault, &Ledger::new(&dir), cancel, |s| {
                        let _ = tx.try_send(Update::Delta(id, s));
                    })
                    .await
                }
                Err(e) => Err(e),
            };
            let _ = tx.send(Update::Finish(id, action, result)).await;
        });
    }
    fn send(&self, cmd: Command) {
        let _ = self.tx.try_send(cmd);
    }
    fn copy(&mut self, text: String, cx: &mut App) {
        cx.write_to_clipboard(ClipboardItem::new_string(text));
        self.notice = "已复制".into();
    }
}
impl Panel {
    fn navigate(&mut self, page: Page, w: &mut Window, cx: &mut Context<Self>) {
        self.cancel_recording(cx);
        self.notice.clear();
        if self.page != page {
            self.stop_request();
        }
        self.page = page;
        if let Some(ed) = &self.editor {
            ed.protect_key(w, cx);
            w.focus(&ed.focus, cx);
        }
        if page == Page::Library {
            self.watch_download(cx);
        }
        cx.notify();
    }
    fn go_up(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        self.notice.clear();
        if self.page == Page::Library && self.browser.take().is_some() {
            if let Some(ed) = &self.editor {
                w.focus(&ed.focus, cx);
            }
        } else if self.page == Page::Services && self.editor.as_ref().is_some_and(|e| e.form_open) {
            self.stop_request();
            let ed = Editor::new(&self.config, w, cx);
            w.focus(&ed.focus, cx);
            self.editor = Some(ed);
        } else if self.return_size.is_some() {
            self.back_to_search(w, cx)
        } else {
            self.send(Command::Close)
        }
        cx.notify();
    }
    fn preferences(&self, e: &Editor, narrow: bool, cx: &Context<Self>) -> Div {
        let sidebar = column()
            .w(px(if narrow { 60. } else { 166. }))
            .h_full()
            .flex_shrink_0()
            .gap_1()
            .bg(rgb(0xf3f5f8))
            .px_3()
            .py_5()
            .child(
                row()
                    .h(px(34.))
                    .px_1()
                    .mb_5()
                    .on_mouse_down(MouseButton::Left, |_, w, _| w.start_window_move())
                    .when(!narrow, |v| v.child(brand()))
                    .when(narrow, |v| v.child(icon(Glyph::Book, 23., ACCENT))),
            )
            .children(
                [
                    (None, Glyph::Search, "查词"),
                    (Some(Page::Library), Glyph::Library, "我的词典"),
                    (Some(Page::General), Glyph::Settings, "常规设置"),
                    (Some(Page::Services), Glyph::Translate, "翻译服务"),
                ]
                .map(|(dest, g, label)| {
                    let selected = dest == Some(self.page);
                    let color = if selected { ACCENT } else { 0x415267 };
                    row()
                        .id(label)
                        .cursor_pointer()
                        .gap_3()
                        .rounded(px(9.))
                        .px(px(if narrow { 8. } else { 12. }))
                        .h(px(40.))
                        .text_color(rgb(color))
                        .when(selected, |s| {
                            s.bg(rgb(0xdfeaff)).font_weight(FontWeight::SEMIBOLD)
                        })
                        .when(!selected, |s| s.hover(|v| v.bg(rgb(0xe7ebf1))))
                        .child(icon(g, 19., color))
                        .when(!narrow, |s| s.child(label))
                        .when(narrow, |v| {
                            v.tooltip(move |w, cx| {
                                gpui_component::tooltip::Tooltip::new(label).build(w, cx)
                            })
                        })
                        .on_click(cx.listener(move |p, _, w, cx| {
                            if let Some(page) = dest {
                                p.navigate(page, w, cx)
                            } else {
                                p.back_to_search(w, cx)
                            }
                        }))
                }),
            )
            .child(
                div()
                    .flex_1()
                    .on_mouse_down(MouseButton::Left, |_, w, _| w.start_window_move()),
            );
        let (title, subview, content, id) = match self.page {
            Page::General => (
                "常规设置",
                false,
                e.general(&self.config, cx),
                "general-page",
            ),
            Page::Services if e.form_open => (
                e.form_title(),
                true,
                e.render_form(&self.config, cx),
                "form-page",
            ),
            Page::Services => (
                "翻译服务",
                false,
                e.providers(&self.config, cx),
                "providers-page",
            ),
            Page::Library => (
                self.library_title(),
                self.browser.is_some(),
                self.shelf(cx),
                if self.browser.is_some() {
                    "browse-page"
                } else {
                    "library-page"
                },
            ),
        };
        let header = row()
            .h(px(64.))
            .flex_shrink_0()
            .gap_2()
            .when(subview, |v| {
                v.child(tool("up", Glyph::Back, "", cx, Panel::go_up))
            })
            .child(
                row()
                    .h_full()
                    .flex_1()
                    .on_mouse_down(MouseButton::Left, |_, w, _| w.start_window_move())
                    .child(
                        div()
                            .text_size(px(21.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(title),
                    ),
            )
            .when(self.busy, |s| s.child(small("正在测试…")))
            .child(tool("close", Glyph::Close, "", cx, |p, _, _| {
                p.send(Command::Close)
            }));
        let main = column()
            .gap_0()
            .flex_1()
            .min_w_0()
            .h_full()
            .px(px(if narrow { 14. } else { 26. }))
            .child(header)
            .when(!self.notice.is_empty(), |s| {
                s.child(self.notice_view().mb_3())
            })
            .child(
                div()
                    .id(id)
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .child(appear(
                        content.pb_5(),
                        ("pane", self.page as usize),
                        self.config.motion,
                    )),
            )
            .when(self.page == Page::Services && e.form_open, |s| {
                s.child(e.form_actions(&self.config, cx))
            });
        row().gap_0().size_full().child(sidebar).child(main)
    }
    fn notice_view(&self) -> Div {
        div()
            .rounded_lg()
            .px_3()
            .py_2()
            .bg(rgb(TINT))
            .text_size(px(13.))
            .text_color(rgb(0x18477f))
            .child(self.notice.clone())
    }
    fn home(&self, cx: &Context<Self>) -> Div {
        let card = self.source == Source::Pick;
        let title = row()
            .h(px(34.))
            .flex_shrink_0()
            .gap_1()
            .child(
                row()
                    .h_full()
                    .flex_1()
                    .on_mouse_down(MouseButton::Left, |_, w, _| w.start_window_move())
                    .child(brand()),
            )
            .when(self.busy, |v| v.child(small("处理中…")))
            .when(card && !self.entries.is_empty(), |v| {
                v.child(tool("edit", Glyph::Edit, "", cx, |p, _, _| {
                    p.send(Command::Edit(p.original.clone(), None))
                }))
            })
            .when(!self.entries.is_empty(), |v| {
                v.child(tool("original", Glyph::Copy, "", cx, |p, _, cx| {
                    p.copy(p.original.clone(), cx)
                }))
            })
            .child(tool(
                "library",
                Glyph::Library,
                if card { "" } else { "词典" },
                cx,
                Panel::show_library,
            ))
            .child(tool("prefs", Glyph::Settings, "", cx, Panel::show_settings))
            .child(tool("close", Glyph::Close, "", cx, |p, _, _| {
                p.send(Command::Close)
            }));
        let mut body = column().gap_4().pb_1();
        if !card {
            body = body.child(self.search(cx));
        }
        if !self.original.is_empty() {
            let mut results = column().gap_3();
            for (i, e) in self.entries.iter().enumerate() {
                if i > 0 {
                    results = results.child(rule());
                }
                results = results.child(self.word(i, e, cx));
            }
            if !self.entries.is_empty() || !self.busy || !self.translation.is_empty() {
                if self.entries.is_empty()
                    || (!card
                        && (self.focus.is_some()
                            || !self.analysis.is_empty()
                            || !self.translation.is_empty()))
                {
                    results = results.child(self.results(cx))
                }
                body = body.child(appear(
                    results,
                    ("lookup", self.transition),
                    self.config.motion,
                ));
            }
        } else if card {
            body = body.child(button("correct", "手动查词", true, cx, |p, _, _| {
                p.send(Command::Search)
            }));
        }
        column()
            .size_full()
            .gap_4()
            .px(px(22.))
            .py(px(16.))
            .child(title)
            .when(!self.notice.is_empty(), |s| s.child(self.notice_view()))
            .child(
                div()
                    .id("content-scroll")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .child(body),
            )
    }
}
impl Render for Panel {
    fn render(&mut self, w: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let content = if let Some(e) = &self.editor {
            self.preferences(e, w.viewport_size().width < px(630.), cx)
        } else {
            self.home(cx)
        };
        div()
            .size_full()
            .bg(rgb(PAPER))
            .text_color(rgb(INK))
            .text_size(px(14.))
            .when_some(self.editor.as_ref(), |v, e| v.track_focus(&e.focus))
            .on_modifiers_changed(
                cx.listener(|p, e: &ModifiersChangedEvent, _, cx| p.update_held(e.modifiers, cx)),
            )
            .capture_key_down(cx.listener(|p, e: &KeyDownEvent, w, cx| {
                if p.record_key(e, cx) {
                    cx.stop_propagation();
                    w.prevent_default();
                    return;
                }
                if e.keystroke.key == "escape"
                    && !p.input.read(cx).is_composing()
                    && !p.context.read(cx).is_composing()
                    && !p.editor.as_ref().is_some_and(|ed| ed.composing(cx))
                {
                    p.go_up(w, cx);
                    cx.stop_propagation();
                }
            }))
            .child(content)
    }
}
