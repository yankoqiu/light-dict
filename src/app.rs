use crate::ui::Panel;
use async_channel::Sender;
use global_hotkey::{
    GlobalHotKeyEvent, GlobalHotKeyManager, HotKeyState,
    hotkey::{Code, HotKey},
};
use gpui::{prelude::*, *};
use gpui_component::Root;
use light_dict::catalog::{Book, Download, IMPORTS, Library, PersonalSources};
use light_dict::{
    Result, clipboard,
    hotkeys::{Keys, check_bindings, validate},
    pick::{Point, Rect},
    platform::{CardAnchor, Gesture, native},
    settings::Settings,
    translator::Source,
};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use tray_icon::{
    Icon, TrayIcon, TrayIconBuilder,
    menu::{Menu, MenuEvent, MenuItem},
};

pub enum Command {
    Search,
    Settings,
    Library,
    Updates,
    Clipboard,
    Selection,
    Region,
    Quit,
    Close,
    Key(GlobalHotKeyEvent),
    Gesture(Gesture),
    Progress(u64, Rect),
    Captured(u64, Source, Option<CardAnchor>, Result<String>),
}
pub struct Launch {
    pub source: Source,
    pub text: String,
    pub notice: String,
    pub settings: bool,
    pub library: bool,
    pub updates: bool,
    pub anchor: Option<CardAnchor>,
    pub scanning: bool,
}
impl Default for Launch {
    fn default() -> Self {
        Self {
            source: Source::Input,
            text: String::new(),
            notice: String::new(),
            settings: false,
            library: false,
            updates: false,
            anchor: None,
            scanning: false,
        }
    }
}
#[derive(Default)]
pub struct Services {
    pub preview: bool,
    db: OnceLock<Result<Mutex<Library>>>,
    transfer: Mutex<Option<Arc<Download>>>,
    personal: OnceLock<Result<PersonalSources>>,
    pub voices: Mutex<Option<Arc<light_dict::speech::offline::Download>>>,
    runtime: OnceLock<Result<tokio::runtime::Runtime>>,
}
impl Services {
    pub fn library(&self) -> Result<std::sync::MutexGuard<'_, Library>> {
        self.db
            .get_or_init(|| {
                Library::open(
                    light_dict::data_dir()?.join("dictionaries"),
                    light_dict::dictionary::installed_path()?.as_deref(),
                )
                .map(Mutex::new)
            })
            .as_ref()
            .map_err(|e| *e)?
            .lock()
            .map_err(|_| "词典不可用")
    }
    pub fn lookup(&self, text: &str, source: Source) -> Result<light_dict::query::Route> {
        self.library()?.lookup(text, source)
    }
    pub fn transfer(&self) -> Option<Arc<Download>> {
        self.transfer.lock().unwrap().clone()
    }
    pub fn personal_sources(&self) -> Result<&PersonalSources> {
        self.personal
            .get_or_init(|| {
                if self.preview {
                    return Ok(PersonalSources::default());
                }
                PersonalSources::load(&light_dict::data_dir()?)
            })
            .as_ref()
            .map_err(|e| *e)
    }
    pub fn download(self: &Arc<Self>, book: Book) -> Result<()> {
        self.start_transfer(book, None)
    }
    pub fn import_book(self: &Arc<Self>, book: Book, path: std::path::PathBuf) -> Result<()> {
        self.start_transfer(book, Some(path))
    }
    fn start_transfer(
        self: &Arc<Self>,
        book: Book,
        import: Option<std::path::PathBuf>,
    ) -> Result<()> {
        if self.preview {
            return Err("预览模式不安装词典");
        }
        let mut current = self.transfer.lock().unwrap();
        if current.as_ref().is_some_and(|t| t.result().is_none()) {
            return Err("请等当前词典安装完成");
        }
        if let Some(path) = &import {
            self.library()?.check_import(book, path)?;
        } else if self.library()?.installed(book) {
            return Err("词典已安装");
        }
        let job = Arc::new(if import.is_none() && IMPORTS.contains(&book) {
            self.personal_sources()?.download(book)?
        } else {
            Download::new(book)
        });
        *current = Some(job.clone());
        let services = self.clone();
        std::thread::spawn(move || {
            let result = (|| {
                let dir = light_dict::data_dir()?.join("dictionaries");
                let staged = match import {
                    Some(path) => job.stage_import(&dir, &path)?,
                    None => services.runtime()?.block_on(job.fetch(&dir))?,
                };
                let mut library = services.library()?;
                if job.cancelled() {
                    return Err(job.cancel_message());
                }
                library.install(staged)
            })();
            job.finish(result);
        });
        Ok(())
    }
    pub fn runtime(&self) -> Result<&tokio::runtime::Runtime> {
        self.runtime
            .get_or_init(|| {
                tokio::runtime::Builder::new_multi_thread()
                    .worker_threads(2)
                    .enable_all()
                    .build()
                    .map_err(|_| "后台任务启动失败")
            })
            .as_ref()
            .map_err(|e| *e)
    }
}

fn tray(tx: Sender<Command>) -> Option<TrayIcon> {
    let menu = Menu::new();
    for (id, title) in [
        ("search", "查词"),
        ("region", "框选"),
        ("library", "词典"),
        ("settings", "设置"),
        ("updates", "检查更新"),
        ("exit", "退出"),
    ] {
        menu.append(&MenuItem::with_id(id, title, true, None))
            .ok()?;
    }
    MenuEvent::set_event_handler(Some(move |ev: MenuEvent| {
        let _ = tx.try_send(match ev.id.0.as_str() {
            "search" => Command::Search,
            "region" => Command::Region,
            "settings" => Command::Settings,
            "updates" => Command::Updates,
            "library" => Command::Library,
            "exit" => Command::Quit,
            _ => return,
        });
    }));
    let rgba = include_bytes!("../assets/tray.rgba").to_vec();
    TrayIconBuilder::new()
        .with_icon(Icon::from_rgba(rgba, 32, 32).ok()?)
        .with_menu(Box::new(menu))
        .with_tooltip("轻词 LightDict")
        .with_menu_on_left_click(true)
        .build()
        .ok()
}
use std::{cell::RefCell, rc::Rc};

#[derive(Clone)]
struct SystemKeys(Rc<RefCell<Bindings>>);
impl Global for SystemKeys {}

// Focused windows handle Escape in GPUI so composition and shortcut recording
// can use the key. Only visible, floating readers need a background shortcut.
pub(crate) fn background_escape(cx: &App, on: bool) {
    if let Some(keys) = cx.try_global::<SystemKeys>() {
        keys.0.borrow_mut().arm(on);
    }
}

/// While a shortcut row has focus, even a previous binding such as Alt+C must
/// reach the recorder without dispatching an application command.
pub struct Recording {
    system: Option<SystemKeys>,
    previous: Vec<(HotKey, usize)>,
}
fn active_slots(keys: &[(HotKey, usize)]) -> [bool; 4] {
    std::array::from_fn(|i| keys.iter().any(|&(_, slot)| slot == i))
}
impl Recording {
    pub fn active(cx: &App, recording: Option<&Self>) -> [bool; 4] {
        if let Some(r) = recording
            && r.system.is_some()
        {
            return active_slots(&r.previous);
        }
        cx.try_global::<SystemKeys>()
            .map(|s| active_slots(&s.0.borrow().active))
            .unwrap_or([true; 4])
    }
    pub fn begin(cx: &App) -> Self {
        let system = cx.try_global::<SystemKeys>().cloned();
        let previous = system
            .as_ref()
            .map(|s| s.0.borrow_mut().suspend())
            .unwrap_or_default();
        Self { system, previous }
    }
    pub fn commit(mut self, s: &Settings, edited: Option<usize>) -> Result<()> {
        let system = self.system.as_ref().ok_or("系统快捷键不可用")?;
        system
            .0
            .borrow_mut()
            .bind(s, active_slots(&self.previous), edited)?;
        s.save(&light_dict::data_dir()?)?;
        self.system = None;
        Ok(())
    }
}
impl Drop for Recording {
    fn drop(&mut self) {
        if let Some(system) = &self.system {
            let mut bindings = system.0.borrow_mut();
            bindings.suspend();
            for &(k, i) in &self.previous {
                if bindings.manager.register(k).is_ok() {
                    bindings.active.push((k, i));
                }
            }
        }
    }
}

