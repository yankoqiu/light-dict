use super::*;
use light_dict::speech::{Provider, SpeechSettings, Voice, offline};
use std::sync::atomic::Ordering;

pub(in crate::ui) struct VoiceEditor {
    provider: Provider,
    male: [bool; 3],
    address: Field,
    model: Field,
    voices: [Field; 3],
    key: Field,
    installed: bool,
    remove: bool,
    _watch: Subscription,
}

impl VoiceEditor {
    pub(in crate::ui) fn composing(&self, cx: &App) -> bool {
        [&self.address, &self.model, &self.key]
            .into_iter()
            .chain(self.voices.iter())
            .any(|f| f.read(cx).is_composing())
    }
    fn draft(&self, saved: &SpeechSettings, cx: &App) -> (SpeechSettings, String) {
        let mut config = saved.clone();
        config.provider = self.provider;
        config.male = self.male;
        if self.provider != Provider::Api {
            return (config, String::new());
        }
        config.api.base_url = value(&self.address, cx);
        config.api.model = value(&self.model, cx);
        config.api.voices = std::array::from_fn(|i| value(&self.voices[i], cx));
        if config.api.endpoint().ok() != saved.api.endpoint().ok() {
            config.api.credential_ref = None;
        }
        (config, value(&self.key, cx))
    }
}

impl Panel {
    pub(crate) fn preview_speech(&mut self, page: i32, w: &mut Window, cx: &mut Context<Self>) {
        assert!(self.services.preview);
        self.navigate(Page::Speech, w, cx);
        let ed = self.voice_editor.as_mut().unwrap();
        ed.installed = page == 55;
        ed.provider = match page {
            53 => Provider::System,
            54 | 55 => Provider::Kokoro,
            56 => Provider::Api,
            _ => unreachable!(),
        };
        cx.notify();
    }

    pub(in crate::ui) fn open_speech(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let s = &self.config.speech;
        let address = field(&s.api.base_url, "https://…/v1", false, w, cx);
        let key = field(
            "",
            if s.api.credential_ref.is_some() {
                "留空保留当前地址的密钥"
            } else {
                "本机服务可留空"
            },
            true,
            w,
            cx,
        );
        let secret = key.clone();
        let watch = cx.subscribe_in(&address, w, move |p, _, event: &InputEvent, w, cx| {
            if matches!(event, InputEvent::Change) {
                p.playback = None;
                if !secret.read(cx).value().is_empty() {
                    secret.update(cx, |v, cx| v.set_value("", w, cx));
                }
                cx.notify();
            }
        });
        self.voice_editor = Some(VoiceEditor {
            provider: s.provider,
            male: s.male,
            address,
            key,
            model: field(&s.api.model, "模型名称", false, w, cx),
            voices: std::array::from_fn(|i| field(&s.api.voices[i], "音色 ID", false, w, cx)),
            installed: light_dict::data_dir().is_ok_and(|dir| offline::installed(&dir)),
            remove: false,
            _watch: watch,
        });
        self.refresh_voices();
        if let Some(job) = self.voice_job()
            && job.result.get().is_none()
        {
            self.watch_voice_job(job, cx);
        }
    }

    pub(in crate::ui) fn voice_provider(&self) -> Provider {
        self.voice_editor
            .as_ref()
            .map_or(self.config.speech.provider, |ed| ed.provider)
    }

    pub(in crate::ui) fn playback_config(&self, cx: &App) -> (SpeechSettings, String) {
        if let Some(ed) = &self.voice_editor {
            ed.draft(&self.config.speech, cx)
        } else {
            (self.config.speech.clone(), String::new())
        }
    }

    fn voice_job(&self) -> Option<Arc<offline::Download>> {
        self.services.voices.lock().ok()?.clone()
    }
    fn watch_voice_job(&self, job: Arc<offline::Download>, cx: &mut Context<Self>) {
        cx.spawn(async move |weak, cx| {
            loop {
                cx.background_executor()
                    .timer(std::time::Duration::from_millis(250))
                    .await;
                let done = weak.update(cx, |p, cx| {
                    let Some(ed) = p.voice_editor.as_mut() else {
                        return true;
                    };
                    cx.notify();
                    if let Some(result) = job.result.get() {
                        if result.is_ok() {
                            ed.installed = true;
                        }
                        p.flash(
                            result
                                .as_ref()
                                .err()
                                .copied()
                                .unwrap_or("语音包已就绪，可以试听或设为默认"),
                            cx,
                        );
                        return true;
                    }
                    false
                });
                if !matches!(done, Ok(false)) {
                    break;
                }
            }
        })
        .detach();
    }

