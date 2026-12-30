use crate::ui::Panel;
use async_channel::Sender;
use global_hotkey::{
    GlobalHotKeyEvent, GlobalHotKeyManager, HotKeyState,
    hotkey::{Code, HotKey},
};
use gpui::{prelude::*, *};
use gpui_component::Root;
use light_dict::catalog::{Book, Download, Library};
use light_dict::{
    Result, clipboard,
    hotkeys::{Keys, check_bindings, validate},
    pick::Point,
    platform::{Gesture, native},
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
    Clipboard,
    Region,
    Quit,
    Close,
    Key(GlobalHotKeyEvent),
    Gesture(Gesture),
    Captured(u64, Source, Option<Point>, Result<String>),
    Edit(String, Option<String>),
}
pub struct Launch {
    pub source: Source,
    pub text: String,
    pub notice: String,
    pub settings: bool,
    pub library: bool,
    pub point: Option<Point>,
    pub context: Option<String>,
}
impl Default for Launch {
    fn default() -> Self {
        Self {
            source: Source::Input,
            text: String::new(),
            notice: String::new(),
            settings: false,
            library: false,
            point: None,
            context: None,
        }
    }
}
#[derive(Default)]
pub struct Services {
    pub preview: bool,
    db: OnceLock<Result<Mutex<Library>>>,
    transfer: Mutex<Option<Arc<Download>>>,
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
    pub fn download(self: &Arc<Self>, book: Book) -> Result<()> {
        if self.preview {
            return Err("预览模式不下载词典");
        }
        let mut current = self.transfer.lock().unwrap();
        if current.as_ref().is_some_and(|t| t.result().is_none()) {
            return Err("请等当前词典下载完成");
        }
        if self.library()?.installed(book) {
            return Err("词典已安装");
        }
        let job = Arc::new(Download::new(book));
        *current = Some(job.clone());
        let services = self.clone();
        std::thread::spawn(move || {
            let result = (|| {
                let dir = light_dict::data_dir()?.join("dictionaries");
                let staged = services.runtime()?.block_on(job.fetch(&dir))?;
                if job.cancelled() {
                    return Err("已取消下载");
                }
                services.library()?.install(staged)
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
        ("search", "搜索单词或句子"),
        ("region", "框选识别"),
        ("library", "我的词典"),
        ("settings", "设置"),
        ("exit", "退出轻词"),
    ] {
        menu.append(&MenuItem::with_id(id, title, true, None))
            .ok()?;
    }
    MenuEvent::set_event_handler(Some(move |ev: MenuEvent| {
        let _ = tx.try_send(match ev.id.0.as_str() {
            "search" => Command::Search,
            "region" => Command::Region,
            "settings" => Command::Settings,
            "library" => Command::Library,
            "exit" => Command::Quit,
            _ => return,
        });
    }));
    let mut rgba = Vec::new();
    for y in 0i32..32 {
        for x in 0i32..32 {
            let edge = (x - 15).abs().saturating_sub(9).max(0).pow(2)
                + (y - 15).abs().saturating_sub(9).max(0).pow(2)
                > 36;
            let page = (6..26).contains(&x) && (7..23).contains(&y) && x != 15 && x != 16;
            rgba.extend_from_slice(if edge {
                &[0, 0, 0, 0]
            } else if page {
                &[245, 255, 251, 255]
            } else {
                &[18, 102, 218, 255]
            });
        }
    }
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

/// While a shortcut row has focus, even a previous binding such as Alt+C must
/// reach the recorder without dispatching an application command.
pub struct Recording {
    system: Option<SystemKeys>,
    previous: Vec<(HotKey, usize)>,
}
fn active_slots(keys: &[(HotKey, usize)]) -> [bool; 3] {
    std::array::from_fn(|i| keys.iter().any(|&(_, slot)| slot == i))
}
impl Recording {
    pub fn active(cx: &App, recording: Option<&Self>) -> [bool; 3] {
        if let Some(r) = recording
            && r.system.is_some()
        {
            return active_slots(&r.previous);
        }
        cx.try_global::<SystemKeys>()
            .map(|s| active_slots(&s.0.borrow().active))
            .unwrap_or([true; 3])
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
    fn bind(&mut self, s: &Settings, previous: [bool; 3], edited: Option<usize>) -> Result<()> {
        validate(&s.shortcuts.each_ref().map(String::as_str))?;
        self.suspend();
        for (i, name) in s.shortcuts.iter().enumerate() {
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
            _ => Command::Clipboard,
        })
    }
}
impl Drop for Bindings {
    fn drop(&mut self) {
        self.arm(false);
        self.suspend();
    }
}

pub fn run() {
    gpui_platform::application().run(|cx| {
        gpui_component::init(cx);
        gpui_component::Theme::change(gpui_component::ThemeMode::Light, None, cx);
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
                    .bind(&Settings::load(&light_dict::data_dir()?)?, [false; 3], None)
            })
            .err();
        if let Err(e) = &hook {
            warning = Some(*e)
        }
        if tray.is_none() {
            warning = Some("托盘不可用，关闭窗口将退出程序")
        }
        if warning.is_some() || !std::env::args_os().any(|a| a == "--tray") {
            let _ = tx.try_send(Command::Search);
        }
        let services = Arc::new(Services::default());
        cx.spawn(async move |cx| {
            let _tray = tray;
            let mut window: Option<WindowHandle<Root>> = None;
            let mut serial = 0u64;
            let current = Arc::new(AtomicU64::new(0));
            let mut transient = false;
            while let Ok(mut cmd) = rx.recv().await {
                if let Command::Key(e) = cmd {
                    let Some(c) = bindings.as_ref().and_then(|b| b.0.borrow_mut().event(e)) else {
                        continue;
                    };
                    cmd = c;
                }
                if let Command::Captured(n, ..) = cmd
                    && n != serial
                {
                    continue;
                }
                if matches!(cmd, Command::Gesture(Gesture::Dismiss)) && !transient {
                    continue;
                }
                if let Some(old) = window.take() {
                    let _ = old.update(cx, |_, w, _| w.remove_window());
                }
                native::forget_card();
                let _ = native::select(false);
                serial += 1;
                current.store(serial, Ordering::Release);
                transient = false;
                if let Some(b) = &bindings {
                    b.0.borrow_mut().arm(false);
                }
                let mut launch = Launch::default();
                match cmd {
                    Command::Search => {}
                    Command::Edit(s, context) => {
                        launch.text = s;
                        launch.context = context;
                    }
                    Command::Quit => {
                        cx.update(|cx| cx.quit());
                        break;
                    }
                    Command::Close | Command::Gesture(Gesture::Dismiss) => continue,
                    Command::Settings => launch.settings = true,
                    Command::Library => {
                        launch.settings = true;
                        launch.library = true
                    }
                    Command::Clipboard => {
                        launch.source = Source::Clipboard;
                        match clipboard::read_text_once(native::clipboard) {
                            Ok(text) => launch.text = text,
                            Err(e) => launch.notice = e.into(),
                        }
                    }
                    Command::Region => {
                        match hook
                            .as_ref()
                            .map_err(|e| *e)
                            .and_then(|_| native::select(true))
                        {
                            Ok(()) => {
                                transient = true;
                                if let Some(b) = &bindings {
                                    b.0.borrow_mut().arm(true)
                                }
                                continue;
                            }
                            Err(e) => launch.notice = e.into(),
                        }
                    }
                    Command::Gesture(g) => {
                        let (source, point) = match g {
                            Gesture::Pick(p) => (Source::Pick, Some(p)),
                            Gesture::Region(_) => (Source::Region, None),
                            _ => continue,
                        };
                        transient = true;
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
                            let text = native::recognize(g, id, &current);
                            let _ =
                                sender.send_blocking(Command::Captured(id, source, point, text));
                        });
                        continue;
                    }
                    Command::Captured(_, src, point, text) => {
                        launch.source = src;
                        launch.point = point;
                        transient = point.is_some();
                        if let Some(b) = &bindings {
                            b.0.borrow_mut().arm(transient)
                        }
                        match text {
                            Ok(s) => launch.text = s,
                            Err(e) => launch.notice = e.into(),
                        }
                    }
                    Command::Key(_) => continue,
                }
                if let Some(msg) = warning.take() {
                    launch.notice = msg.into()
                }
                let point = launch.point;
                let size = if launch.settings {
                    crate::ui::preferences_size()
                } else if point.is_some() {
                    size(px(416.), px(245.))
                } else {
                    crate::ui::search_size(!launch.text.is_empty())
                };
                let bounds = cx.update(|cx| Bounds::centered(None, size, cx));
                let options = WindowOptions {
                    window_bounds: Some(WindowBounds::Windowed(bounds)),
                    titlebar: None,
                    focus: point.is_none(),
                    kind: if point.is_some() {
                        WindowKind::PopUp
                    } else {
                        WindowKind::Normal
                    },
                    window_min_size: Some(gpui::size(px(396.), px(212.))),
                    is_resizable: point.is_none(),
                    ..Default::default()
                };
                let sender = tx.clone();
                let services = services.clone();
                window = cx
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
                            cx.activate(true);
                            w.activate_window();
                        }
                    });
                }
            }
        })
        .detach();
    });
}