struct Bindings {
    manager: GlobalHotKeyManager,
    active: Vec<(HotKey, usize)>,
    keys: Keys,
    escape: HotKey,
    armed: bool,
}
impl Bindings {
    fn new() -> Option<Self> {
        Some(Self {
            manager: GlobalHotKeyManager::new().ok()?,
            active: vec![],
            keys: Keys::default(),
            escape: HotKey::new(None, Code::Escape),
            armed: false,
        })
    }
    fn suspend(&mut self) -> Vec<(HotKey, usize)> {
        let previous = std::mem::take(&mut self.active);
        for (k, _) in &previous {
            let _ = self.manager.unregister(*k);
        }
        self.keys.clear();
        previous
    }
    fn bind(&mut self, s: &Settings, previous: [bool; 4], edited: Option<usize>) -> Result<()> {
        let names = s.bindings();
        validate(&names.each_ref().map(String::as_str))?;
        self.suspend();
        for (i, name) in names.iter().enumerate() {
            if let Ok(k) = name.parse::<HotKey>()
                && self.manager.register(k).is_ok()
            {
                self.active.push((k, i));
            }
        }
        check_bindings(previous, active_slots(&self.active), edited)
    }
    fn arm(&mut self, on: bool) {
        if on && !self.armed {
            self.armed = self.manager.register(self.escape).is_ok()
        } else if !on && self.armed {
            let _ = self.manager.unregister(self.escape);
            self.keys.release(self.escape.id());
            self.armed = false;
        }
    }
    fn event(&mut self, e: GlobalHotKeyEvent) -> Option<Command> {
        if e.state == HotKeyState::Released {
            self.keys.release(e.id);
            return None;
        }
        if !self.keys.press(e.id) {
            return None;
        }
        if self.armed && e.id == self.escape.id() {
            return Some(Command::Close);
        }
        Some(match self.active.iter().find(|(k, _)| k.id() == e.id)?.1 {
            0 => Command::Search,
            1 => Command::Region,
            2 => Command::Clipboard,
            3 => Command::Selection,
            _ => return None,
        })
    }
}
impl Drop for Bindings {
    fn drop(&mut self) {
        self.arm(false);
        self.suspend();
    }
}

fn dismiss_lookup(root: &Root, cx: &mut App) -> bool {
    root.view()
        .clone()
        .downcast::<Panel>()
        .is_ok_and(|panel| panel.update(cx, |p, cx| p.dismiss_word(cx)))
}

pub fn run() {
    gpui_platform::application().run(|cx| {
        let background = std::env::args_os().any(|a| a == "--tray");
        #[cfg(target_os = "macos")]
        let background = background || native::login_launch();
        gpui_component::init(cx);
        gpui_component::set_locale("zh-CN");
        cx.set_quit_mode(QuitMode::Explicit);
        #[cfg(target_os = "macos")]
        cx.set_activation_policy(ActivationPolicy::Accessory);
        let (tx, rx) = async_channel::bounded(64);
        let tray = tray(tx.clone());
        if std::env::args_os().any(|a| a == "--bench-idle") {
            let icon = tray.expect("tray benchmark requires a system tray");
            cx.spawn(async move |cx| {
                while let Ok(cmd) = rx.recv().await {
                    if matches!(cmd, Command::Quit) {
                        cx.update(|cx| cx.quit());
                        break;
                    }
                }
            })
            .detach();
            cx.spawn(async move |cx| {
                let _icon = icon;
                cx.background_executor()
                    .timer(std::time::Duration::from_secs(375))
                    .await;
                cx.update(|cx| cx.quit());
            })
            .detach();
            return;
        }
        if tray.is_none() {
            cx.set_quit_mode(QuitMode::LastWindowClosed);
        }
        let (gesture_tx, gestures) = async_channel::bounded(16);
        let hook = native::watch(gesture_tx);
        let events = tx.clone();
        cx.spawn(async move |_| {
            while let Ok(g) = gestures.recv().await {
                if events.send(Command::Gesture(g)).await.is_err() {
                    break;
                }
            }
        })
        .detach();
        let keys = tx.clone();
        GlobalHotKeyEvent::set_event_handler(Some(move |e| {
            let _ = keys.try_send(Command::Key(e));
        }));
        let bindings = Bindings::new().map(|b| SystemKeys(Rc::new(RefCell::new(b))));
        if let Some(system) = &bindings {
            cx.set_global(system.clone());
        }
        let mut warning = bindings
            .as_ref()
            .ok_or("无法注册系统快捷键")
            .and_then(|b| {
                b.0.borrow_mut()
                    .bind(&Settings::load(&light_dict::data_dir()?)?, [false; 4], None)
            })
            .err();
        if let Err(e) = &hook {
            warning = Some(*e)
        }
        if tray.is_none() {
            warning = Some("托盘不可用，关闭窗口将退出程序")
        }
        // Defer shortcut warnings until the first user action on a login launch.
        // Without a tray, keep the window reachable even if hotkeys failed.
        if !background || tray.is_none() {
            let _ = tx.try_send(Command::Search);
        }
        let services = Arc::new(Services::default());
        crate::ui::updates::init(services.clone(), cx);
        cx.spawn(async move |cx| {
            let _tray = tray;
            let mut window: Option<WindowHandle<Root>> = None;
            let mut serial = 0u64;
            let current = Arc::new(AtomicU64::new(0));
            let mut selecting = false;
            while let Ok(mut cmd) = rx.recv().await {
                if let Command::Key(e) = cmd {
                    let Some(c) = bindings.as_ref().and_then(|b| b.0.borrow_mut().event(e)) else {
                        continue;
                    };
                    if matches!(c, Command::Close)
                        && let Some(handle) = window.as_ref()
                        && handle
                            .update(cx, |root, _, cx| dismiss_lookup(root, cx))
                            .unwrap_or(false)
                    {
                        continue;
                    }
                    cmd = c;
                }
                if let Command::Captured(n, ..) | Command::Progress(n, _) = cmd
                    && n != serial
                {
                    continue;
                }
                if matches!(cmd, Command::Gesture(Gesture::Dismiss | Gesture::Region(_)))
                    && !selecting
                {
                    continue;
                }
                // The progress card is only created for slow OCR. Reuse its window for
                // the result so the underlying app never receives a focus change.
                if let Command::Progress(_, r) = cmd {
                    let launch = Launch {
                        source: Source::Region,
                        anchor: Some(CardAnchor::Region(r)),
                        scanning: true,
                        ..Default::default()
                    };
                    window = open_panel(launch, tx.clone(), services.clone(), cx).await;
                    continue;
                }
                if let Command::Captured(_, Source::Region, _, ref result) = cmd
                    && let Some(handle) = window
                {
                    let _ = handle.update(cx, |root, w, cx| {
                        if let Ok(panel) = root.view().clone().downcast::<Panel>() {
                            panel.update(cx, |p, cx| p.finish_scan(result.clone(), w, cx));
                        }
                    });
                    continue;
                }
                // Snapshot the foreground application before closing our own
                // window. Never read a newly focused app after a focus change.
                let selection_target =
                    matches!(cmd, Command::Selection).then(native::selection_target);
                if let Some(old) = window.take() {
                    let _ = old.update(cx, |_, w, _| w.remove_window());
                }
                let _ = native::select(false, 0);
                serial += 1;
                current.store(serial, Ordering::Release);
                selecting = false;
                if let Some(b) = &bindings {
                    b.0.borrow_mut().arm(false);
                }
                let mut launch = Launch::default();
                match cmd {
                    Command::Search => {}
                    Command::Quit => {
                        cx.update(|cx| cx.quit());
                        break;
                    }
                    Command::Close | Command::Gesture(Gesture::Dismiss) => continue,
                    Command::Settings => launch.settings = true,
                    Command::Updates => {
                        launch.settings = true;
                        launch.updates = true;
                    }
                    Command::Library => {
                        launch.settings = true;
                        launch.library = true
                    }
                    Command::Selection => {
                        let target = selection_target.expect("selection command");
                        let sender = tx.clone();
                        let id = serial;
                        let current = current.clone();
                        std::thread::spawn(move || {
                            if current.load(Ordering::Acquire) != id {
                                return;
                            }
                            let text = clipboard::selected_text(native::selected_text(target));
                            let _ = sender.send_blocking(Command::Captured(
                                id,
                                Source::Selection,
                                None,
                                text,
                            ));
                        });
                        continue;
                    }
                    Command::Clipboard => {
                        launch.source = Source::Clipboard;
                        match clipboard::read_text_once(native::clipboard) {
                            Ok(text) => launch.text = text,
                            Err(e) => launch.notice = e.into(),
                        }
                    }
                    Command::Region => {
                        let color = light_dict::data_dir()
                            .and_then(|d| Settings::load(&d))
                            .unwrap_or_default()
                            .theme_color;
                        match hook
                            .as_ref()
                            .map_err(|e| *e)
                            .and_then(|_| native::select(true, color))
                        {
                            Ok(()) => {
                                selecting = true;
                                if let Some(b) = &bindings {
                                    b.0.borrow_mut().arm(true)
                                }
                                continue;
                            }
                            Err(e) => launch.notice = e.into(),
                        }
                    }
                    Command::Gesture(g) => {
                        let (ready, image) = async_channel::bounded::<()>(1);
                        let (source, anchor) = match g {
                            Gesture::Pick(p) => (Source::Pick, CardAnchor::Word(p)),
                            Gesture::Region(r) => {
                                let sender = tx.clone();
                                let id = serial;
                                let latest = current.clone();
                                cx.spawn(async move |cx| {
                                    cx.background_executor()
                                        .timer(std::time::Duration::from_millis(180))
                                        .await;
                                    if image.recv().await.is_ok()
                                        && latest.load(Ordering::Acquire) == id
                                    {
                                        let _ = sender.send(Command::Progress(id, r)).await;
                                    }
                                })
                                .detach();
                                (Source::Region, CardAnchor::Region(r))
                            }
                            _ => continue,
                        };
                        if let Some(b) = &bindings {
                            b.0.borrow_mut().arm(true)
                        }
                        let sender = tx.clone();
                        let id = serial;
                        let current = current.clone();
                        std::thread::spawn(move || {
                            if current.load(Ordering::Acquire) != id {
                                return;
                            }
                            let text = native::recognize(g, id, &current, || {
                                let _ = ready.try_send(());
                            });
                            let _ = sender.send_blocking(Command::Captured(
                                id,
                                source,
                                Some(anchor),
                                text,
                            ));
                        });
                        continue;
                    }
                    Command::Captured(_, src, anchor, text) => {
                        launch.source = src;
                        launch.anchor = anchor;
                        if let Some(b) = &bindings {
                            b.0.borrow_mut().arm(anchor.is_some())
                        }
                        match text {
                            Ok(s) => launch.text = s,
                            Err(e) => launch.notice = e.into(),
                        }
                    }
                    Command::Key(_) | Command::Progress(..) => continue,
                }
                if let Some(msg) = warning.take() {
                    launch.notice = msg.into()
                }
                window = open_panel(launch, tx.clone(), services.clone(), cx).await;
            }
        })
        .detach();
    });
}

