use super::*;
use light_dict::settings::loopback;

#[derive(Clone, Copy)]
struct Provider(Kind, &'static str, &'static str, u32);
const PROVIDERS: [Provider; 9] = [
    Provider(Kind::Google, "Google 翻译", "G", 0x2564c0),
    Provider(Kind::DeepL, "DeepL", "D", 0x163b6b),
    Provider(Kind::Azure, "Azure 翻译", "A", 0x0271bb),
    Provider(Kind::Baidu, "百度翻译", "译", 0x3553c7),
    Provider(Kind::Chat, "DeepSeek", "D", 0x4657d1),
    Provider(Kind::Chat, "Magpie", "M", 0xb04e23),
    Provider(Kind::Chat, "Ollama", "O", 0x364453),
    Provider(Kind::Chat, "LM Studio", "L", 0x6f46bc),
    Provider(Kind::Chat, "自定义服务", "+", 0x13745b),
];

fn provider_index(p: &Profile) -> usize {
    if p.kind == Kind::Chat {
        4 + CHAT_PRESETS
            .iter()
            .position(|(_, url)| *url == p.base_url.trim_end_matches('/'))
            .unwrap_or(4)
    } else {
        PROVIDERS
            .iter()
            .position(|provider| provider.0 == p.kind)
            .unwrap_or(0)
    }
}
fn badge(provider: Provider) -> Div {
    row()
        .justify_center()
        .flex_shrink_0()
        .size(px(30.))
        .rounded(px(9.))
        .bg(rgb(provider.3))
        .text_color(rgb(0xffffff))
        .font_weight(FontWeight::SEMIBOLD)
        .child(provider.2)
}
fn provider_tile(index: usize, cx: &Context<Panel>) -> Stateful<Div> {
    let c = palette(cx);
    let provider = PROVIDERS[index];
    row()
        .id(("provider", index))
        .min_w(px(142.))
        .flex_1()
        .h(px(56.))
        .gap_2p5()
        .px_3()
        .cursor_pointer()
        .border_1()
        .border_color(rgb(c.line))
        .rounded(px(12.))
        .hover(move |v| v.border_color(rgb(c.accent)).bg(rgb(c.wash)))
        .child(badge(provider))
        .child(
            div()
                .flex_1()
                .text_size(px(13.))
                .font_weight(FontWeight::MEDIUM)
                .child(provider.1),
        )
        .child(icon(Glyph::Right, 14., c.muted))
        .on_click(cx.listener(move |p, _, w, cx| p.add_provider(index, w, cx)))
}
fn presets(ids: &[usize], cx: &Context<Panel>) -> Div {
    column().gap_2().children(ids.chunks(2).map(|pair| {
        row()
            .flex_wrap()
            .gap_2()
            .children(pair.iter().map(|&i| provider_tile(i, cx)))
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
    pub(in crate::ui) fn form_title(&self) -> &'static str {
        PROVIDERS[provider_index(&self.profile)].1
    }
    pub(in crate::ui) fn providers(&self, s: &Settings, cx: &Context<Panel>) -> Div {
        let c = palette(cx);
        let mut out = column().gap_3();
        if !s.profiles.is_empty() {
            let mut saved = surface(cx);
            for (i, p) in s.profiles.iter().enumerate() {
                let profile = p.clone();
                let provider = PROVIDERS[provider_index(p)];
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
                        .child(badge(provider))
                        .child(
                            column()
                                .flex_1()
                                .min_w_0()
                                .gap_0()
                                .child(heading(provider.1))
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
            column()
                .gap_1()
                .child(heading(if s.profiles.is_empty() {
                    "选择翻译服务"
                } else {
                    "添加翻译服务"
                }))
                .child(small(
                    cx,
                    "本地查词无需配置。翻译句子时才会使用你启用的服务。",
                )),
        )
        .child(presets(&[0, 1, 2, 3], cx))
        .child(
            column()
                .mt_2()
                .gap_1()
                .child(heading("AI 翻译与讲解"))
                .child(small(cx, "支持云端接口和本机模型，可单独开启学习讲解。")),
        )
        .child(presets(&[4, 6, 7, 5], cx))
        .child(
            row()
                .justify_between()
                .child(tool(
                    "custom",
                    Glyph::Globe,
                    "自定义兼容接口",
                    cx,
                    |p, w, cx| p.add_provider(8, w, cx),
                ))
                .child(small(cx, "OpenAI Chat Completions")),
        )
    }
    pub(super) fn first_field(&self) -> Field {
        match self.profile.kind {
            Kind::Chat if provider_index(&self.profile) == 8 => self.url.clone(),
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
        let console = match kind {
            Kind::Azure => Some("https://portal.azure.com/"),
            Kind::Baidu => Some("https://fanyi-api.baidu.com/"),
            Kind::Google => Some("https://console.cloud.google.com/apis/credentials"),
            Kind::DeepL => Some("https://www.deepl.com/your-account/usage"),
            Kind::Chat if draft.base_url == CHAT_PRESETS[0].1 => {
                Some("https://platform.deepseek.com/")
            }
            _ => None,
        };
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
        let key_label = if local {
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
        let mut options = surface(cx).child(
            row()
                .px_3()
                .py_2()
                .justify_between()
                .child("用于整句翻译")
                .child(toggle("translate", self.translate, cx, |p, _| {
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
                    .child(toggle("learning", self.learn, cx, |p, _| {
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
                        cx,
                        |p, _| {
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
                                p.editing().monthly = monthly
                            })
                        }))
                        .child(div().flex_1())
                        .children(
                            [(Unit::Requests, "请求次数"), (Unit::Characters, "字符数")].map(
                                |(unit, label)| {
                                    button(label, label, self.unit == unit, cx, move |p, _, _| {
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
        if self.profile.credential_ref.is_some()
            || s.profiles.iter().any(|p| p.id == self.profile.id)
        {
            body = body.child(
                row()
                    .flex_wrap()
                    .child(button(
                        "test",
                        "测试已保存配置",
                        false,
                        cx,
                        |p, _, _| {
                            if p.services.preview {
                                return;
                            }
                            let id = p.editing().profile.id.clone();
                            if let Some(profile) = p.config.profiles.iter().find(|s| s.id == id) {
                                p.start(
                                    profile.clone(),
                                    Request::translation("Hello.".into(), Direction::EnZh),
                                );
                            }
                        },
                    ))
                    .child(small(cx, "发送 Hello.，可能计费")),
            )
        }
        body
    }
    pub(in crate::ui) fn form_actions(&self, s: &Settings, cx: &Context<Panel>) -> Div {
        let c = palette(cx);
        let saved = s.profiles.iter().any(|p| p.id == self.profile.id);
        row()
            .border_t_1()
            .border_color(rgb(c.line))
            .h(px(62.))
            .flex_shrink_0()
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
            .child(button("save-service", "保存", true, cx, Panel::save_service).px_5())
    }
}
impl Panel {
    fn add_provider(&mut self, index: usize, w: &mut Window, cx: &mut Context<Self>) {
        let mut profile = Profile::preset(PROVIDERS[index].0);
        if profile.kind == Kind::Chat {
            profile.base_url = CHAT_PRESETS[index - 4].1.into();
        }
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
            .update(cx, |v, cx| v.set_value(CHAT_PRESETS[2].1, w, cx));
        ed.key.update(cx, |v, cx| v.set_value("", w, cx));
        assert!(ed.issues(cx).is_empty());
        ed.max.update(cx, |v, cx| v.set_value("0", w, cx));
        assert_eq!(ed.issues(cx).len(), 1);
        ed.url
            .update(cx, |v, cx| v.set_value(CHAT_PRESETS[0].1, w, cx));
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
            self.add_provider(if page == 9 { 4 } else { 3 }, w, cx);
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
