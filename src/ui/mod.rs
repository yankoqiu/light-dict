mod analysis;
mod audio;
mod capture;
mod card;
mod motion;
mod reader;
mod results;
mod search;
mod sense;
mod settings;
mod shelf;
mod style;
mod theme;
pub(crate) mod updates;
use theme::palette;
#[derive(Clone, Copy, PartialEq, Eq)]
enum DefinitionView {
    Brief,
    Details,
    Full,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Page {
    General,
    Services,
    Speech,
    Updates,
    Library,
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
    learning::{Analysis, Reply},
    platform::native,
    query::{self, Route},
    settings::{Appearance, Settings},
    speech::{Accent, Voice},
    translator::{Action, Direction, Jobs, Request, Source},
};
use settings::Editor;
use std::sync::Arc;
use style::*;

const HEAD: f32 = 44.;
const FOOT: f32 = 46.;
const SEARCH_MIN_HEIGHT: f32 = 140.;

pub(crate) fn scan_size() -> Size<Pixels> {
    size(px(314.), px(64.))
}
pub(crate) fn search_size() -> Size<Pixels> {
    size(px(560.), px(SEARCH_MIN_HEIGHT))
}
enum Update {
    Lookup(u64, Result<Route>),
    Models(u64, Result<Vec<String>>),
    Tested(u64, Result<()>, String),
    Word(u64, Result<Route>),
    Delta(u64, String),
    Finish(u64, Action, Result<Reply>),
    Voices(Vec<Voice>),
    Spoken(Arc<std::sync::atomic::AtomicBool>, Result<()>),
}
pub struct Panel {
    tx: Sender<Command>,
    updates: Sender<Update>,
    services: Arc<Services>,
    jobs: Jobs,
    pub(crate) config: Settings,
    startup: Result<bool>,
    editor: Option<Editor>,
    return_size: Option<Size<Pixels>>,
    source: Source,
    anchor: Option<light_dict::platform::CardAnchor>,
    scanning: bool,
    restore_lines: Option<String>,
    measured: std::cell::Cell<motion::Sizing>,
    reader: reader::Reader,
    selected: usize,
    entry_step: isize,
    definition_view: DefinitionView,
    pub(crate) direction_open: bool,
    input: Entity<TextareaState>,
    context: Entity<TextareaState>,
    original: String,
    pub(crate) entries: Vec<Entry>,
    direction: Option<Direction>,
    notice: String,
    notice_id: usize,
    voices: Option<Vec<Voice>>,
    playback: Option<audio::Playback>,
    voice_editor: Option<settings::VoiceEditor>,
    translation: String,
    analysis: Option<Analysis>,
    sense: Option<sense::Composer>,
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
                .auto_grow(1, 9)
                .submit_on_enter(true)
                .placeholder("输入单词、短语或句子")
                .default_value(launch.text.clone())
        });
        let context = cx.new(|cx| {
            TextareaState::new(w, cx)
                .auto_grow(1, 4)
                .submit_on_enter(true)
                .placeholder("粘贴一句原文，或留空只讲单词")
        });
        cx.subscribe_in(&context, w, |p, field, event: &InputEvent, w, cx| {
            match event {
                InputEvent::PressEnter { shift: false, .. } if !field.read(cx).is_composing() => {
                    p.send_sense(false, w, cx);
                }
                InputEvent::Change => p.context_changed(cx),
                _ => return,
            }
            cx.notify();
        })
        .detach();

        let settings = if services.preview {
            Ok(Settings {
                appearance: Appearance::Light,
                ..Settings::default()
            })
        } else {
            light_dict::data_dir().and_then(|d| Settings::load(&d))
        };
        let mut notice = launch.notice;
        if let Err(e) = settings {
            notice = e.into()
        }
        let config = settings.unwrap_or_default();
        theme::apply(&config, w, cx);
        cx.observe_window_appearance(w, |p, w, cx| {
            if p.config.appearance == Appearance::System {
                theme::apply(&p.config, w, cx);
                cx.notify();
            }
        })
        .detach();
        let editor = launch.settings.then(|| Editor::new(&config, w, cx));
        cx.subscribe_in(&input, w, |this, field, event: &InputEvent, _, cx| {
            match event {
                InputEvent::PressEnter { shift: false, .. } if !field.read(cx).is_composing() => {
                    this.search_text(field.read(cx).value().to_string())
                }
                InputEvent::Change
                    if this.original.is_empty()
                        || field.read(cx).value().as_ref() != this.original =>
                {
                    if let Some(raw) = &this.restore_lines
                        && light_dict::region::join_lines(raw) != field.read(cx).value().as_ref()
                    {
                        this.restore_lines = None;
                    }
                    this.reset();
                    this.original.clear();
                }
                _ => return,
            }
            cx.notify();
        })
        .detach();
        cx.observe_window_activation(w, |this, w, cx| {
            this.activation_changed(w.is_window_active(), w, cx);
        })
        .detach();
        cx.observe_window_visibility(w, |this, _, w, cx| {
            this.sync_escape(w.is_window_active(), w, cx)
        })
        .detach();
        if !services.preview {
            w.on_window_should_close(cx, |_, cx| {
                crate::app::background_escape(cx, false);
                true
            });
        }
        if launch.scanning {
            w.focus(&input.focus_handle(cx), cx);
        } else if launch.anchor.is_none() {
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
                            this.receive(msg, cx);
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
            startup: Ok(false),
            editor,
            return_size: None,
            source: launch.source,
            anchor: launch.anchor,
            scanning: launch.scanning,
            restore_lines: None,
            measured: Default::default(),
            reader: Default::default(),
            selected: 0,
            entry_step: 0,
            definition_view: DefinitionView::Brief,
            direction_open: false,
            input,
            context,
            original: String::new(),
            entries: vec![],
            direction: None,
            notice,
            notice_id: 0,
            voices: None,
            playback: None,
            voice_editor: None,
            translation: String::new(),
            analysis: None,
            sense: None,
            busy: false,
            streaming: false,
            page: if launch.library {
                Page::Library
            } else if launch.updates {
                Page::Updates
            } else {
                Page::General
            },
            browser: None,
            transition: 0,
        };
        this.refresh_startup();
        if launch.library {
            this.watch_download(cx);
        }
        if launch.updates && !this.services.preview {
            updates::check(&this.services, cx);
        }
        if !launch.text.is_empty() {
            let notice = std::mem::take(&mut this.notice);
            this.submit(launch.text, launch.source);
            if !notice.is_empty() {
                this.notice = notice;
            }
        }
        this
    }
    pub(crate) fn activation_changed(
        &mut self,
        active: bool,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if active {
            self.refresh_startup();
            if self.voices.is_some() && !self.services.preview {
                self.refresh_voices();
            }
            // After the first interaction the user controls the position.
            if !self.scanning && self.anchor.take().is_some() && self.editor.is_none() {
                self.input.update(cx, |s, cx| s.focus(w, cx));
            }
        } else {
            self.reader.clear_hover();
            if let Some(ed) = &self.editor {
                ed.protect_key(w, cx);
                self.cancel_recording(cx);
            }
        }
        self.sync_escape(active, w, cx);
        cx.notify();
    }
    fn sync_escape(&self, active: bool, w: &Window, cx: &App) {
        if !self.services.preview {
            crate::app::background_escape(cx, self.editor.is_none() && !active && w.is_visible());
        }
    }
    fn apply_floating(&self, w: &Window, cx: &App) {
        if !self.services.preview {
            native::set_floating(w, self.editor.is_none());
            self.sync_escape(w.is_window_active(), w, cx)
        }
    }
    pub(crate) fn show_settings(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        self.stop_request();
        self.playback = None;
        self.notice.clear();
        let current = self
            .measured
            .get()
            .destination()
            .unwrap_or_else(|| w.viewport_size());
        self.page = Page::General;
        self.return_size = Some(current);
        let minimum = preferences_size();
        self.resize_page(
            size(
                current.width.max(minimum.width),
                current.height.max(minimum.height),
            ),
            w,
            cx,
        );
        let e = Editor::new(&self.config, w, cx);
        w.focus(&e.focus, cx);
        self.editor = Some(e);
        self.refresh_startup();
        self.apply_floating(w, cx);
        cx.notify();
    }
    pub(crate) fn back_to_search(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        self.voice_editor = None;
        self.playback = None;
        self.stop_request();
        self.editor = None;
        self.browser = None;
        self.page = Page::General;
        self.notice.clear();
        // Refresh offline hits only. Changing dictionaries must never submit a translation.
        if !self.original.is_empty()
            && self.translation.is_empty()
            && self.analysis.is_none()
            && self.sense.is_none()
            && let Ok(route) = self.services.lookup(&self.original, self.source)
        {
            match route {
                Route::Found(entries) => {
                    self.selected = self.selected.min(entries.len() - 1);
                    self.entries = entries;
                }
                _ if !self.entries.is_empty() => {
                    self.entries.clear();
                    self.notice = "已启用的词典中没有这个词".into()
                }
                _ => {}
            }
        }
        let previous = self.return_size.take().unwrap_or_else(search_size);
        self.resize_page(previous, w, cx);
        self.apply_floating(w, cx);
        if self.sense.as_ref().is_some_and(|s| s.editing()) {
            self.context.update(cx, |v, cx| v.focus(w, cx));
        } else {
            self.input.update(cx, |v, cx| v.focus(w, cx));
        }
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
        self.playback = None;
        self.stop_request();
        self.entries.clear();
        self.selected = 0;
        self.entry_step = 0;
        self.definition_view = DefinitionView::Brief;
        self.reader.reset();
        self.translation.clear();
        self.analysis = None;
        self.sense = None;
        self.notice.clear();
    }
    fn search_text(&mut self, text: String) {
        if self.reader.active
            && text == self.original
            && (self.busy || !self.translation.is_empty())
        {
            return;
        }
        let source = if self.source == Source::Region {
            Source::Region
        } else {
            Source::Input
        };
        self.submit(text, source);
    }
    fn submit(&mut self, text: String, source: Source) {
        self.transition += 1;
        self.reset();
        self.restore_lines = None;
        self.source = source;
        self.original = text.clone();
        if let Err(e) = query::check_text(&text) {
            self.notice = e.into();
            return;
        }
        let (id, _) = self.jobs.begin();
        self.busy = true;
        if self.voices.is_none() {
            self.refresh_voices();
        }
        let services = self.services.clone();
        let tx = self.updates.clone();
        std::thread::spawn(move || {
            let result = services.lookup(&text, source);
            let _ = tx.send_blocking(Update::Lookup(id, result));
        });
    }
    fn receive(&mut self, msg: Update, cx: &mut Context<Self>) {
        match msg {
            Update::Voices(v) => self.voices = Some(v),
            Update::Models(id, result) => self.models_received(id, result, cx),
            Update::Tested(id, result, usage) if self.jobs.current(id) => {
                self.stop_request();
                if let Some(editor) = &mut self.editor {
                    editor.tested(result, usage);
                }
            }
            Update::Word(id, result) => self.reader.receive(id, result),
            Update::Spoken(stop, result) if !stop.load(std::sync::atomic::Ordering::Relaxed) => {
                self.playback = None;
                if let Err(e) = result {
                    if self.editor.is_some() {
                        self.flash(e, cx);
                    } else {
                        self.notice = e.into();
                    }
                    self.refresh_voices();
                }
            }
            Update::Lookup(id, result) if self.jobs.current(id) => {
                self.jobs.cancel();
                self.busy = false;
                match result {
                    Err(e) => self.notice = e.into(),
                    Ok(Route::Found(entries)) => {
                        self.reader.reset();
                        self.entries = entries;
                    }
                    Ok(Route::Manual) => {
                        self.reader.reset();
                        self.notice = if self.source == Source::Pick {
                            "本地未收录，可编辑后重新查询。"
                        } else {
                            "本地未收录，可修改原文或手动选择翻译。"
                        }
                        .into()
                    }
                    Ok(Route::Translate(_)) => self.request(Action::Translate),
                }
            }
            Update::Delta(id, part) if self.jobs.current(id) => self.translation += &part,
            Update::Finish(id, action, r) if self.jobs.current(id) => {
                self.streaming = false;
                self.busy = false;
                self.jobs.cancel();
                if action == Action::WordSense {
                    self.finish_sense(r);
                    return;
                }
                match r {
                    Ok(Reply::Translation(text)) => self.translation = text,
                    Ok(Reply::Analysis(analysis)) => self.analysis = Some(analysis),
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
        self.sense = None;
        if action == Action::Translate {
            self.open_reader();
        }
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
        if action != Action::WordSense {
            self.analysis = None;
        }
        if action == Action::Translate {
            self.playback = None;
            self.translation.clear();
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
                    light_dict::http::execute_structured(
                        &p,
                        &r,
                        &Vault,
                        &Ledger::new(&dir),
                        cancel,
                        |s| {
                            let _ = tx.try_send(Update::Delta(id, s));
                        },
                    )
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
    fn copy(&mut self, text: String, cx: &mut Context<Self>) {
        cx.write_to_clipboard(ClipboardItem::new_string(text));
        self.notice = "已复制".into();
        cx.spawn(async move |weak, cx| {
            cx.background_executor()
                .timer(std::time::Duration::from_millis(1350))
                .await;
            let _ = weak.update(cx, |p, cx| {
                if p.notice == "已复制" {
                    p.notice.clear();
                    cx.notify()
                }
            });
        })
        .detach();
    }
}
impl Panel {
    fn navigate(&mut self, page: Page, w: &mut Window, cx: &mut Context<Self>) {
        self.cancel_recording(cx);
        self.close_models(cx);
        self.notice.clear();
        if self.page != page {
            self.playback = None;
            self.stop_request();
            self.voice_editor = None;
            if page == Page::Speech {
                self.open_speech(w, cx);
            }
        }
        self.page = page;
        self.refresh_startup();
        if let Some(ed) = &self.editor {
            ed.protect_key(w, cx);
            w.focus(&ed.focus, cx);
        }
        if page == Page::Library {
            self.watch_download(cx);
        }
        cx.notify();
    }
    fn escape(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if self.editor.is_none() && self.sense.is_some() {
            self.close_sense(w, cx);
            cx.notify();
        } else if self.page == Page::Library {
            self.send(Command::Close);
        } else {
            self.go_up(w, cx)
        }
    }
    fn go_up(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if self.dismiss_word(cx) {
            return;
        }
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
        let c = palette(cx);
        let navigation = [
            (None, Glyph::Search, "查词"),
            (Some(Page::Library), Glyph::Library, "我的词典"),
            (Some(Page::General), Glyph::Settings, "常规设置"),
            (Some(Page::Services), Glyph::Translate, "翻译服务"),
            (Some(Page::Speech), Glyph::Speaker, "语音服务"),
            (Some(Page::Updates), Glyph::Retry, "软件更新"),
        ];
        const ITEM_HEIGHT: f32 = 40.;
        const GAP: f32 = 4.;
        let selected = navigation
            .iter()
            .position(|(page, _, _)| *page == Some(self.page))
            .unwrap_or(0);
        let marker = motion::glide(
            div()
                .absolute()
                .left_0()
                .right_0()
                .h(px(ITEM_HEIGHT))
                .rounded(px(9.))
                .bg(rgb(c.tint)),
            "settings-highlight",
            selected as f32 * (ITEM_HEIGHT + GAP),
            self.config.motion,
            |v, y| v.top(px(y)),
        );
        let sidebar = column()
            .w(px(if narrow { 60. } else { 166. }))
            .h_full()
            .flex_shrink_0()
            .gap_1()
            .bg(rgb(c.sidebar))
            .px_3()
            .py_5()
            .child(
                row()
                    .h(px(34.))
                    .px_1()
                    .mb_5()
                    .window_control_area(WindowControlArea::Drag)
                    .on_mouse_down(MouseButton::Left, |_, w, _| w.start_window_move())
                    .when(!narrow, |v| v.child(brand()))
                    .when(narrow, |v| v.child(logo(26.))),
            )
            .child(
                column()
                    .relative()
                    .flex_shrink_0()
                    .gap(px(GAP))
                    .child(marker)
                    .children(navigation.map(|(dest, g, label)| {
                        let selected = dest == Some(self.page);
                        let color = if selected { c.accent } else { c.text };
                        row()
                            .id(label)
                            .cursor_pointer()
                            .gap_3()
                            .rounded(px(9.))
                            .px(px(if narrow { 8. } else { 12. }))
                            .h(px(ITEM_HEIGHT))
                            .text_color(rgb(color))
                            .when(selected, |s| s.font_weight(FontWeight::SEMIBOLD))
                            .when(!selected, |s| s.hover(move |v| v.bg(rgb(c.hover))))
                            .child(icon(g, 19., color))
                            .when(!narrow, |s| s.child(label))
                            .when(
                                dest == Some(Page::Updates) && updates::has_update(cx),
                                |s| {
                                    s.relative().child(
                                        div()
                                            .absolute()
                                            .right(px(if narrow { 3. } else { 12. }))
                                            .top(px(if narrow { 5. } else { 16. }))
                                            .size(px(7.))
                                            .rounded_full()
                                            .bg(rgb(c.accent)),
                                    )
                                },
                            )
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
                    })),
            )
            .child(
                div()
                    .flex_1()
                    .window_control_area(WindowControlArea::Drag)
                    .on_mouse_down(MouseButton::Left, |_, w, _| w.start_window_move()),
            );
        let (title, subview, content, id) = match self.page {
            Page::Updates => (
                div().child("软件更新"),
                false,
                self.update_settings(cx),
                "updates-page",
            ),
            Page::Speech => (
                div().child("语音服务"),
                false,
                self.speech_settings(cx),
                "speech-page",
            ),
            Page::General => (
                div().child("常规设置"),
                false,
                e.general(&self.config, self.startup, cx),
                "general-page",
            ),
            Page::Services if e.form_open => (
                e.form_title(cx),
                true,
                e.render_form(&self.config, cx),
                "form-page",
            ),
            Page::Services => (
                div().child("翻译服务"),
                false,
                e.providers(&self.config, cx),
                "providers-page",
            ),
            Page::Library => (
                div().truncate().child(self.library_title()),
                self.browser.is_some(),
                self.shelf(cx),
                if self.browser.is_some() {
                    "browse-page"
                } else {
                    "library-page"
                },
            ),
        };
        let exit_on_escape = self.page == Page::Library || (!subview && self.return_size.is_none());
        let header = row()
            .h(px(64.))
            .flex_shrink_0()
            .gap_2()
            .when(subview || self.return_size.is_some(), |v| {
                v.child(tool("up", Glyph::Back, "", cx, Panel::go_up))
            })
            .child(
                row()
                    .h_full()
                    .flex_1()
                    .min_w_0()
                    .window_control_area(WindowControlArea::Drag)
                    .on_mouse_down(MouseButton::Left, |_, w, _| w.start_window_move())
                    .child(
                        div()
                            .min_w_0()
                            .text_size(px(21.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(title),
                    ),
            )
            .when(exit_on_escape, |v| v.child(self.escape_key("退出", cx)))
            .when(!exit_on_escape, |v| {
                v.child(tool("close", Glyph::Close, "", cx, |p, _, _| {
                    p.send(Command::Close)
                }))
            });
        let main = column()
            .relative()
            .gap_0()
            .flex_1()
            .min_w_0()
            .h_full()
            .px(px(if narrow { 14. } else { 26. }))
            .child(header)
            .child(
                div()
                    .id(id)
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .child(motion::enter(
                        content.pb_5(),
                        "pane",
                        self.config.motion,
                        point(if subview { 7. } else { 0. }, 0.),
                    )),
            )
            .when(self.page == Page::Services && e.form_open, |s| {
                s.child(e.form_actions(&self.config, self.busy, cx))
            })
            .when(!self.notice.is_empty(), |s| s.child(self.notice_view(cx)));
        row().gap_0().size_full().child(sidebar).child(main)
    }
    #[cfg(feature = "visual-tests")]
    pub(crate) fn preview_notice(&mut self, cx: &mut Context<Self>) {
        self.flash("快捷键已被占用，请换一个组合", cx);
    }

    fn flash(&mut self, message: &str, cx: &mut Context<Self>) {
        self.notice_id += 1;
        self.notice = message.to_owned();
        cx.notify();
        if message.is_empty() {
            return;
        }
        let id = self.notice_id;
        cx.spawn(async move |weak, cx| {
            cx.background_executor()
                .timer(std::time::Duration::from_millis(2800))
                .await;
            let _ = weak.update(cx, |p, cx| {
                if p.editor.is_some() && p.notice_id == id {
                    p.notice.clear();
                    cx.notify();
                }
            });
        })
        .detach();
    }

    fn notice_view(&self, cx: &Context<Self>) -> Div {
        let c = palette(cx);
        let toast = row()
            .id("dismiss-notice")
            .occlude()
            .max_w_full()
            .gap_2()
            .px_3()
            .py_2()
            .rounded(px(12.))
            .border_1()
            .border_color(rgb(c.line))
            .bg(rgb(c.paper))
            .shadow_md()
            .text_size(px(13.))
            .text_color(rgb(c.text))
            .child(icon(Glyph::Info, 16., c.accent))
            .child(div().min_w_0().child(self.notice.clone()))
            .child(icon(Glyph::Close, 14., c.muted))
            .cursor_pointer()
            .on_click(cx.listener(|p, _, _, cx| {
                p.notice.clear();
                cx.notify()
            }));
        // This layer is independent of the scroll view and the action bar.
        row()
            .absolute()
            .top(px(54.))
            .left_0()
            .right_0()
            .px_4()
            .justify_center()
            .child(appear(
                div().child(toast),
                ("notice", self.notice_id),
                self.config.motion,
            ))
    }
    pub(crate) fn current_entry(&self) -> Option<&Entry> {
        self.entries.get(self.selected)
    }
    fn fitted_body(&self, body: Div, cx: &Context<Self>) -> Stateful<Div> {
        let panel = cx.entity().downgrade();
        let generation = self.transition;
        let ready = !self.busy || self.reader.active || !self.entries.is_empty();
        // With track_scroll GPUI writes the child bounds to the scroll handle.
        let tracked = self.reader.scroll.clone();
        let reveal_end = self.reader.reveal_end.clone();
        div()
            .w_full()
            .flex_1()
            .min_h_0()
            .flex()
            .flex_col()
            .on_children_prepainted(move |bounds, w, cx| {
                let Some(content) = bounds
                    .first()
                    .copied()
                    .or_else(|| tracked.bounds_for_item(0))
                else {
                    return;
                };
                if !ready {
                    return;
                }

                let full = (f32::from(content.size.height) + HEAD + FOOT).ceil();
                let ideal = full.clamp(SEARCH_MIN_HEIGHT, 540.) as i32;
                // The current viewport may still be small. Scrolling to its bottom
                // before expansion would push the headword out and then back in.
                if reveal_end.replace(false) {
                    let scroll = px((full - ideal as f32).max(0.));
                    if (tracked.offset().y + scroll).abs() > px(1.) {
                        tracked.set_offset(point(px(0.), -scroll));
                        w.request_animation_frame();
                    }
                }
                let Some(view) = panel.upgrade() else { return };
                let target = size(w.viewport_size().width, px(ideal as f32));
                view.read(cx)
                    .start_resize(Some((ideal, generation)), target, panel.clone(), w, cx);
            })
            .id(("content-scroll", self.transition))
            .overflow_y_scroll()
            .child(body)
    }
}
impl Render for Panel {
    fn render(&mut self, w: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let c = palette(cx);
        self.sync_input_highlight(cx);
        // Lay out the incoming page at its final size throughout the resize.
        // This avoids switching sidebar modes and rewrapping text every frame.
        let page_size = self.measured.get().page_size();
        let width = page_size.unwrap_or_else(|| w.viewport_size()).width;
        let content = if self.scanning {
            self.scan_progress(cx)
        } else if let Some(e) = &self.editor {
            self.preferences(e, width < px(630.), cx)
                .when_some(page_size, |v, target| {
                    v.w(target.width).h(target.height).flex_shrink_0()
                })
        } else {
            self.query_view(width < px(460.), cx)
        };
        div()
            .size_full()
            .when(page_size.is_some(), |v| v.overflow_hidden())
            .bg(rgb(c.paper))
            .text_color(rgb(c.ink))
            .text_size(px(14.))
            .when(self.scanning, |v| {
                v.track_focus(&self.input.focus_handle(cx))
            })
            .when_some(self.editor.as_ref(), |v, e| v.track_focus(&e.focus))
            .on_modifiers_changed(
                cx.listener(|p, e: &ModifiersChangedEvent, _, cx| p.update_held(e.modifiers, cx)),
            )
            .capture_key_down(cx.listener(move |p, e: &KeyDownEvent, w, cx| {
                if p.model_key(e, w, cx) {
                    cx.stop_propagation();
                    w.prevent_default();
                    return;
                }
                if p.direction_open || p.color_picker_open(cx) || p.model_menu_open() {
                    return;
                }
                if p.editor.is_none() && p.copy_selection(e, cx) {
                    cx.stop_propagation();
                    w.prevent_default();
                    return;
                }
                if p.record_key(e, cx) {
                    cx.stop_propagation();
                    w.prevent_default();
                    return;
                }
                if e.keystroke.key == "escape"
                    && !p.input.read(cx).is_composing()
                    && !p.context.read(cx).is_composing()
                    && !p.filtering_with_ime(cx)
                    && !p.editor.as_ref().is_some_and(|ed| ed.composing(cx))
                    && !p.voice_editor.as_ref().is_some_and(|ed| ed.composing(cx))
                {
                    p.escape(w, cx);
                    w.prevent_default();
                    cx.stop_propagation();
                }
            }))
            .child(content)
    }
}
