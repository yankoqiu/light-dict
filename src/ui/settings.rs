use super::*;
mod models;
mod services;
mod speech;
use crate::app::Recording;
use gpui_component::{
    Sizable as _,
    color_picker::{ColorPicker, ColorPickerState},
    input::Input,
};
use light_dict::{
    budget::{Limit, Unit, month},
    credentials::{Secrets, update_key},
    settings::{CHAT_PRESETS, DEEPL_PRO, Kind, Profile, chat},
};
use light_dict::{hotkeys::Chord, speech::AccentDisplay};
use models::ModelPicker;
pub(super) use speech::VoiceEditor;
type Field = Entity<InputState>;
fn field(
    value: &str,
    hint: &'static str,
    masked: bool,
    w: &mut Window,
    cx: &mut Context<Panel>,
) -> Field {
    cx.new(|cx| {
        InputState::new(w, cx)
            .placeholder(hint)
            .default_value(value.to_owned())
            .masked(masked)
    })
}
fn value(input: &Field, cx: &App) -> String {
    input.read(cx).value().trim().to_owned()
}

fn segmented<T: Copy + Eq + 'static>(
    id: &'static str,
    choices: [(T, &'static str); 3],
    selected: T,
    motion: bool,
    cx: &Context<Panel>,
    on_select: fn(&mut Panel, T, &mut Window, &mut Context<Panel>),
) -> Div {
    let c = palette(cx);
    const WIDTH: f32 = 66.;
    let index = choices
        .iter()
        .position(|(a, _)| selected == *a)
        .unwrap_or(2);
    let left = 3. + index as f32 * WIDTH;
    let marker = div()
        .absolute()
        .top(px(3.))
        .w(px(WIDTH))
        .h(px(27.))
        .rounded(px(6.))
        .bg(rgb(c.raised))
        .shadow_sm();
    let marker = motion::glide(marker, id, left, motion, |v, x| v.left(px(x)));
    row()
        .relative()
        .gap_0()
        .p(px(3.))
        .rounded_lg()
        .bg(rgb(c.soft))
        .child(marker)
        .children(choices.map(|(a, label)| {
            row()
                .justify_center()
                .id(label)
                .cursor_pointer()
                .w(px(WIDTH))
                .h(px(27.))
                .text_size(px(12.))
                .text_color(rgb(if selected == a { c.ink } else { c.muted }))
                .hover(move |v| v.text_color(rgb(c.accent)))
                .child(label)
                .on_click(cx.listener(move |p, _, w, cx| on_select(p, a, w, cx)))
        }))
}

const SWATCHES: [(u32, &str); 6] = [
    (light_dict::settings::OCEAN_BLUE, "海蓝 · 默认"),
    (0x079897, "青碧"),
    (0x38a26d, "松绿"),
    (0x8056df, "鸢尾紫"),
    (0xdc527b, "玫瑰"),
    (0xe68134, "琥珀"),
];

fn color_choices(picker: &Entity<ColorPickerState>, current: u32, cx: &Context<Panel>) -> Div {
    let c = palette(cx);
    row()
        .gap_1()
        .children(SWATCHES.map(|(color, name)| {
            let selected = current == color;
            row()
                .id(name)
                .size(px(27.))
                .justify_center()
                .rounded_full()
                .cursor_pointer()
                .border_2()
                .border_color(rgb(if selected { c.accent } else { c.paper }))
                .hover(move |r| r.bg(rgb(c.tint)))
                .tooltip(move |w, cx| gpui_component::tooltip::Tooltip::new(name).build(w, cx))
                .child(
                    row()
                        .size(px(19.))
                        .rounded_full()
                        .justify_center()
                        .bg(rgb(color))
                        .when(selected, |v| {
                            v.child(icon(Glyph::Check, 13., theme::check_color(color)))
                        }),
                )
                .on_click(cx.listener(move |p, _, w, cx| {
                    p.editing()
                        .color
                        .update(cx, |picker, cx| picker.set_value(rgb(color), w, cx));
                }))
        }))
        .child(div().mx_1p5().w(px(1.)).h(px(16.)).bg(rgb(c.line)))
        .child(
            row()
                .text_size(px(12.))
                .text_color(rgb(c.muted))
                .cursor_pointer()
                .child(
                    ColorPicker::new(picker)
                        .with_size(gpui_component::Size::Small)
                        .featured_colors(
                            SWATCHES
                                .into_iter()
                                .map(|(color, _)| rgb(color).into())
                                .collect(),
                        )
                        .anchor(Anchor::TopRight)
                        .label("自定义")
                        .accessibility_label("自定义主题色"),
                ),
        )
}

pub(super) struct Editor {
    test_result: Option<Result<()>>,
    models: ModelPicker,
    color: Entity<ColorPickerState>,
    _changes: Vec<Subscription>,
    pub(super) focus: FocusHandle,
    pub(super) form_open: bool,
    attempted: bool,
    focused: Option<EntityId>,
    recording: Option<(usize, Recording)>,
    held: Chord,
    profile: Profile,
    url: Field,
    extra: Field,
    key: Field,
    max: Field,
    monthly: bool,
    unit: Unit,
    translate: bool,
    learn: bool,
    usage: String,
    confirm_delete: bool,
    show_usage: bool,
}
impl Editor {
    pub(super) fn new(s: &Settings, w: &mut Window, cx: &mut Context<Panel>) -> Self {
        let p = s
            .profiles
            .first()
            .cloned()
            .unwrap_or_else(|| Profile::preset(Kind::Azure));
        let mut editor = Self::edit(s, p, w, cx);
        editor.form_open = false;
        editor
    }
    fn usage_text(id: &str, monthly: bool) -> String {
        light_dict::data_dir()
            .and_then(|d| Ledger::new(&d).usage(id, monthly.then_some(month().as_str())))
            .map(|u| {
                format!(
                    "{}估算   {} 次  ·  {} 字符  ·  {} 已报告 Token  ·  {} 次未确认",
                    if monthly { "本月" } else { "累计" },
                    u.calls,
                    u.chars,
                    u.tokens,
                    u.uncertain
                )
            })
            .unwrap_or_else(str::to_owned)
    }
    fn edit(s: &Settings, p: Profile, w: &mut Window, cx: &mut Context<Panel>) -> Self {
        let l = p.limit.unwrap_or(Limit {
            unit: Unit::Requests,
            monthly: true,
            max: 0,
        });
        let usage = if s.profiles.iter().any(|v| v.id == p.id) {
            Self::usage_text(&p.id, l.monthly)
        } else {
            String::new()
        };
        let url = field(&p.base_url, "https://…", false, w, cx);
        let extra = field(
            if p.kind == Kind::Chat {
                &p.model
            } else {
                &p.app_id
            },
            match p.kind {
                Kind::Chat => "获取后选择，或手动填写模型名称",
                Kind::Azure => "如 eastasia，全球资源可留空",
                Kind::Baidu => "百度翻译控制台中的 APP ID",
                _ => "",
            },
            false,
            w,
            cx,
        );
        let key = field(
            "",
            if p.credential_ref.is_some() {
                "留空保留已保存的密钥"
            } else {
                "粘贴服务商提供的密钥"
            },
            true,
            w,
            cx,
        );
        let max = field(
            &if l.max > 0 {
                l.max.to_string()
            } else {
                String::new()
            },
            "不限制",
            false,
            w,
            cx,
        );
        let mut changes: Vec<_> = [&url, &extra, &key, &max]
            .into_iter()
            .map(|field| {
                cx.subscribe_in(field, w, |panel, field, event: &InputEvent, w, cx| {
                    if !panel.editor.as_ref().is_some_and(|e| e.form_open) {
                        return;
                    }
                    match event {
                        InputEvent::Focus => {
                            panel.editing().focused = Some(field.entity_id());
                            cx.notify()
                        }
                        InputEvent::Blur => {
                            if panel.editing().focused == Some(field.entity_id()) {
                                panel.editing().focused = None;
                            }
                            cx.notify()
                        }
                        InputEvent::Change => {
                            panel.reset_test();
                            let e = panel.editing();
                            if e.profile.kind == Kind::Chat && (field == &e.url || field == &e.key)
                            {
                                // A draft key belongs only to the address where it was typed.
                                if field == &e.url && !e.key.read(cx).value().is_empty() {
                                    e.key.update(cx, |v, cx| v.set_value("", w, cx));
                                }
                                panel.invalidate_models(cx);
                            }
                            panel.notice.clear();
                            cx.notify()
                        }
                        InputEvent::PressEnter { .. } if !field.read(cx).is_composing() => {
                            panel.next_field(field, w, cx)
                        }
                        _ => {}
                    }
                })
            })
            .collect();
        let color = cx.new(|cx| ColorPickerState::new(w, cx).default_value(rgb(s.theme_color)));
        // The picker also notifies on hover. Preview slider changes live, and
        // persist the final RGB value just once when the popover closes.
        let mut previous = (s.theme_color, false);
        changes.push(cx.observe_in(&color, w, move |panel, picker, w, cx| {
            let state = picker.read(cx);
            let Some(value) = state.value() else { return };
            let open = state.is_open();
            let color = theme::swatch_rgb(value, palette(cx).paper);
            if (color, open) == previous {
                return;
            }
            previous = (color, open);
            if open {
                theme::preview(panel.config.appearance, color, w, cx);
                return;
            }
            if color != panel.config.theme_color {
                panel.preference(cx, |s| s.theme_color = color);
            }
            theme::apply(&panel.config, w, cx);
            let saved = panel.config.theme_color;
            if color != saved || value.a < 1. {
                picker.update(cx, |state, cx| state.set_value(rgb(saved), w, cx));
            }
        }));
        Self {
            test_result: None,
            models: ModelPicker::new(w, cx, &mut changes),
            color,
            _changes: changes,
            focus: cx.focus_handle(),
            form_open: true,
            attempted: false,
            focused: None,
            recording: None,
            held: Chord::default(),
            url,
            extra,
            key,
            max,
            unit: l.unit,
            monthly: l.monthly,
            translate: s.translation_profile.as_ref() == Some(&p.id),
            learn: s.learning_profile.as_ref() == Some(&p.id),
            profile: p,
            usage,
            confirm_delete: false,
            show_usage: false,
        }
    }
    fn draft(&self, cx: &App) -> Profile {
        let mut p = self.profile.clone();
        p.limit = value(&self.max, cx).parse().ok().map(|max| Limit {
            max,
            monthly: self.monthly,
            unit: self.unit,
        });
        p.base_url = value(&self.url, cx);
        if p.kind == Kind::Chat {
            p.model = value(&self.extra, cx)
        } else {
            p.app_id = value(&self.extra, cx)
        }
        p
    }
    pub(super) fn general(&self, s: &Settings, startup: Result<bool>, cx: &Context<Panel>) -> Div {
        let c = palette(cx);
        let recording = self.recording.as_ref().map(|r| r.0);
        let registered = Recording::active(cx, self.recording.as_ref().map(|r| &r.1));
        let bindings = s.bindings();
        let mut rows = well(cx);
        for (i, (glyph, title, hint)) in [
            (Glyph::Search, "打开搜索", "手动输入"),
            (Glyph::Scan, "框选识别", "拖动框选"),
            (Glyph::Clipboard, "查询剪贴板", "先复制，再查询"),
            (Glyph::Selection, "选中查词", "选中文字后直接查询"),
        ]
        .into_iter()
        .enumerate()
        {
            let active = recording == Some(i);
            let target = row()
                .id(("key", i))
                .justify_between()
                .h(px(38.))
                .cursor_pointer()
                .rounded_md()
                .px_3()
                .when(active, |v| {
                    v.bg(rgb(c.tint))
                        .on_mouse_down_out(cx.listener(|p, _, _, cx| p.cancel_recording(cx)))
                })
                .when(!active, |v| v.hover(move |s| s.bg(rgb(c.soft))))
                .child(
                    row()
                        .gap_3()
                        .child(icon(glyph, 17., if active { c.accent } else { c.muted }))
                        .child(title)
                        .when(!active && registered[i], |r| {
                            r.child(
                                small(cx, hint)
                                    .whitespace_nowrap()
                                    .overflow_hidden()
                                    .text_ellipsis(),
                            )
                        })
                        .when(!active && !registered[i], |r| {
                            r.child(small(cx, "未生效").text_color(rgb(c.danger)))
                        }),
                )
                .when(active, |v| {
                    let held = self.held.modifiers();
                    v.child(
                        row()
                            .child(icon(Glyph::Keyboard, 18., c.accent))
                            .when(!held.is_empty(), |v| v.child(keycaps(cx, &held)))
                            .child(
                                small(
                                    cx,
                                    if held.is_empty() {
                                        "请按下组合键…"
                                    } else {
                                        "…"
                                    },
                                )
                                .text_color(rgb(c.accent)),
                            ),
                    )
                })
                .when(!active, |v| v.child(keycaps(cx, &bindings[i])))
                .on_click(cx.listener(move |p, _, w, cx| {
                    if active {
                        p.cancel_recording(cx)
                    } else {
                        p.begin_recording(i, w, cx)
                    }
                }));
            if i > 0 {
                rows = rows.child(rule(cx))
            }
            rows = rows.child(target);
        }
        let appearance = segmented(
            "appearance-position",
            [
                (Appearance::System, "跟随系统"),
                (Appearance::Light, "浅色"),
                (Appearance::Dark, "深色"),
            ],
            s.appearance,
            s.motion,
            cx,
            Panel::set_appearance,
        );
        let accents = segmented(
            "accent-position",
            [
                (AccentDisplay::Uk, "英式"),
                (AccentDisplay::Us, "美式"),
                (AccentDisplay::Both, "英美"),
            ],
            s.accent_display,
            s.motion,
            cx,
            |p, a, _, cx| p.set_accent(a, cx),
        );
        let motion = toggle("motion", s.motion, s.motion, cx, |p, cx| {
            p.preference(cx, |s| s.motion = !s.motion)
        });
        let pref_row = |g, title: &'static str| {
            row()
                .gap_3()
                .px_3()
                .h(px(40.))
                .child(icon(g, 18., c.accent))
                .child(div().flex_1().child(title))
        };
        let startup_row = pref_row(Glyph::Power, "开机自启");
        let startup_row = match startup {
            Ok(on) => startup_row
                .child(small(cx, "登录后在后台运行"))
                .child(toggle("startup", on, s.motion, cx, Panel::toggle_startup)),
            Err(message) => startup_row.child(small(cx, message)).child(button(
                "retry-startup",
                "重试",
                false,
                cx,
                |p, _, cx| {
                    p.refresh_startup();
                    cx.notify();
                },
            )),
        };
        column()
            .gap_3()
            .child(heading("启动、外观与发音"))
            .child(
                well(cx)
                    .mb_2()
                    .child(startup_row)
                    .child(rule(cx))
                    .child(pref_row(Glyph::Appearance, "外观").child(appearance))
                    .child(rule(cx))
                    .child(pref_row(Glyph::Palette, "主题色").child(color_choices(
                        &self.color,
                        s.theme_color,
                        cx,
                    )))
                    .child(rule(cx))
                    .child(pref_row(Glyph::Speaker, "英语口音").child(accents))
                    .child(rule(cx))
                    .child(pref_row(Glyph::Spark, "界面动效").child(motion)),
            )
            .child(
                row()
                    .gap_3()
                    .child(heading("快捷键"))
                    .child(small(
                        cx,
                        if recording.is_some() {
                            "按 Esc 取消录制"
                        } else {
                            "点击一行即可录制"
                        },
                    ))
                    .child(div().flex_1())
                    .child(
                        div()
                            .id("default-keys")
                            .text_size(px(12.))
                            .cursor_pointer()
                            .text_color(rgb(c.accent))
                            .hover(|v| v.underline())
                            .child("恢复默认")
                            .on_click(cx.listener(|p, _, _, cx| {
                                p.set_keys(Settings::default().bindings(), cx)
                            })),
                    ),
            )
            .child(rows)
            .when(cfg!(target_os = "macos"), |r| {
                r.child(button(
                    "enable",
                    "允许辅助功能以读取选区和使用 Option 点词",
                    false,
                    cx,
                    |_panel, _, _cx| {
                        #[cfg(target_os = "macos")]
                        {
                            _panel.flash(
                                if native::authorize() {
                                    "已启用点词"
                                } else {
                                    "请在系统设置中授权辅助功能后再次点击"
                                },
                                _cx,
                            );
                        }
                    },
                ))
            })
    }
}
fn chord(m: Modifiers) -> Chord {
    Chord {
        ctrl: m.control,
        alt: m.alt,
        shift: m.shift,
        platform: m.platform,
    }
}
impl Panel {
    pub(crate) fn open_services(&mut self, cx: &mut Context<Self>) {
        self.page = Page::Services;
        cx.notify()
    }
    pub(crate) fn begin_recording(&mut self, index: usize, w: &mut Window, cx: &mut Context<Self>) {
        self.cancel_recording(cx);
        self.notice.clear();
        let e = self.editing();
        e.recording = Some((index, Recording::begin(cx)));
        e.held = chord(w.modifiers());
        w.focus(&e.focus, cx);
        cx.notify()
    }
    pub(super) fn cancel_recording(&mut self, cx: &mut Context<Self>) {
        if let Some(e) = &mut self.editor
            && e.recording.take().is_some()
        {
            self.notice.clear();
            cx.notify()
        }
    }
    pub(super) fn update_held(&mut self, m: Modifiers, cx: &mut Context<Self>) {
        if let Some(e) = &mut self.editor
            && e.recording.is_some()
        {
            e.held = chord(m);
            cx.notify()
        }
    }
    pub(super) fn record_key(&mut self, event: &KeyDownEvent, cx: &mut Context<Self>) -> bool {
        let Some(&(index, _)) = self.editor.as_ref().and_then(|e| e.recording.as_ref()) else {
            return false;
        };
        if event.is_held {
            return true;
        }
        let key = &event.keystroke.key;
        if key == "escape" {
            self.cancel_recording(cx);
            return true;
        }
        match chord(event.keystroke.modifiers).record(&self.config.bindings(), index, key) {
            Ok(keys) => self.set_keys(keys, cx),
            Err(msg) => self.flash(msg, cx),
        }
        true
    }
    fn set_keys(&mut self, keys: [String; 4], cx: &mut Context<Self>) {
        let (edited, guard) = self
            .editing()
            .recording
            .take()
            .map(|(i, g)| (Some(i), g))
            .unwrap_or_else(|| (None, Recording::begin(cx)));
        let result = self.change_settings(|s| s.set_bindings(keys), |s| guard.commit(s, edited));
        self.flash(result.err().unwrap_or_default(), cx)
    }
    #[cfg(feature = "visual-tests")]
    pub(crate) fn preview_slider(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        self.editing().color.update(cx, |picker, cx| {
            picker.update_color(rgb(0x33bbcc).into(), w, cx);
            picker.update_color(rgb(0x018c80).into(), w, cx);
        });
    }
    pub(crate) fn color_picker_open(&self, cx: &App) -> bool {
        self.editor
            .as_ref()
            .is_some_and(|ed| ed.color.read(cx).is_open())
    }
    pub(crate) fn set_appearance(
        &mut self,
        mode: Appearance,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.config.appearance != mode {
            self.preference(cx, |s| s.appearance = mode);
            theme::apply(&self.config, w, cx);
        }
    }
    pub(crate) fn set_accent(&mut self, a: AccentDisplay, cx: &mut Context<Self>) {
        if self.config.accent_display != a {
            self.preference(cx, |s| s.accent_display = a)
        }
    }
    // The OS owns this preference. Refresh when returning from system settings,
    // never on every render, and keep previews isolated from real login items.
    pub(super) fn refresh_startup(&mut self) {
        if self.editor.is_some() && self.page == Page::General && !self.services.preview {
            self.startup = native::startup_enabled();
        }
    }