async fn open_panel(
    launch: Launch,
    sender: Sender<Command>,
    services: Arc<Services>,
    cx: &mut AsyncApp,
) -> Option<WindowHandle<Root>> {
    let point = launch.anchor;
    let float = !launch.settings;
    let size = if launch.scanning {
        crate::ui::scan_size()
    } else if launch.settings {
        crate::ui::preferences_size()
    } else {
        crate::ui::search_size()
    };
    let bounds = cx.update(|cx| Bounds::centered(None, size, cx));
    let options = WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(bounds)),
        titlebar: None,
        focus: point.is_none(),
        is_movable: true,
        window_min_size: Some(gpui::size(px(314.), px(60.))),
        ..Default::default()
    };
    let window = cx
        .open_window(options, move |w, cx| {
            w.set_window_title("轻词 LightDict");
            let view = cx.new(|cx| Panel::new(launch, sender, services, w, cx));
            cx.new(|cx| Root::new(view, w, cx))
        })
        .await
        .ok();
    if let Some(handle) = window {
        let _ = handle.update(cx, |_, w, cx| {
            if let Some(p) = point {
                native::card(w, p)
            } else {
                if float {
                    native::set_floating(w, true);
                }
                cx.activate(true);
                w.activate_window();
            }
        });
    }
    window
}

#[cfg(feature = "visual-tests")]
async fn save_preview(h: WindowHandle<Root>, page: i32, cx: &mut AsyncApp) {
    cx.background_executor()
        .timer(std::time::Duration::from_millis(300))
        .await;
    cx.update_window(h.into(), |_, w, _| {
        w.render_to_image()
            .unwrap()
            .save(format!("target/preview-{page}.png"))
            .unwrap();
    })
    .expect("capture theme preview");
}

