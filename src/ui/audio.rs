use super::*;
use light_dict::speech::{Provider, engine, offline};
use std::sync::{
    Mutex,
    atomic::{AtomicBool, Ordering},
};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Track {
    Word(Accent),
    Original,
    Translation,
    Sample(Voice),
}

pub(super) struct Playback {
    track: Track,
    stop: Arc<AtomicBool>,
}

impl Drop for Playback {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

fn play_offline(text: String, voice: Voice, male: bool, stop: &Arc<AtomicBool>) -> Result<()> {
    let root = light_dict::data_dir()?;
    let Some(head) = offline::segments(&text).next() else {
        return Ok(());
    };
    let first = engine::synthesize(&root, head, voice, male, stop)?;
    if stop.load(Ordering::Relaxed) {
        return Ok(());
    }
    if head.len() == text.trim().len() {
        return native::play_wav(&first, stop);
    }

    // A rendezvous channel limits work to one segment ahead. Dropping the
    // receiver on stop or playback failure releases a blocked producer.
    let (send, ready) = std::sync::mpsc::sync_channel(0);
    let cancel = stop.clone();
    std::thread::spawn(move || {
        for part in offline::segments(&text).skip(1) {
            if cancel.load(Ordering::Relaxed) {
                break;
            }
            let audio = engine::synthesize(&root, part, voice, male, &cancel);
            let failed = audio.is_err();
            if send.send(audio).is_err() || failed {
                break;
            }
        }
    });
    native::play_wav(&first, stop)?;
    for audio in ready {
        if stop.load(Ordering::Relaxed) {
            break;
        }
        native::play_wav(&audio?, stop)?;
    }
    Ok(())
}

impl Panel {
    pub(super) fn refresh_voices(&self) {
        let tx = self.updates.clone();
        std::thread::spawn(move || {
            let _ = tx.send_blocking(Update::Voices(native::voices()));
        });
    }

    pub(super) fn playing(&self, track: Track) -> bool {
        self.playback.as_ref().is_some_and(|p| p.track == track)
    }

    pub(super) fn missing_voice(&self, voice: Voice) -> bool {
        self.voice_provider() == Provider::System
            && self.voices.as_ref().is_some_and(|v| !v.contains(&voice))
    }

    pub(super) fn play(
        &mut self,
        track: Track,
        voice: Voice,
        text: String,
        cx: &mut Context<Self>,
    ) {
        let stop_current = self.playing(track);
        self.playback = None;
        cx.notify();
        if stop_current || text.trim().is_empty() {
            return;
        }
        if self.missing_voice(voice) {
            if self.editor.is_some() {
                self.flash(voice.missing(), cx);
            } else {
                self.notice = voice.missing().into();
            }
            #[cfg(windows)]
            cx.open_url("ms-settings:speech");
            #[cfg(target_os = "macos")]
            cx.open_url("x-apple.systempreferences:com.apple.preference.universalaccess");
            return;
        }
        if Voice::ALL.iter().any(|v| v.missing() == self.notice) {
            self.notice.clear();
        }
        let (config, typed) = self.playback_config(cx);
        let services = self.services.clone();
        let stop = Arc::new(AtomicBool::new(false));
        self.playback = Some(Playback {
            track,
            stop: stop.clone(),
        });
        let tx = self.updates.clone();
        std::thread::spawn(move || {
            // Wait off the UI thread for the previous voice to stop, even across panels.
            static PLAYER: Mutex<()> = Mutex::new(());
            let lock = PLAYER.lock().unwrap_or_else(|e| e.into_inner());
            if stop.load(Ordering::Relaxed) {
                return;
            }
            let result = (|| {
                let bytes = match config.provider {
                    Provider::System => return native::speak(&text, voice, &stop),
                    Provider::Kokoro => {
                        return play_offline(text, voice, config.male[voice.index()], &stop);
                    }
                    Provider::Api => services
                        .runtime()?
                        .block_on(config.api.synthesize(&text, voice, &Vault, &typed, &stop))?,
                };
                if stop.load(Ordering::Relaxed) {
                    return Ok(());
                }
                native::play_wav(&bytes, &stop)
            })();
            drop(lock);
            let _ = tx.send_blocking(Update::Spoken(stop, result));
        });
    }

    fn audio_button(
        &self,
        track: Track,
        voice: Voice,
        compact: bool,
        cx: &Context<Self>,
    ) -> Stateful<Div> {
        let c = palette(cx);
        let playing = self.playing(track);
        let missing = self.missing_voice(voice);
        let (id, label) = match track {
            Track::Sample(_) => (voice.locale(), voice.label()),
            Track::Original => ("speak-source", "原文"),
            Track::Translation => ("speak-translation", "译文"),
            Track::Word(_) => unreachable!(),
        };
        let (glyph, hint) = if playing {
            (Glyph::Stop, "停止朗读".to_owned())
        } else if missing {
            (
                Glyph::Download,
                format!("{}，点击打开系统设置", voice.missing()),
            )
        } else if matches!(track, Track::Sample(_)) {
            (
                Glyph::Speaker,
                format!("试听{} · {}", voice.label(), self.voice_provider().label()),
            )
        } else {
            (
                Glyph::Speaker,
                format!(
                    "朗读{label} · {} · {}",
                    voice.label(),
                    self.voice_provider().label()
                ),
            )
        };
        let color = if playing {
            c.accent
        } else if missing {
            c.muted
        } else {
            c.icon
        };
        row()
            .id(id)
            .flex_shrink_0()
            .gap_1()
            .h(px(26.))
            .px(px(if compact { 3. } else { 6. }))
            .rounded_md()
            .cursor_pointer()
            .when(playing, |v| v.bg(rgb(c.tint)))
            .hover(move |v| v.bg(rgb(c.tint)))
            .child(icon(glyph, if compact { 14. } else { 16. }, color))
            .child(small(cx, label).text_color(rgb(color)))
            .tooltip(move |w, cx| gpui_component::tooltip::Tooltip::new(hint.clone()).build(w, cx))
            .on_click(cx.listener(move |p, _, _, cx| {
                let text = match track {
                    Track::Original => p.original.clone(),
                    Track::Translation => p.translation.clone(),
                    Track::Sample(Voice::Mandarin) => "你好，欢迎使用轻词。".into(),
                    Track::Sample(Voice::English(_)) => "How are you today?".into(),
                    Track::Word(_) => unreachable!(),
                };
                p.play(track, voice, text, cx);
            }))
    }

    pub(super) fn sentence_audio(
        &self,
        translated: bool,
        compact: bool,
        cx: &Context<Self>,
    ) -> Stateful<Div> {
        let direction = self
            .direction
            .unwrap_or_else(|| query::direction(&self.original));
        let voice = Voice::sentence(
            direction,
            translated,
            self.config.accents(),
            if self.voice_provider() == Provider::System {
                self.voices.as_deref().unwrap_or_default()
            } else {
                &Voice::ALL
            },
        );
        let track = if translated {
            Track::Translation
        } else {
            Track::Original
        };
        self.audio_button(track, voice, compact, cx)
    }

    pub(super) fn voice_samples(&self, cx: &Context<Self>) -> Div {
        row()
            .gap_1()
            .child(small(cx, "试听"))
            .children(Voice::ALL.map(|v| self.audio_button(Track::Sample(v), v, false, cx)))
            .when(self.voice_provider() == Provider::System, |v| {
                v.child(action(
                    "refresh-voices",
                    Glyph::Retry,
                    "重新检测系统语音",
                    cx,
                    |p, _, _| p.refresh_voices(),
                ))
            })
    }
}