    fn download_voice(&mut self, cx: &mut Context<Self>) {
        if self.services.preview {
            return;
        }
        let job = Arc::new(offline::Download::default());
        {
            let mut slot = self.services.voices.lock().unwrap();
            if let Some(running) = slot.as_ref()
                && running.result.get().is_none()
            {
                running.cancel.store(true, Ordering::Relaxed);
                return;
            }
            *slot = Some(job.clone());
        }
        self.watch_voice_job(job.clone(), cx);
        let services = self.services.clone();
        std::thread::spawn(move || {
            let result = (|| {
                services
                    .runtime()?
                    .block_on(job.install(&light_dict::data_dir()?))
            })();
            let _ = job.result.set(result);
        });
    }

    fn save_voice(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let (mut draft, key) = self.playback_config(cx);
        let result = (|| -> Result<()> {
            if self.services.preview {
                return Err("预览不保存密钥");
            }
            let dir = light_dict::data_dir()?;
            if draft.provider == Provider::Kokoro && !offline::installed(&dir) {
                return Err(offline::MISSING);
            }
            let mut settings = Settings::load(&dir)?;
            if draft.provider == Provider::Api {
                draft.api.save_key(&mut Vault, &key)?;
            } else {
                draft.api = settings.speech.api.clone();
            }
            let mut old = settings.speech.api.clone();
            settings.speech = draft;
            settings.save(&dir)?;
            self.config = settings;
            if self.config.speech.api.credential_ref != old.credential_ref {
                old.forget_key(&mut Vault)?;
            }
            Ok(())
        })();
        match result {
            Err(e) => self.flash(e, cx),
            Ok(()) => {
                self.playback = None;
                self.open_speech(w, cx);
                self.flash("查词和翻译已使用所选语音", cx);
            }
        }
    }

    fn forget_voice_key(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if self.services.preview {
            return;
        }
        let result = (|| -> Result<()> {
            let dir = light_dict::data_dir()?;
            let mut s = Settings::load(&dir)?;
            s.speech.api.forget_key(&mut Vault)?;
            if s.speech.provider == Provider::Api {
                s.speech.provider = Provider::System;
            }
            s.save(&dir)?;
            self.config = s;
            Ok(())
        })();
        self.playback = None;
        self.open_speech(w, cx);
        self.flash(result.err().unwrap_or("已清除语音 API 密钥"), cx);
    }

    fn remove_voice_pack(&mut self, cx: &mut Context<Self>) {
        if self.services.preview {
            return;
        }
        let Some(ed) = &mut self.voice_editor else {
            return;
        };
        if !ed.remove {
            ed.remove = true;
            return;
        }
        ed.remove = false;
        self.playback = None;
        let result = (|| -> Result<()> {
            light_dict::speech::engine::unload()?;
            let dir = light_dict::data_dir()?;
            if self.config.speech.provider == Provider::Kokoro {
                self.change_settings(|s| s.speech.provider = Provider::System, |s| s.save(&dir))?;
            }
            let path = offline::folder(&dir);
            if !offline::installed(&dir) || path.is_symlink() || dir.join("voices").is_symlink() {
                return Err("语音包路径无效");
            }
            std::fs::remove_dir_all(path).map_err(|_| "请在播放结束后重试")?;
            if let Some(ed) = &mut self.voice_editor {
                ed.installed = false;
            }
            Ok(())
        })();
        self.flash(result.err().unwrap_or("已移除离线语音包"), cx)
    }

