use super::*;
mod services;
use crate::app::Recording;
use gpui_component::input::Input;
use light_dict::{
    budget::{Limit, Unit, month},
    credentials::{Secrets, update_key},
    settings::{CHAT_PRESETS, DEEPL_PRO, Kind, Profile},
};
use light_dict::{hotkeys::Chord, speech::AccentDisplay};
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

pub(super) struct Editor {
    _changes: Vec<Subscription>,
    pub(super) focus: FocusHandle,
    pub(super) form_open: bool,
    attempted: bool,
    focused: Option<EntityId>,
    recording: Option<(usize, Recording)>,
    held: Chord,
    key_error: Option<&'static str>,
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
    fn edit(s: &Settings, p: Profile, w: &mut Window, cx: &mut Context<Panel>) -> Self {
        let l = p.limit.unwrap_or(Limit {
            unit: Unit::Requests,
            monthly: true,
            max: 0,
        });
        let usage = if s.profiles.iter().any(|v| v.id == p.id) {
            light_dict::data_dir()
                .and_then(|d| Ledger::new(&d).usage(&p.id, l.monthly.then_some(month().as_str())))
                .map(|u| {
                    format!(
                        "{}估算   {} 次  ·  {} 字符  ·  {} 已报告 Token  ·  {} 次未确认",
                        if l.monthly { "本月" } else { "累计" },
                        u.calls,
                        u.chars,
                        u.tokens,
                        u.uncertain
                    )
                })
                .unwrap_or_else(str::to_owned)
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
                Kind::Chat => "填写服务端的模型名称",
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
        let changes = [&url, &extra, &key, &max]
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
        Self {
            _changes: changes,
            focus: cx.focus_handle(),
            form_open: true,
            attempted: false,
            focused: None,
            recording: None,
            held: Chord::default(),
            key_error: None,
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
        p.base_url = value(&self.url, cx);
        if p.kind == Kind::Chat {
            p.model = value(&self.extra, cx)
        } else {
            p.app_id = value(&self.extra, cx)
        }
        p
    }
    pub(super) fn general(&self, s: &Settings, cx: &Context<Panel>) -> Div {
        let recording = self.recording.as_ref().map(|r| r.0);
        let registered = Recording::active(cx, self.recording.as_ref().map(|r| &r.1));
        let mut rows = surface();
        for (i, (glyph, title)) in [
            (Glyph::Search, "打开搜索"),
            (Glyph::Scan, "框选识别"),
            (Glyph::Clipboard, "查询剪贴板"),
        ]
        .into_iter()
        .enumerate()
        {
            let active = recording == Some(i);
            let target = row()
                .id(("key", i))
                .justify_between()
                .h(px(48.))
                .cursor_pointer()
                .rounded_md()
                .px_2()
                .when(active, |v| {
                    v.bg(rgb(TINT))
                        .on_mouse_down_out(cx.listener(|p, _, _, cx| p.cancel_recording(cx)))
                })
                .when(!active, |v| v.hover(|s| s.bg(rgb(SOFT))))
                .child(
                    row()
                        .gap_3()
                        .child(icon(glyph, 17., if active { ACCENT } else { MUTED }))
                        .child(title)
                        .when(!active && !registered[i], |r| {
                            r.child(small("未生效").text_color(rgb(0xb1462c)))
                        }),
                )
                .when(active, |v| {
                    let held = self.held.modifiers();
                    v.child(
                        row()
                            .child(icon(Glyph::Keyboard, 18., ACCENT))
                            .when(!held.is_empty(), |v| v.child(keycaps(&held)))
                            .child(
                                small(if held.is_empty() {
                                    "请按下组合键…"
                                } else {
                                    "…"
                                })
                                .text_color(rgb(ACCENT)),
                            ),
                    )
                })
                .when(!active, |v| v.child(keycaps(&s.shortcuts[i])))
                .on_click(cx.listener(move |p, _, w, cx| {
                    if active {
                        p.cancel_recording(cx)
                    } else {
                        p.begin_recording(i, w, cx)
                    }
                }));
            if i > 0 {
                rows = rows.child(rule())
            }
            rows = rows.child(target);
        }
        let choices = [
            (AccentDisplay::Uk, "英式"),
            (AccentDisplay::Us, "美式"),
            (AccentDisplay::Both, "英美"),
        ];
        let index = choices
            .iter()
            .position(|(a, _)| s.accent_display == *a)
            .unwrap_or(2);
        let left = px(3. + index as f32 * 58.);
        let marker = div()
            .absolute()
            .top(px(3.))
            .w(px(58.))
            .h(px(27.))
            .rounded(px(6.))
            .bg(rgb(PAPER))
            .shadow_sm();
        let marker = if s.motion {
            marker
                .with_spring(
                    "accent-position",
                    SpringAnimation::new(SpringConfig::new(680., 52., 1.))
                        .to(left)
                        .with_epsilon(0.2),
                    |v, x| v.left(x),
                )
                .into_any_element()
        } else {
            marker.left(left).into_any_element()
        };
        let accents = row()
            .relative()
            .gap_0()
            .p(px(3.))
            .rounded_lg()
            .bg(rgb(SOFT))
            .child(marker)
            .children(choices.map(|(a, label)| {
                row()
                    .justify_center()
                    .id(label)
                    .cursor_pointer()
                    .w(px(58.))
                    .h(px(27.))
                    .text_size(px(13.))
                    .text_color(rgb(if s.accent_display == a { INK } else { MUTED }))
                    .hover(|v| v.text_color(rgb(ACCENT)))
                    .child(label)
                    .on_click(cx.listener(move |p, _, _, cx| p.set_accent(a, cx)))
            }));
        let motion = toggle("motion", s.motion, cx, |p, cx| {
            p.preference(cx, |s| s.motion = !s.motion)
        });
        let pref_row = |g, title, description| {
            row()
                .gap_3()
                .px_3()
                .py_3()
                .child(icon(g, 20., ACCENT))
                .child(
                    column()
                        .gap_0p5()
                        .flex_1()
                        .child(heading(title))
                        .child(small(description)),
                )
        };
        column()
            .gap_3()
            .child(heading("显示与发音"))
            .child(
                surface()
                    .mb_3()
                    .child(
                        pref_row(Glyph::Speaker, "英语口音", "选择词卡显示的音标和发音")
                            .child(accents),
                    )
                    .child(rule())
                    .child(
                        pref_row(Glyph::Spark, "界面动效", "切换页面和显示词卡时使用动画")
                            .child(motion),
                    ),
            )
            .child(
                column()
                    .gap_1()
                    .child(
                        row().justify_between().child(heading("快捷键")).child(
                            div()
                                .id("default-keys")
                                .text_size(px(12.))
                                .cursor_pointer()
                                .text_color(rgb(ACCENT))
                                .hover(|v| v.underline())
                                .child("恢复默认")
                                .on_click(cx.listener(|p, _, _, cx| {
                                    p.set_keys(Settings::default().shortcuts, cx)
                                })),
                        ),
                    )
                    .child(
                        small(if recording.is_some() {
                            self.key_error.unwrap_or("按 Esc 取消录制")
                        } else {
                            "点击任一行，按下新的组合键即可保存"
                        })
                        .when(recording.is_some() && self.key_error.is_some(), |v| {
                            v.text_color(rgb(0xb1462c))
                        }),
                    ),
            )
            .child(rows)
            .when(cfg!(target_os = "macos"), |r| {
                r.child(button(
                    "enable",
                    "允许辅助功能以拦截 Option 单击并取词",
                    false,
                    cx,
                    |_panel, _, _| {
                        #[cfg(target_os = "macos")]
                        {
                            _panel.notice = if native::authorize() {
                                "已启用点词"
                            } else {
                                "请在系统设置中授权辅助功能后再次点击"
                            }
                            .into();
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
        e.key_error = None;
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
        match chord(event.keystroke.modifiers).record(&self.config.shortcuts, index, key) {
            Ok(keys) => self.set_keys(keys, cx),
            Err(msg) => {
                self.editing().key_error = Some(msg);
                cx.notify()
            }
        }
        true
    }
    fn set_keys(&mut self, keys: [String; 3], cx: &mut Context<Self>) {
        let (edited, guard) = self
            .editing()
            .recording
            .take()
            .map(|(i, g)| (Some(i), g))
            .unwrap_or_else(|| (None, Recording::begin(cx)));
        let result = self.change_settings(|s| s.shortcuts = keys, |s| guard.commit(s, edited));
        self.notice = result.err().unwrap_or_default().into();
        cx.notify()
    }
    pub(crate) fn set_accent(&mut self, a: AccentDisplay, cx: &mut Context<Self>) {
        if self.config.accent_display != a {
            self.preference(cx, |s| s.accent_display = a)
        }
    }
    fn preference(&mut self, cx: &mut Context<Self>, change: impl FnOnce(&mut Settings)) {
        let result = self.change_settings(change, |s| s.save(&light_dict::data_dir()?));
        self.notice = result.err().unwrap_or_default().into();
        cx.notify()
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
    fn save_service(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        self.editing().attempted = true;
        if let Some((field, _)) = self.editing().issues(cx).into_iter().next() {
            if field == self.editing().max {
                self.editing().show_usage = true;
            }
            field.update(cx, |v, cx| v.focus(w, cx));
            cx.notify();
            return;
        }
        if self.services.preview {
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
                let max = value(&e.max, cx);
                p.limit = if max.is_empty() {
                    None
                } else {
                    Some(Limit {
                        max: max.parse().map_err(|_| "请输入正整数上限")?,
                        monthly: e.monthly,
                        unit: e.unit,
                    })
                };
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
                self.notice = "服务设置已更新".into()
            }
            Err(e) => self.notice = e.into(),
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
                self.notice = "服务设置已更新".into()
            }
            Err(e) => self.notice = e.into(),
        }
    }
}
