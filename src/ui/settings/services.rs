use super::*;
use light_dict::settings::loopback;

#[derive(Clone, Copy)]
struct Provider {
    kind: Kind,
    name: &'static str,
    url: &'static str,
    logo: Option<&'static Arc<Image>>,
    console: Option<&'static str>,
}

macro_rules! logo {
    ($name:literal) => {{
        static IMAGE: std::sync::LazyLock<Arc<Image>> = std::sync::LazyLock::new(|| {
            Arc::new(Image::from_bytes(
                ImageFormat::Svg,
                include_bytes!(concat!("../../../assets/providers/", $name, ".svg")).to_vec(),
            ))
        });
        Some(&*IMAGE)
    }};
}

impl Provider {
    fn new(kind: Kind, preset: chat::Preset) -> Self {
        let (name, logo, console) = match kind {
            Kind::Google => (
                "Google 翻译",
                logo!("google"),
                Some("https://console.cloud.google.com/apis/credentials"),
            ),
            Kind::DeepL => (
                "DeepL",
                logo!("deepl"),
                Some("https://www.deepl.com/your-account/usage"),
            ),
            Kind::Azure => (
                "Azure 翻译",
                logo!("azure"),
                Some("https://portal.azure.com/"),
            ),
            Kind::Baidu => (
                "百度翻译",
                logo!("baidu"),
                Some("https://fanyi-api.baidu.com/"),
            ),
            Kind::Chat => {
                let (logo, console) = match preset {
                    chat::DEEPSEEK => (logo!("deepseek"), Some("https://platform.deepseek.com/")),
                    chat::CHATGPT => (
                        logo!("openai"),
                        Some("https://platform.openai.com/api-keys"),
                    ),
                    chat::CLAUDE => (
                        logo!("claude"),
                        Some("https://platform.claude.com/settings/keys"),
                    ),
                    chat::GEMINI => (logo!("gemini"), Some("https://aistudio.google.com/apikey")),
                    chat::QWEN => (logo!("qwen"), Some("https://bailian.console.aliyun.com/")),
                    chat::MAGPIE => (logo!("magpie"), None),
                    chat::OLLAMA => (logo!("ollama"), None),
                    chat::LM_STUDIO => (logo!("lmstudio"), None),
                    _ => (None, None),
                };
                (preset.0, logo, console)
            }
        };
        Self {
            kind,
            name,
            url: if kind == Kind::Chat {
                preset.1
            } else {
                kind.url()
            },
            logo,
            console,
        }
    }
    fn saved(p: &Profile) -> Self {
        Self::new(p.kind, p.chat_preset())
    }
    fn badge(self, cx: &App) -> Div {
        let c = palette(cx);
        let frame = row()
            .justify_center()
            .flex_shrink_0()
            .size(px(32.))
            .rounded(px(9.));
        if let Some(logo) = self.logo {
            frame
                .bg(rgb(0xffffff))
                .child(img(logo.clone()).size(px(24.)))
        } else {
            frame
                .bg(rgb(c.tint))
                .child(icon(Glyph::Globe, 20., c.accent))
        }
    }
}