#[cfg(feature = "visual-tests")]
async fn check_appearance(h: WindowHandle<Root>, view: &Entity<Panel>, cx: &mut AsyncApp) {
    use light_dict::settings::{Appearance, OCEAN_BLUE};
    let at = |x, y| point(px(x), px(y));
    click_preview(h, at(534., 24.), cx).await;
    cx.background_executor()
        .timer(std::time::Duration::from_millis(230))
        .await;
    click_preview(h, at(522., 129.), cx).await;
    cx.update_window(h.into(), |_, w, cx| {
        assert_eq!(view.read(cx).config.appearance, Appearance::System);
        assert_eq!(
            gpui_component::Theme::global(cx).mode,
            gpui_component::ThemeMode::from(w.appearance())
        );
    })
    .unwrap();
    click_preview(h, at(654., 129.), cx).await;
    cx.update_window(h.into(), |_, w, cx| {
        assert_eq!(view.read(cx).config.appearance, Appearance::Dark);
        assert!(gpui_component::Theme::global(cx).is_dark());
        w.simulate_mouse_move(at(300., 70.), cx);
    })
    .unwrap();
    save_preview(h, 33, cx).await;
    // A transient alert must never displace the preference rows.
    let before = cx
        .update_window(h.into(), |_, w, cx| {
            let frame = w.render_to_image().unwrap();
            view.update(cx, |p, cx| p.preview_notice(cx));
            frame
        })
        .unwrap();
    save_preview(h, 39, cx).await;
    cx.update_window(h.into(), |_, w, _| {
        let after = w.render_to_image().unwrap();
        let start = before.as_raw().len() / 3;
        assert_ne!(
            &before.as_raw()[..start],
            &after.as_raw()[..start],
            "toast visible"
        );
        assert!(
            before.as_raw()[start..] == after.as_raw()[start..],
            "notice moved controls"
        );
    })
    .unwrap();
    click_preview(h, at(530., 178.), cx).await;
    cx.update_window(h.into(), |_, w, cx| {
        assert_ne!(view.read(cx).config.theme_color, OCEAN_BLUE);
        w.simulate_mouse_move(at(300., 70.), cx);
    })
    .unwrap();
    save_preview(h, 37, cx).await;
    click_preview(h, at(635., 178.), cx).await;
    save_preview(h, 38, cx).await;
    cx.update_window(h.into(), |_, w, cx| {
        assert!(view.read(cx).color_picker_open(cx));
        view.update(cx, |p, cx| p.preview_slider(w, cx));
    })
    .unwrap();
    cx.update_window(h.into(), |_, w, cx| {
        assert_eq!(view.read(cx).config.theme_color, 0x8056df);
        w.dispatch_keystroke(Keystroke::parse("escape").unwrap(), cx);
    })
    .unwrap();
    cx.background_executor()
        .timer(std::time::Duration::from_millis(180))
        .await;
    cx.update_window(h.into(), |_, _, cx| {
        assert!(!view.read(cx).color_picker_open(cx));
        assert_eq!(view.read(cx).config.theme_color, 0x018c80);
    })
    .unwrap();
    click_preview(h, at(437., 178.), cx).await;
    cx.update_window(h.into(), |_, w, cx| {
        assert_eq!(view.read(cx).config.theme_color, OCEAN_BLUE);
        w.dispatch_keystroke(Keystroke::parse("escape").unwrap(), cx);
        assert!(view.read(cx).has_translation());
        w.simulate_mouse_move(at(8., 85.), cx);
    })
    .unwrap();
    save_preview(h, 31, cx).await;
    cx.update_window(h.into(), |_, w, cx| {
        assert!((f32::from(w.viewport_size().width) - 560.).abs() < 1.);
        view.update(cx, |p, cx| p.set_appearance(Appearance::Light, w, cx));
        assert!(!gpui_component::Theme::global(cx).is_dark());
    })
    .unwrap();
}

#[cfg(feature = "visual-tests")]
async fn check_title_bar(h: WindowHandle<Root>, view: &Entity<Panel>, cx: &mut AsyncApp) {
    use std::time::Duration;
    let wait = Duration::from_millis(150);
    // Exercise the platform caption hit test for this preview only. Send the
    // query from the worker so that GPUI can dispatch its window callback.
    for (x, drag) in [
        (280., true),
        (26., false),
        (420., true),
        (484., false),
        (534., false),
    ] {
        let position = point(px(x), px(24.));
        cx.update_window(h.into(), |_, w, cx| w.simulate_mouse_move(position, cx))
            .unwrap();
        cx.background_executor().timer(wait).await;
        if x == 280. {
            cx.update_window(h.into(), |_, w, _| {
                w.render_to_image()
                    .unwrap()
                    .save("target/preview-29.png")
                    .unwrap()
            })
            .unwrap();
        }
        #[cfg(windows)]
        {
            use raw_window_handle::{HasWindowHandle, RawWindowHandle};
            use windows_sys::Win32::{
                Foundation::{HWND, POINT},
                Graphics::Gdi::ClientToScreen,
                UI::WindowsAndMessaging::*,
            };
            let (id, scale) = cx
                .update_window(h.into(), |_, w, _| {
                    let RawWindowHandle::Win32(raw) = w.window_handle().unwrap().as_raw() else {
                        unreachable!()
                    };
                    (raw.hwnd.get(), w.scale_factor())
                })
                .unwrap();
            let result = cx
                .background_executor()
                .spawn(async move {
                    let hwnd = id as HWND;
                    let mut pt = POINT {
                        x: (x * scale) as i32,
                        y: (24. * scale) as i32,
                    };
                    let mut hit = 0;
                    // h stays open until the bounded synchronous query returns.
                    unsafe {
                        assert_ne!(ClientToScreen(hwnd, &mut pt), 0);
                        let pos =
                            ((pt.x as u16 as usize) | ((pt.y as u16 as usize) << 16)) as isize;
                        assert_ne!(
                            SendMessageTimeoutW(
                                hwnd,
                                WM_NCHITTEST,
                                0,
                                pos,
                                SMTO_ABORTIFHUNG,
                                2000,
                                &mut hit
                            ),
                            0
                        );
                    }
                    hit
                })
                .await;
            assert_eq!(
                result,
                (if drag { HTCAPTION } else { HTCLIENT }) as usize,
                "hit test at {x}"
            );
        }
    }
    let pos = point(px(484.), px(24.));
    click_preview(h, pos, cx).await;
    cx.update_window(h.into(), |_, w, cx| {
        assert!(view.read(cx).direction_open);
        w.render_to_image()
            .unwrap()
            .save("target/preview-30.png")
            .unwrap();
        w.dispatch_keystroke(Keystroke::parse("escape").unwrap(), cx);
    })
    .unwrap();
    cx.background_executor().timer(wait).await;
    cx.update_window(h.into(), |_, _, cx| {
        assert!(!view.read(cx).direction_open);
        assert!(view.read(cx).has_translation());
    })
    .unwrap();
    click_preview(h, pos, cx).await;
    click_preview(h, point(px(454.), px(82.)), cx).await;
    cx.update_window(h.into(), |_, w, cx| view.read(cx).check_direction(w, cx))
        .unwrap();
}

#[cfg(feature = "visual-tests")]
async fn click_preview(h: WindowHandle<Root>, pos: gpui::Point<Pixels>, cx: &mut AsyncApp) {
    let wait = std::time::Duration::from_millis(120);
    cx.update_window(h.into(), |_, w, cx| {
        w.simulate_mouse_move(pos, cx);
        w.dispatch_event(
            PlatformInput::MouseDown(MouseDownEvent {
                position: pos,
                button: MouseButton::Left,
                click_count: 1,
                ..Default::default()
            }),
            cx,
        );
    })
    .unwrap();
    cx.background_executor().timer(wait).await;
    cx.update_window(h.into(), |_, w, cx| {
        w.dispatch_event(
            PlatformInput::MouseUp(MouseUpEvent {
                position: pos,
                button: MouseButton::Left,
                click_count: 1,
                modifiers: Modifiers::default(),
            }),
            cx,
        );
    })
    .unwrap();
    cx.background_executor().timer(wait).await;
}

#[cfg(feature = "visual-tests")]
async fn check_short_ocr(services: Arc<Services>, cx: &mut AsyncApp) {
    let (tx, _rx) = async_channel::bounded(4);
    let bounds = cx.update(|cx| Bounds::centered(None, crate::ui::search_size(), cx));
    let h = cx
        .open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                titlebar: None,
                focus: false,
                window_min_size: Some(size(px(314.), px(60.))),
                ..Default::default()
            },
            move |w, cx| {
                let launch = Launch {
                    source: Source::Region,
                    anchor: Some(CardAnchor::Region(Rect::new(240, 240, 700, 315))),
                    ..Default::default()
                };
                let view = cx.new(|cx| Panel::new(launch, tx, services, w, cx));
                cx.new(|cx| Root::new(view, w, cx))
            },
        )
        .await
        .unwrap();
    let view = h
        .update(cx, |root, _, _| {
            root.view().clone().downcast::<Panel>().unwrap()
        })
        .unwrap();
    for streaming in [true, false] {
        cx.update_window(h.into(), |_, w, cx| {
            view.update(cx, |p, cx| p.sample_ocr(streaming, w, cx))
        })
        .unwrap();
        cx.background_executor()
            .timer(std::time::Duration::from_millis(375))
            .await;
        let measurements = cx
            .update_window(h.into(), |_, w, cx| view.read(cx).scan_geometry(w))
            .unwrap();
        if !streaming {
            save_preview(h, 50, cx).await;
        }
        let [desired, footer, viewport, client] = measurements;
        for h in [footer, viewport, client] {
            assert!(
                (h - desired).abs() < 2.,
                "OCR footer and window must agree: {measurements:?}"
            );
        }
    }
    h.update(cx, |_, w, _| w.remove_window()).unwrap();
}