/// Exercise real GPUI frames and the background SQLite lookup without activating
/// any system shortcuts, clipboard access, capture or translation service.
pub fn smoke_test() {
    use std::time::Duration;
    gpui_platform::application().run(|cx| {
        gpui_component::init(cx);
        gpui_component::Theme::change(gpui_component::ThemeMode::Light, None, cx);
        cx.set_quit_mode(QuitMode::Explicit);
        let services = Arc::new(Services {
            preview: true,
            ..Services::default()
        });
        let isolated = tempfile::tempdir().expect("temporary library");
        let _ = services
            .db
            .set(Library::open(isolated.path().to_owned(), None).map(Mutex::new));
        cx.spawn(async move |cx| {
            let _isolated = isolated;
            for page in [0, 1, 2, 3, 4, 7, 8, 9, 10] {
                let panel = Rc::new(RefCell::new(None));
                let weak = panel.clone();
                let (tx, _rx) = async_channel::bounded(4);
                let services = services.clone();
                let dimensions = match page {
                    1 => size(px(416.), px(245.)),
                    2 | 3 | 7..=10 => crate::ui::preferences_size(),
                    _ => crate::ui::search_size(page == 4),
                };
                let bounds = cx.update(|cx| Bounds::centered(None, dimensions, cx));
                let options = WindowOptions {
                    window_bounds: Some(WindowBounds::Windowed(bounds)),
                    titlebar: None,
                    focus: false,
                    ..Default::default()
                };
                let h = cx
                    .open_window(options, move |w, cx| {
                        let launch = Launch {
                            source: if page == 1 {
                                Source::Pick
                            } else {
                                Source::Input
                            },
                            point: (page == 1).then_some(Point::default()),
                            settings: matches!(page, 2 | 3 | 7..=10),
                            library: matches!(page, 7 | 8),
                            text: if page == 4 {
                                "colour".into()
                            } else if page == 1 {
                                "went".into()
                            } else {
                                String::new()
                            },
                            ..Launch::default()
                        };
                        let view = cx.new(|cx| Panel::new(launch, tx, services, w, cx));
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
                cx.update_window(h.into(), |_, w, cx| {
                    #[cfg(feature = "visual-tests")]
                    w.render_to_image()
                        .expect("render LightDict frame")
                        .save(format!("target/preview-{page}.png"))
                        .expect("save preview");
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
                if matches!(page, 2 | 4) {
                    cx.background_executor()
                        .timer(Duration::from_millis(350))
                        .await;
                    let preview = if page == 2 { 5 } else { 6 };
                    cx.update_window(h.into(), |_, w, _| {
                        w.render_to_image()
                            .expect("render updated frame")
                            .save(format!("target/preview-{preview}.png"))
                            .expect("save updated preview");
                    })
                    .expect("window stayed open");
                }
                h.update(cx, |_, w, _| w.remove_window())
                    .expect("close smoke window");
            }
            cx.update(|cx| cx.quit());
        })
        .detach();
    });
}