fn provider_tile(provider: Provider, cx: &Context<Panel>) -> Stateful<Div> {
    let c = palette(cx);
    row()
        .id(provider.name)
        .min_w(px(142.))
        .flex_1()
        .h(px(48.))
        .gap_2p5()
        .px_3()
        .cursor_pointer()
        .border_1()
        .border_color(rgb(c.line))
        .rounded(px(12.))
        .hover(move |v| v.border_color(rgb(c.accent)).bg(rgb(c.wash)))
        .child(provider.badge(cx))
        .child(
            div()
                .flex_1()
                .text_size(px(13.))
                .font_weight(FontWeight::MEDIUM)
                .child(provider.name),
        )
        .child(icon(Glyph::Right, 14., c.muted))
        .on_click(cx.listener(move |p, _, w, cx| p.add_provider(provider, w, cx)))
}
fn presets(providers: &[Provider], cx: &Context<Panel>) -> Div {
    column().gap_2().children(providers.chunks(2).map(|pair| {
        row()
            .flex_wrap()
            .gap_2()
            .children(pair.iter().map(|&provider| provider_tile(provider, cx)))
    }))
}
impl Editor {
    pub(in crate::ui) fn protect_key(&self, w: &mut Window, cx: &mut Context<Panel>) {
        if !self.key.read(cx).presentation().is_masked() {
            self.key.update(cx, |v, cx| v.set_masked(true, w, cx));
        }
    }
    pub(in crate::ui) fn composing(&self, cx: &App) -> bool {
        [&self.key, &self.url, &self.max, &self.extra]
            .iter()
            .any(|f| f.read(cx).is_composing())
    }
    pub(in crate::ui) fn form_title(&self, cx: &App) -> Div {
        let provider = Provider::saved(&self.draft(cx));
        row().child(provider.badge(cx)).child(provider.name)
    }
    pub(in crate::ui) fn tested(&mut self, result: Result<()>, usage: String) {
        self.test_result = Some(result);
        self.usage = usage;
    }
    pub(in crate::ui) fn providers(&self, s: &Settings, cx: &Context<Panel>) -> Div {
        let c = palette(cx);
        let mut out = column().gap_3();
        if !s.profiles.is_empty() {
            let mut saved = well(cx);
            for (i, p) in s.profiles.iter().enumerate() {
                let profile = p.clone();
                let provider = Provider::saved(p);
                let trans = s.translation_profile.as_ref() == Some(&p.id);
                let learn = s.learning_profile.as_ref() == Some(&p.id);
                let usage = match (trans, learn) {
                    (true, true) => "整句翻译和 AI 讲解",
                    (false, true) => "AI 讲解",
                    (true, false) => "整句翻译",
                    _ => "未启用",
                };
                if i > 0 {
                    saved = saved.child(rule(cx));
                }
                saved = saved.child(
                    row()
                        .id(("saved", i))
                        .px_3()
                        .py_2p5()
                        .rounded_lg()
                        .hover(move |v| v.bg(rgb(c.soft)))
                        .cursor_pointer()
                        .gap_3()
                        .child(provider.badge(cx))
                        .child(
                            column()
                                .flex_1()
                                .min_w_0()
                                .gap_0()
                                .child(heading(provider.name))
                                .when(!p.model.is_empty(), |v| {
                                    v.child(
                                        small(cx, p.model.clone())
                                            .whitespace_nowrap()
                                            .text_ellipsis()
                                            .overflow_hidden(),
                                    )
                                }),
                        )
                        .child(
                            small(cx, usage).when(trans || learn, |v| v.text_color(rgb(c.accent))),
                        )
                        .child(icon(Glyph::Right, 15., c.muted))
                        .on_click(
                            cx.listener(move |p, _, w, cx| {
                                p.select_profile(profile.clone(), w, cx)
                            }),
                        ),
                );
            }
            out = out.child(heading("已保存")).child(saved.mb_2());
        }
        out.child(
            row()
                .flex_wrap()
                .justify_between()
                .child(heading("整句翻译"))
                .child(small(cx, "本地查词无需配置")),
        )
        .child(presets(
            &[Kind::Google, Kind::DeepL, Kind::Azure, Kind::Baidu]
                .map(|kind| Provider::new(kind, chat::CUSTOM)),
            cx,
        ))
        .child(
            row()
                .flex_wrap()
                .justify_between()
                .mt_1()
                .child(heading("AI 翻译与讲解"))
                .child(small(cx, "可单独启用 AI 讲解")),
        )
        .child(presets(
            &CHAT_PRESETS
                .into_iter()
                .filter(|&p| p != chat::CUSTOM)
                .map(|p| Provider::new(Kind::Chat, p))
                .collect::<Vec<_>>(),
            cx,
        ))
        .child(
            row()
                .justify_between()
                .child(tool(
                    "custom",
                    Glyph::Globe,
                    "自定义兼容接口",
                    cx,
                    |p, w, cx| p.add_provider(Provider::new(Kind::Chat, chat::CUSTOM), w, cx),
                ))
                .child(small(cx, "OpenAI Chat Completions")),
        )
    }
    pub(super) fn first_field(&self) -> Field {
        match self.profile.kind {
            Kind::Chat if self.profile.chat_preset() == chat::CUSTOM => self.url.clone(),
            Kind::Chat if self.profile.endpoint().is_ok_and(|url| loopback(&url)) => {
                self.extra.clone()
            }
            Kind::Baidu => self.extra.clone(),
            _ => self.key.clone(),
        }
    }
    pub(super) fn issues(&self, cx: &App) -> Vec<(Field, &'static str)> {
        let p = self.draft(cx);
        let mut errors = vec![];
        let target = p.endpoint();
        if let Err(e) = target.as_ref() {
            errors.push((self.url.clone(), *e));
        }
        if p.kind == Kind::Baidu && p.app_id.is_empty() {
            errors.push((self.extra.clone(), "请填写 APP ID，它与密钥不同"))
        }
        if let Ok(url) = target
            && value(&self.key, cx).is_empty()
        {
            if p.credential_ref.is_some() && self.profile.endpoint().as_ref() != Ok(&url) {
                errors.push((self.key.clone(), "地址已更改，请重新填写密钥"))
            } else if p.credential_ref.is_none() && !(p.kind == Kind::Chat && loopback(&url)) {
                errors.push((self.key.clone(), "请粘贴服务密钥"))
            }
        }
        if p.kind == Kind::Chat && p.model.is_empty() {
            errors.push((self.extra.clone(), "请选择或填写模型名称"))
        }
        let max = value(&self.max, cx);
        if !max.is_empty() && !max.parse::<i64>().is_ok_and(|n| n > 0) {
            errors.push((self.max.clone(), "上限应为正整数，留空则不限制"))
        }
        errors
    }
    fn field_view(
        &self,
        title: &'static str,
        field: &Field,
        index: isize,
        cx: &Context<Panel>,
    ) -> Div {
        let c = palette(cx);
        let secret = field == &self.key;
        let error = if self.attempted {
            self.issues(cx)
                .into_iter()
                .find(|(f, _)| f == field)
                .map(|(_, msg)| msg)
        } else {
            None
        };
        let state = field.clone();
        let focused = !self.models.open && self.focused == Some(field.entity_id());
        let masked = field.read(cx).presentation().is_masked();
        let border = if error.is_some() {
            c.danger
        } else if focused {
            c.accent
        } else {
            c.border
        };
        let input = row()
            .h(px(38.))
            .px_3()
            .border_1()
            .border_color(rgb(border))
            .rounded(px(10.))
            .bg(rgb(if focused { c.paper } else { c.sidebar }))
            .when(focused, |s| s.border_2())
            .child(
                div().min_w_0().flex_1().child(
                    Input::new(field)
                        .tab_index(index)
                        .appearance(false)
                        .bordered(false)
                        .focus_bordered(false),
                ),
            )
            .when(secret, |v| {
                v.child(
                    small(cx, if masked { "显示" } else { "隐藏" })
                        .id("show-key")
                        .text_color(rgb(c.accent))
                        .cursor_pointer()
                        .px_1()
                        .on_mouse_down(MouseButton::Left, |_, w, cx| {
                            w.prevent_default();
                            cx.stop_propagation()
                        })
                        .on_click(cx.listener(move |p, _, w, cx| {
                            p.editing()
                                .key
                                .update(cx, |v, cx| v.set_masked(!masked, w, cx));
                            cx.notify()
                        })),
                )
            })
            .on_mouse_down(MouseButton::Left, move |_, w, cx| {
                state.update(cx, |v, cx| v.focus(w, cx))
            });
        column()
            .gap_1p5()
            .child(
                div()
                    .text_size(px(13.))
                    .font_weight(FontWeight::MEDIUM)
                    .child(title),
            )
            .child(input)
    }
    pub(in crate::ui) fn render_form(&self, s: &Settings, cx: &Context<Panel>) -> Div {
        let c = palette(cx);
        let kind = self.profile.kind;
        let chat = kind == Kind::Chat;
        let draft = self.draft(cx);
        let local = chat && draft.endpoint().is_ok_and(|url| loopback(&url));
        let host = draft
            .endpoint()
            .ok()
            .and_then(|u| u.host_str().map(str::to_owned));
        let console = Provider::saved(&draft).console;
        let mut body = column().gap_3().child(
            row()
                .justify_between()
                .flex_wrap()
                .child(small(
                    cx,
                    host.unwrap_or_else(|| "请填写接口地址".to_string()),
                ))
                .when_some(console, |v, url| {
                    v.child(link(cx, "console", "服务商控制台 ↗", url))
                }),
        );
        if kind == Kind::DeepL {
            body = body.child(row().child(heading("套餐")).children(
                [("Free", kind.url()), ("Pro", DEEPL_PRO)].map(|(label, url)| {
                    button(label, label, draft.base_url == url, cx, move |p, w, cx| {
                        let editor = p.editing();
                        if value(&editor.url, cx) != url {
                            editor.url.update(cx, |v, cx| v.set_value(url, w, cx));
                            editor.key.update(cx, |v, cx| v.set_value("", w, cx));
                            p.reset_test();
                        }
                    })
                }),
            ))
        }
        if chat {
            body = body.child(self.field_view("服务地址", &self.url, 1, cx));
        } else if kind == Kind::Baidu {
            body = body.child(self.field_view("APP ID", &self.extra, 2, cx))
        }
        let key_label = if kind == Kind::Chat && draft.chat_preset() == chat::CHATGPT {
            "OpenAI API 密钥（API Key）"
        } else if local {
            "服务密钥（可选）"
        } else if kind == Kind::Baidu {
            "密钥（Secret Key）"
        } else {
            "服务密钥（API Key）"
        };
        body = body.child(self.field_view(key_label, &self.key, if chat { 2 } else { 3 }, cx));
        if chat {
            body = body.child(
                row()
                    .items_end()
                    .child(
                        self.field_view("模型名称", &self.extra, 3, cx)
                            .flex_1()
                            .min_w_0(),
                    )
                    .child(self.models.button(&self.extra, cx)),
            );
        }
        if kind == Kind::Azure {
            body = body.child(self.field_view("资源区域（可选）", &self.extra, 4, cx));
        }
        let mut options = well(cx).child(
            row()
                .px_3()
                .py_2()
                .justify_between()
                .child("用于整句翻译")
                .child(toggle("translate", self.translate, s.motion, cx, |p, _| {
                    let e = p.editing();
                    e.translate = !e.translate;
                })),
        );
        if chat {
            options = options.child(rule(cx)).child(
                row()
                    .px_3()
                    .py_2()
                    .justify_between()
                    .child("用于 AI 讲解")
                    .child(toggle("learning", self.learn, s.motion, cx, |p, _| {
                        let e = p.editing();
                        e.learn = !e.learn;
                    })),
            );
        }
        body = body.child(options).child(
            row()
                .id("advanced")
                .h(px(26.))
                .cursor_pointer()
                .child(icon(
                    if self.show_usage {
                        Glyph::Down
                    } else {
                        Glyph::Right
                    },
                    15.,
                    c.muted,
                ))
                .child(small(cx, "高级设置与用量"))
                .on_click(cx.listener(|p, _, _, cx| {
                    let e = p.editing();
                    e.show_usage = !e.show_usage;
                    cx.notify()
                })),
        );
        if self.show_usage {
            let advanced = column()
                .gap_3()
                .when(chat, |v| {
                    v.child(row().justify_between().child("流式显示译文").child(toggle(
                        "streaming",
                        self.profile.stream,
                        s.motion,
                        cx,
                        |p, _| {
                            p.reset_test();
                            let e = p.editing();
                            e.profile.stream = !e.profile.stream;
                        },
                    )))
                })
                .child(self.field_view("调用上限（可选）", &self.max, 5, cx))
                .child(
                    row()
                        .flex_wrap()
                        .children([(true, "按月"), (false, "累计")].map(|(monthly, label)| {
                            button(label, label, self.monthly == monthly, cx, move |p, _, _| {
                                p.reset_test();
                                let e = p.editing();
                                e.monthly = monthly;
                                if !e.usage.is_empty() {
                                    e.usage = Self::usage_text(&e.profile.id, monthly);
                                }
                            })
                        }))
                        .child(div().flex_1())
                        .children(
                            [(Unit::Requests, "请求次数"), (Unit::Characters, "字符数")].map(
                                |(unit, label)| {
                                    button(label, label, self.unit == unit, cx, move |p, _, _| {
                                        p.reset_test();
                                        p.editing().unit = unit
                                    })
                                },
                            ),
                        ),
                )
                .when(!self.usage.is_empty(), |v| {
                    v.child(small(cx, self.usage.clone()))
                })
                .child(small(
                    cx,
                    "仅统计本机用量，以服务商账单为准。AI 讲解需手动触发，网关可能转发请求。",
                ))
                .when_some(draft.endpoint().ok(), |v, url| {
                    v.child(small(cx, format!("请求地址  {url}")))
                });
            body = body.child(appear(advanced, "more-settings", s.motion));
        }
        body
    }
    pub(in crate::ui) fn form_actions(
        &self,
        s: &Settings,
        testing: bool,
        cx: &Context<Panel>,
    ) -> Div {
        let c = palette(cx);
        let saved = s.profiles.iter().any(|p| p.id == self.profile.id);
        let (message, color) = match self.test_result {
            _ if testing => ("正在请求译文…", c.accent),
            Some(Ok(())) => ("测试成功，已收到译文", c.accent),
            Some(Err(e)) => (e, c.danger),
            None => ("发送 Hello.，计入用量，可能计费", c.muted),
        };
        let test = row()
            .child(
                button(
                    "test",
                    if testing {
                        "停止测试"
                    } else {
                        "测试连接"
                    },
                    false,
                    cx,
                    Panel::test_service,
                )
                .flex_shrink_0()
                .bg(rgb(c.tint))
                .text_color(rgb(c.accent)),
            )
            .child(small(cx, message).text_color(rgb(color)).min_w_0().flex_1());
        let actions = row()
            .when(saved, |v| {
                v.child(tool(
                    "delete-service",
                    Glyph::Trash,
                    if self.confirm_delete {
                        "确认删除及清除密钥"
                    } else {
                        "删除服务"
                    },
                    cx,
                    Panel::remove,
                ))
            })
            .when(!saved, |v| {
                v.child(small(cx, "密钥仅保存到系统凭据库").flex_1())
            })
            .child(div().flex_1())
            .child(button("cancel-service", "取消", false, cx, Panel::go_up))
            .child(button("save-service", "保存", true, cx, Panel::save_service).px_5());
        column()
            .border_t_1()
            .border_color(rgb(c.line))
            .gap_2()
            .py_3()
            .flex_shrink_0()
            .child(test)
            .child(actions)
    }
}
impl Panel {
    pub(super) fn reset_test(&mut self) {
        if self.busy {
            self.stop_request();
        }
        self.editing().test_result = None;
    }