#[cfg(feature = "visual-tests")]
async fn check_scan(services: Arc<Services>, cx: &mut AsyncApp) {
    let (tx, rx) = async_channel::bounded(4);
    let bounds = cx.update(|cx| Bounds::centered(None, crate::ui::scan_size(), cx));
    let h = cx
        .open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                titlebar: None,
                focus: false,
                window_min_size: Some(size(px(314.), px(60.))),
                ..Default::default()
            },
            move |w, cx| {
                let launch = Launch {
                    source: Source::Region,
                    scanning: true,
                    ..Default::default()
                };
                let view = cx.new(|cx| Panel::new(launch, tx, services, w, cx));
                cx.new(|cx| Root::new(view, w, cx))
            },
        )
        .await
        .unwrap();
    let view = h
        .update(cx, |root, _, _| {
            root.view().clone().downcast::<Panel>().unwrap()
        })
        .unwrap();
    save_preview(h, 45, cx).await;
    cx.update_window(h.into(), |_, w, cx| {
        w.dispatch_keystroke(Keystroke::parse("escape").unwrap(), cx);
        assert!(matches!(rx.try_recv(), Ok(Command::Close)));
    })
    .unwrap();
    h.update(cx, |root, w, cx| {
        let panel = root.view().clone().downcast::<Panel>().unwrap();
        panel.update(cx, |p, cx| {
            p.finish_scan(
                Ok("Reading gives us somewhere to go\nwhen we have to stay where we are.".into()),
                w,
                cx,
            )
        });
    })
    .unwrap();
    save_preview(h, 46, cx).await;
    let lines = |cx: &mut AsyncApp| {
        cx.update_window(h.into(), |_, w, _| {
            point(px(28.), w.viewport_size().height - px(28.))
        })
        .unwrap()
    };
    click_preview(h, lines(cx), cx).await;
    save_preview(h, 47, cx).await;
    h.update(cx, |_, _, cx| view.read(cx).check_scan_lines(false, cx))
        .unwrap();
    click_preview(h, lines(cx), cx).await;
    h.update(cx, |_, _, cx| view.read(cx).check_scan_lines(true, cx))
        .unwrap();
    cx.update_window(h.into(), |_, w, cx| {
        view.update(cx, |p, cx| p.preview_scan_result(true, w, cx))
    })
    .unwrap();
    save_preview(h, 48, cx).await;
    assert!(rx.is_empty());
    cx.update_window(h.into(), |_, w, cx| {
        view.update(cx, |p, cx| p.preview_scan_result(false, w, cx))
    })
    .unwrap();
    save_preview(h, 49, cx).await;
    click_preview(h, lines(cx), cx).await;
    assert!(matches!(rx.try_recv(), Ok(Command::Region)));
    h.update(cx, |_, w, _| w.remove_window()).unwrap();
}