    pub(in crate::ui) fn speech_settings(&self, cx: &Context<Self>) -> Div {
        let Some(ed) = self.voice_editor.as_ref() else {
            return column();
        };
        let c = palette(cx);
        let tabs = segmented(
            "voice-position",
            [
                (Provider::System, "系统"),
                (Provider::Kokoro, "Kokoro"),
                (Provider::Api, "语音 API"),
            ],
            ed.provider,
            self.config.motion,
            cx,
            |p, mode, _, cx| {
                p.playback = None;
                p.notice.clear();
                if let Some(ed) = &mut p.voice_editor {
                    ed.provider = mode;
                    ed.remove = false;
                }
                cx.notify();
            },
        );
        let top = row()
            .justify_between()
            .flex_wrap()
            .child(column().gap_0p5().child(heading("查词和翻译")).child(small(
                cx,
                format!("正在使用 {}", self.config.speech.provider.label()),
            )))
            .child(tabs);
        let body = match ed.provider {
            Provider::System => column().gap_2().child(heading("系统语音")).child(small(
                cx,
                "使用电脑已安装的语音，离线朗读。点击下载图标可打开系统设置添加语音。",
            )),
            Provider::Kokoro => {
                let job = self.voice_job().filter(|j| j.result.get().is_none());
                let total = offline::download_size();
                let label = if let Some(job) = &job {
                    format!(
                        "取消下载 · {}%",
                        job.received.load(Ordering::Relaxed) * 100 / total
                    )
                } else {
                    format!("下载 · 约 {} MB", (total + 500000) / 1000000)
                };
                column()
                    .gap_2()
                    .child(
                        row()
                            .justify_between()
                            .flex_wrap()
                            .child(heading("Kokoro · 中英离线语音"))
                            .when(!ed.installed, |r| {
                                r.child(button("download-kokoro", label, false, cx, |p, _, cx| {
                                    p.download_voice(cx)
                                }))
                            })
                            .when(ed.installed, |r| {
                                r.child(button(
                                    "remove-kokoro",
                                    if ed.remove {
                                        "确认移除"
                                    } else {
                                        "移除语音包"
                                    },
                                    false,
                                    cx,
                                    |p, _, cx| p.remove_voice_pack(cx),
                                ))
                            }),
                    )
                    .child(small(
                        cx,
                        "点击朗读或试听时才加载模型，空闲 30 秒后释放。重播可直接使用缓存。",
                    ))
                    .children(Voice::ALL.map(|voice| {
                        let i = voice.index();
                        row()
                            .gap_2()
                            .child(div().flex_1().child(voice.label()))
                            .children([false, true].map(|male| {
                                let (_, name) = voice.speaker(male);
                                let selected = ed.male[i] == male;
                                row()
                                    .id(name)
                                    .w(px(108.))
                                    .h(px(28.))
                                    .justify_center()
                                    .rounded_md()
                                    .cursor_pointer()
                                    .bg(rgb(if selected { c.tint } else { c.soft }))
                                    .text_size(px(12.))
                                    .text_color(rgb(if selected { c.accent } else { c.muted }))
                                    .child(format!(
                                        "{} · {name}",
                                        if male { "男声" } else { "女声" }
                                    ))
                                    .on_click(cx.listener(move |p, _, _, cx| {
                                        p.playback = None;
                                        if let Some(ed) = &mut p.voice_editor {
                                            ed.male[i] = male;
                                        }
                                        cx.notify();
                                    }))
                            }))
                    }))
            }
            Provider::Api => {
                let item = |label: &'static str, field: &Field| {
                    row()
                        .child(div().w(px(70.)).child(label))
                        .child(div().flex_1().min_w_0().child(Input::new(field).small()))
                };
                column().gap_2()
                    .child(row().justify_between().child(heading("OpenAI 兼容语音接口"))
                        .when(self.config.speech.api.credential_ref.is_some(),|r|r.child(button("clear-voice-key","清除密钥",false,cx,|p,w,cx|p.forget_voice_key(w,cx)))))
                    .child(item("服务地址",&ed.address))
                    .child(item("API 密钥",&ed.key))
                    .child(item("模型",&ed.model))
                    .child(row().children(Voice::ALL.map(|voice|column().flex_1().min_w_0().gap_1()
                        .child(small(cx,format!("{}音色 ID",voice.label())))
                        .child(Input::new(&ed.voices[voice.index()]).small()))))
                    .child(small(cx,"填写基础地址或完整 /audio/speech 地址，服务需返回 WAV。试听发送固定例句，启用后仅在点击朗读时发送对应文本，可能计费。"))
            }
        };
        let ready = ed.provider != Provider::Kokoro || ed.installed;
        column()
            .child(top)
            .child(
                div()
                    .p_3()
                    .rounded_lg()
                    .border_1()
                    .border_color(rgb(c.line))
                    .child(motion::swap(
                        body,
                        "voice-options",
                        ed.provider as usize,
                        self.config.motion,
                    )),
            )
            .when(ready, |v| {
                v.child(
                    row()
                        .justify_between()
                        .flex_wrap()
                        .child(self.voice_samples(cx))
                        .child(button(
                            "use-voice",
                            "保存并使用",
                            true,
                            cx,
                            |p, w, cx| p.save_voice(w, cx),
                        )),
                )
            })
    }
}