    pub(super) fn toggle_startup(&mut self, cx: &mut Context<Self>) {
        let Ok(on) = self.startup else { return };
        if self.services.preview {
            self.startup = Ok(!on);
            return;
        }
        let result = native::set_startup(!on);
        self.refresh_startup();
        let message = match (result, self.startup) {
            (Err(error), _) | (_, Err(error)) => error,
            (Ok(()), Ok(current)) if current == on => "开机自启状态未改变，请检查系统设置",
            _ => "",
        };
        self.flash(message, cx);
    }

    pub(super) fn preference(
        &mut self,
        cx: &mut Context<Self>,
        change: impl FnOnce(&mut Settings),
    ) {
        let result = self.change_settings(change, |s| s.save(&light_dict::data_dir()?));
        self.flash(result.err().unwrap_or_default(), cx)
    }
    fn change_settings(
        &mut self,
        change: impl FnOnce(&mut Settings),
        save: impl FnOnce(&Settings) -> Result<()>,
    ) -> Result<()> {
        let preview = self.services.preview;
        let mut next = if preview {
            self.config.clone()
        } else {
            Settings::load(&light_dict::data_dir()?)?
        };
        change(&mut next);
        if !preview {
            save(&next)?;
        }
        self.config = next;
        Ok(())
    }