/// Exercise real GPUI frames and the background SQLite lookup without activating
/// any system shortcuts, clipboard access, capture or translation service.
pub fn smoke_test() {
    use std::time::Duration;
    gpui_platform::application().run(|cx| {
        gpui_component::init(cx);
        gpui_component::set_locale("zh-CN");
        cx.set_quit_mode(QuitMode::Explicit);
        let services = Arc::new(Services {
            preview: true,
            ..Services::default()
        });
        crate::ui::updates::init(services.clone(), cx);
        let isolated = tempfile::tempdir().expect("temporary library");
        let article_preview =
            std::env::var_os("LIGHTDICT_PREVIEW_ARTICLES").map(std::path::PathBuf::from);
        let _ = services.db.set(
            Library::open(
                article_preview
                    .clone()
                    .unwrap_or_else(|| isolated.path().to_owned()),
                None,
            )
            .map(Mutex::new),
        );
        cx.spawn(async move |cx| {
            let _isolated = isolated;
            let learning_only = cfg!(feature = "visual-tests")
                && std::env::var_os("LIGHTDICT_PREVIEW_LEARNING").is_some();
            let voices_only = std::env::var_os("LIGHTDICT_PREVIEW_VOICES").is_some();
            let updates_only = std::env::var_os("LIGHTDICT_PREVIEW_UPDATES").is_some();
            let motion_only = cfg!(feature = "visual-tests")
                && std::env::var_os("LIGHTDICT_PREVIEW_MOTION").is_some();
            let sense_only = cfg!(feature = "visual-tests")
                && std::env::var_os("LIGHTDICT_PREVIEW_SENSE").is_some();
            let personal_preview = std::env::var_os("LIGHTDICT_PREVIEW_PERSONAL");
            if let Some(dir) = &personal_preview {
                let _ = services
                    .personal
                    .set(PersonalSources::load(std::path::Path::new(dir)));
            }
            #[cfg(feature = "visual-tests")]
            if !learning_only
                && !voices_only
                && !updates_only
                && !motion_only
                && !sense_only
                && personal_preview.is_none()
                && article_preview.is_none()
            {
                check_short_ocr(services.clone(), cx).await;
                check_scan(services.clone(), cx).await;
            }
            #[cfg(feature = "visual-tests")]
            let real = std::env::var_os("LIGHTDICT_PREVIEW_DB").map(|path| {
                let preview = Arc::new(Services {
                    preview: true,
                    ..Services::default()
                });
                let _ = preview.db.set(
                    Library::open(
                        _isolated.path().to_owned(),
                        Some(std::path::Path::new(&path)),
                    )
                    .map(Mutex::new),
                );
                preview
            });
            let pages: &[i32] = if motion_only {
                &[67, 68, 69]
            } else if sense_only {
                &[63, 64, 65, 66]
            } else if updates_only {
                &[62]
            } else if article_preview.is_some() {
                &[57, 58, 59, 60, 61]
            } else if personal_preview.is_some() {
                &[2, 7]
            } else if voices_only {
                &[53, 54, 55, 56]
            } else if learning_only {
                &[51]
            } else {
                &[
                    24, 28, 25, 26, 27, 0, 19, 20, 21, 1, 2, 3, 4, 7, 8, 9, 10, 11, 12, 13, 14, 15,
                    16,
                ]
            };
            for &page in pages {
                let pick = matches!(page, 1 | 11..=16);
                let panel = Rc::new(RefCell::new(None));
                let weak = panel.clone();
                let (tx, _rx) = async_channel::bounded(4);
                let services = services.clone();
                #[cfg(feature = "visual-tests")]
                let services = if (11..=14).contains(&page) || matches!(page, 20 | 24) {
                    real.clone().unwrap_or(services)
                } else {
                    services
                };
                let dimensions = match page {
                    2 | 3 | 7..=10 | 53..=56 | 62 | 68 => crate::ui::preferences_size(),
                    _ => crate::ui::search_size(),
                };
                let bounds = cx.update(|cx| Bounds::centered(None, dimensions, cx));
                let options = WindowOptions {
                    window_bounds: Some(WindowBounds::Windowed(bounds)),
                    titlebar: None,
                    focus: false,
                    is_movable: true,
                    window_min_size: Some(size(px(314.), px(60.))),
                    ..Default::default()
                };
                let h = cx
                    .open_window(options, move |w, cx| {
                        let launch = Launch {
                            source: if pick { Source::Pick } else { Source::Input },
                            anchor: pick.then_some(CardAnchor::Word(Point::default())),
                            settings: matches!(page, 2 | 3 | 7..=10 | 53..=56 | 62 | 68),
                            updates: page == 62,
                            library: matches!(page, 7 | 8),
                            text: match page {
                                57..=61 => "name",
                                1 => "went",
                                4 => "colour",
                                11 => "morning",
                                12 => "light",
                                13 => "hello",
                                14 => "translate",
                                15 => "saw",
                                16 => "mornign",
                                24 => "how",
                                _ => "",
                            }
                            .into(),
                            ..Launch::default()
                        };
                        let view = cx.new(|cx| Panel::new(launch, tx, services, w, cx));
                        #[cfg(feature = "visual-tests")]
                        if sense_only {
                            view.update(cx, |p, cx| p.preview_sense(page, w, cx));
                        }
                        if voices_only {
                            view.update(cx, |p, cx| p.preview_speech(page, w, cx));
                        }
                        if matches!(page,19..=21|25..=28|51) {
                            view.update(cx, |p, cx| p.preview_sentence(page, w, cx));
                        }
                        if page == 24 {
                            view.update(cx, |p, cx| {
                                p.set_accent(light_dict::speech::AccentDisplay::Uk, cx)
                            });
                        }
                        if page == 11 {
                            view.update(cx, |p, cx| {
                                p.set_accent(light_dict::speech::AccentDisplay::Us, cx)
                            });
                        }
                        if matches!(page, 3 | 8 | 9 | 10) {
                            view.update(cx, |p, cx| p.preview_page(page, w, cx));
                        }
                        *weak.borrow_mut() = Some(view.downgrade());
                        cx.new(|cx| Root::new(view, w, cx))
                    })
                    .await
                    .expect("open smoke window");
                cx.background_executor()
                    .timer(Duration::from_millis(450))
                    .await;
                if (57..=61).contains(&page) {
                    h.update(cx, |_, _, cx| {
                        panel
                            .borrow()
                            .as_ref()
                            .unwrap()
                            .upgrade()
                            .unwrap()
                            .update(cx, |p, cx| p.preview_article(page, cx));
                    })
                    .unwrap();
                    cx.background_executor()
                        .timer(Duration::from_millis(450))
                        .await;
                }
                cx.update_window(h.into(), |_, w, cx| {
                    #[cfg(feature = "visual-tests")]
                    w.render_to_image()
                        .expect("render LightDict frame")
                        .save(format!("target/preview-{page}.png"))
                        .expect("save preview");
                    #[cfg(feature = "visual-tests")]
                    if matches!(page, 63 | 64 | 66) {
                        w.dispatch_keystroke(Keystroke::parse("enter").unwrap(), cx);
                    }
                    if (19..=51).contains(&page) {
                        let view = panel
                            .borrow()
                            .as_ref()
                            .unwrap()
                            .upgrade()
                            .expect("sentence");
                        assert_eq!(
                            view.read(cx).has_translation(),
                            matches!(page, 19 | 20 | 25 | 26 | 28 | 51)
                        );
                        if matches!(page, 21 | 27) {
                            view.read(cx).check_draft(cx);
                        }
                        let expected_width = f32::from(crate::ui::search_size().width);
                        assert!(
                            (f32::from(w.viewport_size().width) - expected_width).abs() < 1.0,
                            "unexpected width on page {page}: {:?}",
                            w.viewport_size()
                        );
                        if page == 24 {
                            assert_eq!(view.read(cx).current_entry().unwrap().word, "how");
                        }
                        if page == 26 {
                            w.dispatch_keystroke(Keystroke::parse("enter").unwrap(), cx);
                        }
                    }
                    if matches!(page, 7 | 8 | 24 | 25) {
                        w.dispatch_keystroke(Keystroke::parse("escape").unwrap(), cx);
                        assert!(
                            matches!(_rx.try_recv(), Ok(Command::Close)),
                            "Esc on page {page} should exit"
                        );
                    }
                    if page == 16 {
                        let v = panel
                            .borrow()
                            .as_ref()
                            .unwrap()
                            .upgrade()
                            .expect("unknown word");
                        assert!(v.read(cx).current_entry().is_none());
                    }
                    if (11..=15).contains(&page) {
                        let v = panel
                            .borrow()
                            .as_ref()
                            .unwrap()
                            .upgrade()
                            .expect("retain popup");
                        let hits = &v.read(cx).entries;
                        assert!(!hits.is_empty(), "look up preview page {page}");
                        if page == 11 {
                            assert_eq!(
                                hits[0].phrase.as_ref().map(|p| p.text.as_str()),
                                Some("good morning")
                            );
                        }
                        if page == 12 {
                            v.update(cx, |p, cx| {
                                p.toggle_definitions();
                                cx.notify()
                            });
                        }
                        if page == 15 {
                            assert!(v.read(cx).entries.len() >= 2);
                            assert!(
                                w.viewport_size().height < px(250.),
                                "short result should shrink"
                            );
                            v.update(cx, |p, cx| {
                                p.switch_entry(1);
                                assert_eq!(p.current_entry().unwrap().word, "see");
                                cx.notify()
                            });
                        }
                    }
                    if page == 1 {
                        let v = panel
                            .borrow()
                            .as_ref()
                            .unwrap()
                            .upgrade()
                            .expect("panel retained");
                        assert_eq!(
                            v.read(cx).entries.first().map(|e| e.word.as_str()),
                            Some("go")
                        );
                    }
                    if page == 9 {
                        let v = panel
                            .borrow()
                            .as_ref()
                            .unwrap()
                            .upgrade()
                            .expect("form retained");
                        v.update(cx, |p, cx| p.check_form(w, cx));
                    }
                    if page == 2 {
                        let v = panel
                            .borrow()
                            .as_ref()
                            .unwrap()
                            .upgrade()
                            .expect("settings retained");
                        let old = v.read(cx).config.shortcuts.clone();
                        v.update(cx, |p, cx| p.begin_recording(2, w, cx));
                        w.dispatch_keystroke(Keystroke::parse("ctrl-c").unwrap(), cx);
                        assert_eq!(v.read(cx).config.shortcuts, old, "copy stays available");
                        w.dispatch_keystroke(Keystroke::parse("escape").unwrap(), cx);
                        v.update(cx, |p, cx| p.begin_recording(3, w, cx));
                        w.dispatch_keystroke(Keystroke::parse("ctrl-alt-f7").unwrap(), cx);
                        assert_eq!(v.read(cx).config.selection_shortcut, "Ctrl+Alt+F7");
                        v.update(cx, |p, cx| p.begin_recording(0, w, cx));
                        w.dispatch_keystroke(Keystroke::parse("q").unwrap(), cx);
                        assert_eq!(v.read(cx).config.shortcuts, old);
                        w.dispatch_keystroke(Keystroke::parse("escape").unwrap(), cx);
                        w.dispatch_keystroke(Keystroke::parse("ctrl-shift-g").unwrap(), cx);
                        assert_eq!(v.read(cx).config.shortcuts, old);
                        v.update(cx, |p, cx| p.begin_recording(0, w, cx));
                        let duplicate = if cfg!(target_os = "macos") {
                            "ctrl-shift-a"
                        } else {
                            "alt-a"
                        };
                        w.dispatch_keystroke(Keystroke::parse(duplicate).unwrap(), cx);
                        assert_eq!(v.read(cx).config.shortcuts, old);
                        w.dispatch_keystroke(Keystroke::parse("ctrl-shift-g").unwrap(), cx);
                        assert_eq!(v.read(cx).config.shortcuts[0], "Ctrl+Shift+G");
                        v.update(cx, |p, cx| p.begin_recording(1, w, cx));
                    }
                    if page == 4 {
                        let v = panel
                            .borrow()
                            .as_ref()
                            .unwrap()
                            .upgrade()
                            .expect("result retained");
                        v.update(cx, |p, cx| p.show_settings(w, cx));
                    }
                })
                .expect("window stayed open");
                #[cfg(feature = "visual-tests")]
                if motion_only {
                    let view = panel.borrow().as_ref().unwrap().upgrade().unwrap();
                    let capture = std::env::var_os("LIGHTDICT_MOTION_TIMING").is_none();
                    let mut previous = 0.;
                    for step in 0..=if page == 67 { 6 } else { 5 } {
                        let before = h.update(cx, |_, w, cx| {
                            let count = view.read(cx).resize_stats().0;
                            view.update(cx, |p, cx| p.preview_motion(page, step, w, cx));
                            count
                        })
                        .unwrap();
                        let mut captures = Vec::new();
                        for wait in [60, 300] {
                            if page == 69 && step == 2 && wait == 300 {
                                // Reverse direction while the settings page is still opening.
                                break;
                            }
                            cx.background_executor()
                                .timer(Duration::from_millis(wait))
                                .await;
                            cx.update_window(h.into(), |_, w, cx| {
                                let [desired, footer, height, actual] = view.read(cx).scan_geometry(w);
                                let (count, active) = view.read(cx).resize_stats();
                                let changes = count - before;
                                let width = f32::from(w.viewport_size().width);
                                if page != 68 {
                                    eprintln!("{page}/{step} +{wait}ms: {width}x{height} footer={footer} target={desired} resizes={changes} active={active}");
                                }
                                if wait == 300 {
                                    assert!(!active);
                                    assert!(changes <= if page == 69 { 12 } else { 10 });
                                }
                                if page == 69 && wait == 300 {
                                    let target = if step % 2 == 0 {
                                        crate::ui::preferences_size()
                                    } else {
                                        crate::ui::search_size()
                                    };
                                    assert!((width - f32::from(target.width)).abs() < 2.);
                                    assert!((height - f32::from(target.height)).abs() < 2.);
                                    assert!((actual - height).abs() < 2.);
                                    if step >= 4 {
                                        assert!(changes <= 1);
                                    }
                                }
                                if page == 67 && wait == 300 {
                                    assert!(
                                        (height - desired).abs() < 2.
                                            && (height - actual).abs() < 2.
                                            && (height - footer).abs() < 2.
                                    );
                                    if step == 2 {
                                        assert!(f32::abs(previous - height) < 2.);
                                    }
                                    previous = height;
                                }
                                if capture && (page != 69 || step < 2) {
                                    captures.push((wait, w.render_to_image().unwrap()));
                                }
                            })
                            .unwrap();
                        }
                        for (wait, image) in captures {
                            image.save(format!("target/motion-{page}-{step}-{wait}.png")).unwrap();
                        }
                    }
                }
                #[cfg(feature = "visual-tests")]
                if matches!(page, 63 | 64 | 66) {
                    let view = panel.borrow().as_ref().unwrap().upgrade().unwrap();
                    cx.update_window(h.into(), |_, w, cx| {
                        view.read(cx).check_sense_preview(false, cx);
                        w.dispatch_keystroke(Keystroke::parse("escape").unwrap(), cx);
                        view.read(cx).check_sense_preview(true, cx);
                        assert!(_rx.try_recv().is_err());
                    })
                    .unwrap();
                }
                #[cfg(feature = "visual-tests")]
                if page == 0 {
                    click_preview(h, point(px(50.), px(116.)), cx).await;
                    assert!(matches!(_rx.try_recv(), Ok(Command::Region)));
                }
                #[cfg(feature = "visual-tests")]
                if page == 9 {
                    let view = panel.borrow().as_ref().unwrap().upgrade().unwrap();
                    let models = point(px(661.), px(293.));
                    cx.background_executor()
                        .timer(Duration::from_millis(200))
                        .await;
                    click_preview(h, models, cx).await;
                    save_preview(h, 40, cx).await;
                    cx.update_window(h.into(), |_, w, cx| {
                        assert!(view.read(cx).model_menu_open());
                        w.dispatch_keystroke(Keystroke::parse("down").unwrap(), cx);
                        w.dispatch_keystroke(Keystroke::parse("enter").unwrap(), cx);
                    })
                    .unwrap();
                    save_preview(h, 41, cx).await;
                    cx.update_window(h.into(), |_, _, cx| {
                        assert!(!view.read(cx).model_menu_open());
                        view.read(cx).check_chosen_model("deepseek-reasoner", cx);
                    })
                    .unwrap();
                    click_preview(h, models, cx).await;
                    cx.update_window(h.into(), |_, w, cx| {
                        assert!(view.read(cx).model_menu_open());
                        w.dispatch_keystroke(Keystroke::parse("escape").unwrap(), cx);
                    })
                    .unwrap();
                    cx.update_window(h.into(), |_, _, cx| {
                        assert!(!view.read(cx).model_menu_open());
                        view.read(cx).check_chosen_model("deepseek-reasoner", cx);
                    })
                    .unwrap();
                    assert!(_rx.is_empty());
                    cx.background_executor()
                        .timer(Duration::from_millis(120))
                        .await;
                    click_preview(h, models, cx).await;
                    cx.update_window(h.into(), |_, w, cx| {
                        view.update(cx, |p, cx| p.preview_filter(w, cx));
                    })
                    .unwrap();
                    save_preview(h, 42, cx).await;
                    click_preview(h, point(px(479.), px(378.)), cx).await;
                    cx.update_window(h.into(), |_, _, cx| {
                        assert!(!view.read(cx).model_menu_open());
                        view.read(cx).check_chosen_model("deepseek-chat", cx);
                    })
                    .unwrap();
                }
                #[cfg(feature = "visual-tests")]
                if page == 28 {
                    let view = panel.borrow().as_ref().unwrap().upgrade().unwrap();
                    check_appearance(h, &view, cx).await;
                    check_title_bar(h, &view, cx).await;
                    assert!(
                        _rx.is_empty(),
                        "Escape should only dismiss the direction menu"
                    );
                }
                #[cfg(feature = "visual-tests")]
                if matches!(page, 7 | 8 | 11 | 24 | 25) {
                    let pos = cx
                        .update_window(h.into(), |_, w, _| {
                            let size = w.viewport_size();
                            match page {
                                7 | 8 => point(size.width - px(45.), px(32.)),
                                _ => point(size.width - px(36.), size.height - px(24.)),
                            }
                        })
                        .unwrap();
                    click_preview(h, pos, cx).await;
                    assert!(
                        matches!(_rx.try_recv(), Ok(Command::Close)),
                        "clicking close on page {page} should exit"
                    );
                }
                if page == 26 {
                    cx.background_executor()
                        .timer(Duration::from_millis(160))
                        .await;
                    cx.update_window(h.into(), |_, w, cx| {
                        let view = panel.borrow().as_ref().unwrap().upgrade().unwrap();
                        assert!(
                            view.read(cx).has_translation(),
                            "unchanged Enter retains the translation"
                        );
                        w.dispatch_keystroke(Keystroke::parse("end").unwrap(), cx);
                        w.dispatch_keystroke(Keystroke::parse("backspace").unwrap(), cx);
                    })
                    .unwrap();
                    cx.background_executor()
                        .timer(Duration::from_millis(300))
                        .await;
                    cx.update_window(h.into(), |_, w, cx| {
                        let view = panel.borrow().as_ref().unwrap().upgrade().unwrap();
                        view.read(cx).check_draft(cx);
                        assert!(
                            (f32::from(w.viewport_size().width)
                                - f32::from(crate::ui::search_size().width))
                            .abs()
                                < 1.
                        );
                        #[cfg(feature = "visual-tests")]
                        w.render_to_image()
                            .unwrap()
                            .save("target/preview-26.png")
                            .unwrap();
                        w.dispatch_keystroke(Keystroke::parse("shift-enter").unwrap(), cx);
                    })
                    .unwrap();
                    cx.background_executor()
                        .timer(Duration::from_millis(100))
                        .await;
                    cx.update_window(h.into(), |_, _, cx| {
                        panel
                            .borrow()
                            .as_ref()
                            .unwrap()
                            .upgrade()
                            .unwrap()
                            .read(cx)
                            .check_newline(cx);
                    })
                    .unwrap();
                    cx.update_window(h.into(), |_, w, cx| {
                        let select_all = if cfg!(target_os = "macos") {
                            "cmd-a"
                        } else {
                            "ctrl-a"
                        };
                        for key in [select_all, "h", "o", "w", "enter"] {
                            w.dispatch_keystroke(Keystroke::parse(key).unwrap(), cx);
                        }
                    })
                    .unwrap();
                    cx.background_executor()
                        .timer(Duration::from_millis(480))
                        .await;
                    cx.update_window(h.into(), |_, w, cx| {
                        let view = panel.borrow().as_ref().unwrap().upgrade().unwrap();
                        assert_eq!(
                            view.read(cx)
                                .current_entry()
                                .expect("lookup after replacing the sentence")
                                .word,
                            "how"
                        );
                        assert!(
                            (f32::from(w.viewport_size().width - crate::ui::search_size().width))
                                .abs()
                                < 1.
                        );
                    })
                    .unwrap();
                }
                if page == 4 {
                    use light_dict::speech::{Accent, AccentDisplay};
                    let v = panel
                        .borrow()
                        .as_ref()
                        .unwrap()
                        .upgrade()
                        .expect("result retained");
                    cx.background_executor()
                        .timer(Duration::from_millis(240))
                        .await;
                    cx.update(|cx| v.update(cx, |p, cx| p.set_accent(AccentDisplay::Uk, cx)));
                    cx.background_executor()
                        .timer(Duration::from_millis(350))
                        .await;
                    cx.update_window(h.into(), |_, w, cx| {
                        w.dispatch_keystroke(Keystroke::parse("escape").unwrap(), cx);
                        assert_eq!(v.read(cx).config.accents(), [Accent::Uk]);
                        assert_eq!(v.read(cx).entries[0].word, "color");
                    })
                    .expect("return to results");
                }
                #[cfg(feature = "visual-tests")]
                if matches!(page, 2 | 4 | 12 | 15) {
                    cx.background_executor()
                        .timer(Duration::from_millis(350))
                        .await;
                    let preview = match page {
                        2 => 5,
                        4 => 6,
                        12 => 17,
                        _ => 18,
                    };
                    cx.update_window(h.into(), |_, w, _| {
                        w.render_to_image()
                            .expect("render updated frame")
                            .save(format!("target/preview-{preview}.png"))
                            .expect("save updated preview");
                    })
                    .expect("window stayed open");
                }
                #[cfg(feature = "visual-tests")]
                if matches!(page, 20 | 21) {
                    let view = panel
                        .borrow()
                        .as_ref()
                        .unwrap()
                        .upgrade()
                        .expect("sentence");
                    h.update(cx, |root, w, cx| {
                        view.update(cx, |p, cx| p.activation_changed(false, w, cx));
                        assert_eq!(view.read(cx).has_translation(), page == 20);
                        assert!(!dismiss_lookup(root, cx));
                        view.update(cx, |p, cx| p.activation_changed(true, w, cx));
                    })
                    .expect("retained after focus loss");
                    let (pos, before_click) = cx
                        .update_window(h.into(), |_, w, cx| {
                            let pos = view.read(cx).preview_pointer(cx);
                            w.simulate_mouse_move(pos, cx);
                            (pos, view.read(cx).input_selection(cx))
                        })
                        .unwrap();
                    for step in 22..=23 {
                        cx.background_executor()
                            .timer(Duration::from_millis(380))
                            .await;
                        cx.update_window(h.into(), |_, w, cx| {
                            if page == 20 {
                                w.render_to_image()
                                    .expect("render sentence")
                                    .save(format!("target/preview-{step}.png"))
                                    .unwrap();
                            }
                            view.read(cx).check_word_preview(step == 23, cx);
                            assert_eq!(
                                view.read(cx).input_selection(cx),
                                before_click,
                                "lookup must leave the caret alone"
                            );
                            if step == 22 {
                                let modifiers = Modifiers {
                                    alt: true,
                                    ..Default::default()
                                };
                                w.dispatch_event(
                                    PlatformInput::MouseDown(MouseDownEvent {
                                        position: pos,
                                        button: MouseButton::Left,
                                        modifiers,
                                        click_count: 1,
                                        first_mouse: false,
                                    }),
                                    cx,
                                );
                                w.dispatch_event(
                                    PlatformInput::MouseUp(MouseUpEvent {
                                        position: pos,
                                        button: MouseButton::Left,
                                        modifiers,
                                        click_count: 1,
                                    }),
                                    cx,
                                );
                            } else {
                                w.dispatch_keystroke(Keystroke::parse("escape").unwrap(), cx);
                                view.read(cx).check_sentence_return();
                                w.dispatch_keystroke(Keystroke::parse("escape").unwrap(), cx);
                                assert!(matches!(_rx.try_recv(), Ok(Command::Close)));
                            }
                        })
                        .unwrap();
                    }
                    h.update(cx, |root, w, cx| {
                        let modifiers = Modifiers {
                            alt: true,
                            ..Default::default()
                        };
                        w.dispatch_event(
                            PlatformInput::MouseDown(MouseDownEvent {
                                position: pos,
                                button: MouseButton::Left,
                                modifiers,
                                click_count: 1,
                                ..Default::default()
                            }),
                            cx,
                        );
                        view.update(cx, |p, cx| p.activation_changed(false, w, cx));
                        assert!(dismiss_lookup(root, cx));
                        view.read(cx).check_sentence_return();
                    })
                    .expect("background Escape returns to sentence");
                }
                #[cfg(feature = "visual-tests")]
                if let Some(preview) = match page {
                    24 => Some(32),
                    3 => Some(34),
                    7 => Some(35),
                    10 => Some(36),
                    51 => Some(52),
                    _ => None,
                } {
                    let view = panel.borrow().as_ref().unwrap().upgrade().unwrap();
                    cx.update_window(h.into(), |_, w, cx| {
                        view.update(cx, |p, cx| {
                            p.set_appearance(light_dict::settings::Appearance::Dark, w, cx)
                        });
                        w.simulate_mouse_move(point(px(8.), px(70.)), cx);
                    })
                    .unwrap();
                    save_preview(h, preview, cx).await;
                }
                h.update(cx, |_, w, _| w.remove_window())
                    .expect("close smoke window");
            }
            cx.update(|cx| cx.quit());
        })
        .detach();
    });
}