    fn test_service(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let testing = self.busy;
        self.reset_test();
        if testing || !self.validate_service(w, cx) || self.services.preview {
            return;
        }
        self.close_models(cx);
        self.notice.clear();
        let e = self.editing();
        let profile = e.draft(cx);
        let monthly = e.monthly;
        let key = value(&e.key, cx);
        let runtime = match self.services.runtime() {
            Ok(runtime) => runtime,
            Err(error) => {
                self.editing().test_result = Some(Err(error));
                return;
            }
        };
        let (id, cancel) = self.jobs.begin();
        self.busy = true;
        let tx = self.updates.clone();
        runtime.spawn(async move {
            let result = match light_dict::data_dir() {
                Ok(dir) => {
                    light_dict::http::test_service(
                        &profile,
                        &key,
                        &Vault,
                        &Ledger::new(&dir),
                        cancel,
                    )
                    .await
                }
                Err(e) => Err(e),
            };
            let usage = Editor::usage_text(&profile.id, monthly);
            let _ = tx.send(Update::Tested(id, result, usage)).await;
        });
    }

    fn add_provider(&mut self, provider: Provider, w: &mut Window, cx: &mut Context<Self>) {
        let mut profile = Profile::preset(provider.kind);
        profile.base_url = provider.url.into();
        self.select_profile(profile, w, cx);
    }
    pub(super) fn next_field(&mut self, field: &Field, w: &mut Window, cx: &mut Context<Self>) {
        let e = self.editing();
        let next = if field == &e.url || field == &e.extra && e.profile.kind == Kind::Baidu {
            Some(e.key.clone())
        } else if field == &e.key && matches!(e.profile.kind, Kind::Azure | Kind::Chat) {
            Some(e.extra.clone())
        } else {
            None
        };
        if let Some(next) = next {
            e.focused = Some(next.entity_id());
            next.update(cx, |v, cx| v.focus(w, cx));
        } else {
            self.save_service(w, cx);
        }
        cx.notify();
    }
    pub(crate) fn check_form(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let ed = self.editing();
        assert!(ed.key.read(cx).presentation().is_masked());
        ed.extra
            .update(cx, |v, cx| v.set_value("example-model", w, cx));
        assert_eq!(ed.issues(cx).len(), 1);
        ed.key
            .update(cx, |v, cx| v.set_value("example-only", w, cx));
        assert!(ed.issues(cx).is_empty());
        ed.url.update(cx, |v, cx| v.set_value("://", w, cx));
        assert_eq!(ed.issues(cx).len(), 1);
        ed.url
            .update(cx, |v, cx| v.set_value(chat::OLLAMA.1, w, cx));
        ed.key.update(cx, |v, cx| v.set_value("", w, cx));
        assert!(ed.issues(cx).is_empty());
        ed.max.update(cx, |v, cx| v.set_value("0", w, cx));
        assert_eq!(ed.issues(cx).len(), 1);
        ed.url
            .update(cx, |v, cx| v.set_value(chat::DEEPSEEK.1, w, cx));
        ed.max.update(cx, |v, cx| v.set_value("", w, cx));
        ed.extra.update(cx, |v, cx| v.set_value("", w, cx));
        ed.key.update(cx, |v, cx| v.set_value("test-only", w, cx));
        cx.notify();
    }
    #[cfg(feature = "visual-tests")]
    pub(crate) fn check_chosen_model(&self, name: &str, cx: &App) {
        let ed = self.editor.as_ref().unwrap();
        assert_eq!(ed.draft(cx).model, name);
        assert!(ed.issues(cx).is_empty());
    }
    pub(crate) fn preview_page(&mut self, page: i32, w: &mut Window, cx: &mut Context<Self>) {
        if page == 8 {
            self.browse_book(light_dict::catalog::Book::Sample, w, cx);
            return;
        }
        self.open_services(cx);
        if matches!(page, 9 | 10) {
            self.add_provider(
                if page == 9 {
                    Provider::new(Kind::Chat, chat::DEEPSEEK)
                } else {
                    Provider::new(Kind::Baidu, chat::CUSTOM)
                },
                w,
                cx,
            );
            if page == 9 {
                assert_eq!(self.editing().issues(cx).len(), 2);
            }
            if page == 10 {
                self.save_service(w, cx);
                assert_eq!(self.editing().issues(cx).len(), 2);
            }
        }
    }
}