    fn editing(&mut self) -> &mut Editor {
        self.editor.as_mut().expect("settings view")
    }
    fn select_profile(&mut self, profile: Profile, w: &mut Window, cx: &mut Context<Self>) {
        self.jobs.cancel();
        self.busy = false;
        self.notice.clear();
        let mut editor = Editor::edit(&self.config, profile, w, cx);
        w.focus(&editor.focus, cx);
        let first = editor.first_field();
        editor.focused = Some(first.entity_id());
        self.editor = Some(editor);
        first.update(cx, |v, cx| v.focus(w, cx));
        cx.notify();
    }
    fn validate_service(&mut self, w: &mut Window, cx: &mut Context<Self>) -> bool {
        self.editing().attempted = true;
        if let Some((field, message)) = self.editing().issues(cx).into_iter().next() {
            self.flash(message, cx);
            if field == self.editing().max {
                self.editing().show_usage = true;
            }
            field.update(cx, |v, cx| v.focus(w, cx));
            cx.notify();
            return false;
        }
        true
    }
    fn save_service(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if !self.validate_service(w, cx) || self.services.preview {
            return;
        }
        self.jobs.cancel();
        self.busy = false;
        let result: Result<Settings> = (|| {
            let dir = light_dict::data_dir()?;
            let mut s = Settings::load(&dir)?;
            let e = self.editor.as_ref().ok_or("请打开设置")?;
            {
                let mut p = e.draft(cx);
                p.validate()?;
                let old = s.profiles.iter().find(|o| o.id == p.id);
                let secret = value(&e.key, cx);
                if let Some(o) = old
                    && o.endpoint()? != p.endpoint()?
                    && secret.is_empty()
                    && o.credential_ref.is_some()
                {
                    return Err("地址已变更，请重新填写密钥或新增配置");
                }
                update_key(&mut Vault, old, &mut p, &secret)?;
                s.remove(&p.id);
                if e.translate {
                    s.translation_profile = Some(p.id.clone())
                }
                if e.learn && p.kind == Kind::Chat {
                    s.learning_profile = Some(p.id.clone())
                }
                s.profiles.insert(0, p);
            }
            s.save(&dir)?;
            Ok(s)
        })();
        match result {
            Ok(s) => {
                self.config = s;
                self.editor = Some(Editor::new(&self.config, w, cx));
                self.open_services(cx);
                w.focus(&self.editing().focus, cx);
                self.flash("服务设置已更新", cx)
            }
            Err(e) => self.flash(e, cx),
        }
    }
    fn remove(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        self.jobs.cancel();
        self.busy = false;
        if self.services.preview {
            return;
        }
        let e = self.editing();
        if !e.confirm_delete {
            e.confirm_delete = true;
            return;
        }
        let result: Result<Settings> = (|| {
            let dir = light_dict::data_dir()?;
            let mut s = Settings::load(&dir)?;
            if let Some(key) = &e.profile.credential_ref {
                Vault.delete(key)?
            }
            s.remove(&e.profile.id);
            s.save(&dir)?;
            Ok(s)
        })();
        match result {
            Ok(s) => {
                self.config = s;
                self.editor = Some(Editor::new(&self.config, w, cx));
                self.open_services(cx);
                w.focus(&self.editing().focus, cx);
                self.flash("服务设置已更新", cx)
            }
            Err(e) => self.flash(e, cx),
        }
    }
}
