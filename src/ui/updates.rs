use super::*;
use light_dict::update::{self, Installer, Progress, Release};
use std::time::Duration;

// The tray can replace a panel at any time. Keep one check/download per application.
#[derive(Default)]
struct Updates {
    auto: bool,
    history: History,
    release: Option<Release>,
    phase: Phase,
}

impl Global for Updates {}

impl Updates {
    fn can_check(&self) -> bool {
        matches!(
            self.phase,
            Phase::Idle | Phase::Current | Phase::Available | Phase::Failed(_)
        )
    }

    fn check_due(&self, now: i64) -> bool {
        let elapsed = now.saturating_sub(self.history.attempted);
        self.auto && self.can_check() && !(0..86_400).contains(&elapsed)
    }
}

#[derive(Default)]
enum Phase {
    #[default]
    Idle,
    Checking,
    Current,
    Available,
    Downloading(Arc<Progress>),
    Ready(Installer, Option<&'static str>),
    Opening,
    Failed(&'static str),
}

// Remember the last attempt across launches, never a download URL or executable path.
#[derive(Default, serde::Serialize, serde::Deserialize)]
struct History {
    attempted: i64,
    latest: Option<String>,
}

impl History {
    fn load() -> Self {
        let Some(dir) = light_dict::data_dir().ok() else {
            return Self::default();
        };
        let mut history = std::fs::read(dir.join("update-check.json"))
            .ok()
            .and_then(|b| serde_json::from_slice::<Self>(&b).ok())
            .unwrap_or_default();
        history.latest = history.latest.filter(|v| {
            matches!((semver::Version::parse(v),semver::Version::parse(update::CURRENT)),
                (Ok(new),Ok(old)) if new > old && new.pre.is_empty() && new.build.is_empty())
        });
        history
    }

    fn save(&self) {
        if let (Ok(dir), Ok(bytes)) = (light_dict::data_dir(), serde_json::to_vec(self)) {
            let _ = std::fs::write(dir.join("update-check.json"), bytes);
        }
    }
}

pub(crate) fn init(services: Arc<Services>, cx: &mut App) {
    if services.preview {
        cx.set_global(Updates::default());
        return;
    }
    let auto = light_dict::data_dir()
        .and_then(|dir| Settings::load(&dir))
        .is_ok_and(|s| s.auto_check_updates);
    cx.set_global(Updates {
        auto,
        history: History::load(),
        ..Default::default()
    });
    cx.spawn(async move |cx| {
        loop {
            cx.update(|cx| check_if_due(&services, cx));
            cx.background_executor()
                .timer(Duration::from_secs(3600))
                .await;
        }
    })
    .detach();
}

fn check_if_due(services: &Services, cx: &mut App) {
    if cx
        .global::<Updates>()
        .check_due(chrono::Utc::now().timestamp())
    {
        check(services, cx);
    }
}

pub(super) fn has_update(cx: &App) -> bool {
    cx.try_global::<Updates>()
        .is_some_and(|u| u.history.latest.is_some())
}

pub(super) fn check(services: &Services, cx: &mut App) {
    let state = cx.global_mut::<Updates>();
    if services.preview || !state.can_check() {
        return;
    }
    let runtime = match services.runtime() {
        Ok(rt) => rt,
        Err(msg) => {
            state.phase = Phase::Failed(msg);
            return;
        }
    };
    state.phase = Phase::Checking;
    state.history.attempted = chrono::Utc::now().timestamp();
    state.release = None;
    cx.refresh_windows();
    let task = runtime.spawn(update::check());
    cx.spawn(async move |cx| {
        let result = task.await.unwrap_or(Err("检查更新失败，请重试"));
        cx.update(|cx| {
            let state = cx.global_mut::<Updates>();
            state.phase = match result {
                Ok(release) => {
                    state.history.latest = release.as_ref().map(|r| r.version().to_string());
                    state.release = release;
                    if state.release.is_some() {
                        Phase::Available
                    } else {
                        Phase::Current
                    }
                }
                Err(msg) => Phase::Failed(msg),
            };
            state.history.save();
            cx.refresh_windows();
        });
    })
    .detach();
}

fn download(services: &Services, cx: &mut App) {
    let state = cx.global_mut::<Updates>();
    if services.preview || !matches!(state.phase, Phase::Available | Phase::Failed(_)) {
        return;
    }
    let Some(release) = state.release.clone() else {
        return;
    };
    let runtime = match services.runtime() {
        Ok(rt) => rt,
        Err(msg) => {
            state.phase = Phase::Failed(msg);
            return;
        }
    };
    let progress = Arc::new(Progress::default());
    state.phase = Phase::Downloading(progress.clone());
    let watch = progress.clone();
    let task =
        runtime.spawn(async move { release.download(&light_dict::data_dir()?, &progress).await });
    cx.spawn(async move |cx| {
        let mut last = 0;
        while !task.is_finished() {
            cx.background_executor()
                .timer(Duration::from_millis(250))
                .await;
            let received = watch.received();
            if received != last {
                last = received;
                cx.update(|cx| cx.refresh_windows());
            }
        }
        let result = task.await.unwrap_or(Err("下载中断，请重试"));
        cx.update(|cx| {
            cx.global_mut::<Updates>().phase = match result {
                Ok(file) => Phase::Ready(file, None),
                Err(update::CANCELLED) => Phase::Available,
                Err(msg) => Phase::Failed(msg),
            };
            cx.refresh_windows();
        });
    })
    .detach();
}

fn install(services: Arc<Services>, cx: &mut App) {
    let state = cx.global_mut::<Updates>();
    if services.preview {
        return;
    }
    let Phase::Ready(installer, _) = &state.phase else {
        return;
    };
    let installer = installer.clone();
    let file = installer.clone();
    let runtime = match services.runtime() {
        Ok(rt) => rt,
        Err(msg) => {
            state.phase = Phase::Failed(msg);
            return;
        }
    };
    state.phase = Phase::Opening;
    let task = runtime.spawn_blocking(move || file.prepare());
    cx.spawn(async move |cx| {
        let result = task.await.unwrap_or(Err("无法校验安装包，请重新下载"));
        cx.update(|cx| {
            let busy = services
                .transfer()
                .is_some_and(|job| job.result().is_none())
                || services.voices.lock().ok().is_some_and(|slot| {
                    slot.as_ref().is_some_and(|job| job.result.get().is_none())
                });
            let next = match result {
                Err(msg) => Phase::Failed(msg),
                Ok(_) if busy => {
                    Phase::Ready(installer, Some("请等待词典或语音包安装完成后再更新"))
                }
                Ok(package) => match package.open() {
                    Ok(()) => return cx.quit(),
                    Err(msg) => Phase::Ready(installer, Some(msg)),
                },
            };
            cx.global_mut::<Updates>().phase = next;
            cx.refresh_windows();
        });
    })
    .detach();
}

impl Panel {
    pub(super) fn update_settings(&self, cx: &Context<Self>) -> Div {
        let c = palette(cx);
        let state = cx.global::<Updates>();
        let bytes = state.release.as_ref().and_then(Release::bytes);
        let mut actions = row().flex_wrap();
        let status = match &state.phase {
            Phase::Checking => "正在检查更新…".to_string(),
            Phase::Current => "已是最新版本".into(),
            Phase::Opening => "正在重新校验并打开安装包…".into(),
            Phase::Downloading(progress) => {
                let pct = progress.received() as f32 / bytes.unwrap_or(1) as f32;
                let progress = progress.clone();
                actions = actions
                    .child(
                        div()
                            .flex_1()
                            .h(px(5.))
                            .rounded_full()
                            .bg(rgb(c.soft))
                            .child(
                                div()
                                    .h_full()
                                    .rounded_full()
                                    .bg(rgb(c.accent))
                                    .w(relative(pct)),
                            ),
                    )
                    .child(button(
                        "cancel-update",
                        "取消",
                        false,
                        cx,
                        move |_, _, _| progress.cancel(),
                    ));
                format!("正在下载  {:.0}%", pct * 100.)
            }
            Phase::Ready(_, error) => {
                let mac = cfg!(target_os = "macos");
                actions = actions.child(button(
                    "open-update",
                    if mac {
                        "退出并打开安装包"
                    } else {
                        "退出并安装"
                    },
                    true,
                    cx,
                    |p, _, cx| install(p.services.clone(), cx),
                ));
                if let Some(message) = error {
                    *message
                } else if mac {
                    "校验通过，打开后将轻词拖入「应用程序」替换旧版"
                } else {
                    "安装包校验通过，退出轻词后按安装向导完成更新"
                }
                .into()
            }
            Phase::Failed(msg) => (*msg).into(),
            Phase::Available if bytes.is_none() => "未找到可校验的安装包，请前往发布页查看".into(),
            Phase::Available => "下载完成后，由你决定何时安装".into(),
            Phase::Idle if state.history.latest.is_some() => {
                "上次检查发现新版本，请重新检查后下载".into()
            }
            Phase::Idle => "检查 GitHub 上的最新正式版".into(),
        };
        if state.can_check() {
            if let Some(size) = bytes {
                let label = if matches!(state.phase, Phase::Failed(_)) {
                    "重试下载"
                } else {
                    "下载更新"
                };
                actions = actions.child(button(
                    "download-update",
                    format!("{label}  {:.1} MB", size as f64 / 1_000_000.),
                    true,
                    cx,
                    |p, _, cx| download(&p.services, cx),
                ));
            }
            actions = actions.child(button(
                "check-update",
                if matches!(state.phase, Phase::Idle) {
                    "检查更新"
                } else {
                    "重新检查"
                },
                bytes.is_none(),
                cx,
                |p, _, cx| check(&p.services, cx),
            ));
        }
        let version = state
            .history
            .latest
            .as_ref()
            .map(|v| format!("新版本 v{v}"))
            .unwrap_or_else(|| "轻词".to_owned());
        let page = state
            .release
            .as_ref()
            .map(Release::page)
            .unwrap_or_else(|| update::RELEASES.into());
        let card = well(cx)
            .p_5()
            .gap_4()
            .child(
                row().gap_3().child(logo(40.)).child(
                    column()
                        .gap_0()
                        .child(heading(version).text_size(px(17.)))
                        .child(small(cx, format!("当前版本 v{}", update::CURRENT))),
                ),
            )
            .child(rule(cx))
            .child(
                small(cx, status)
                    .text_color(rgb(
                        if matches!(state.phase, Phase::Failed(_) | Phase::Ready(_, Some(_))) {
                            c.danger
                        } else {
                            c.text
                        },
                    ))
                    .text_size(px(13.)),
            )
            .when(
                !matches!(state.phase, Phase::Checking | Phase::Opening),
                |s| s.child(actions),
            );
        let auto = well(cx).p_4().child(
            row()
                .gap_3()
                .child(
                    column()
                        .flex_1()
                        .min_w_0()
                        .gap_1()
                        .child(heading("自动检查更新"))
                        .child(small(
                            cx,
                            "每天检查一次，发现新版时显示小圆点，不自动下载。",
                        )),
                )
                .child(toggle(
                    "auto-check-updates",
                    self.config.auto_check_updates,
                    cx,
                    |p, cx| {
                        p.preference(cx, |s| s.auto_check_updates = !s.auto_check_updates);
                        cx.global_mut::<Updates>().auto = p.config.auto_check_updates;
                        check_if_due(&p.services, cx);
                    },
                )),
        );
        column().gap_4().child(card).child(auto).child(
            small(cx, "在 GitHub 查看更新说明 ↗")
                .id("update-release-notes")
                .cursor_pointer()
                .text_color(rgb(c.accent))
                .hover(|s| s.underline())
                .on_click(move |_, _, cx| cx.open_url(&page)),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::{Phase, Updates};
    use std::sync::Arc;

    #[test]
    fn automatic_checks_are_opt_in_and_rate_limited_across_restarts() {
        let mut state = Updates::default();
        let now = 1_800_000_000;
        assert!(!state.check_due(now));
        state.auto = true;
        assert!(state.check_due(now));
        state.history.attempted = now;
        let saved = serde_json::to_vec(&state.history).unwrap();
        state.history = serde_json::from_slice(&saved).unwrap();
        assert!(!state.check_due(now + 86_399));
        assert!(state.can_check());
        assert!(state.check_due(now + 86_400));
        assert!(state.check_due(now - 1));
        for phase in [
            Phase::Checking,
            Phase::Downloading(Arc::default()),
            Phase::Opening,
        ] {
            state.phase = phase;
            assert!(!state.check_due(now + 86_400));
            assert!(!state.can_check());
        }
    }
}
