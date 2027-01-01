//! Short, input-driven transitions. GPUI keeps the spring velocity when a
//! control changes direction and stops scheduling frames once it settles.
use super::*;
use std::time::{Duration, Instant};

pub(super) fn glide(
    view: Div,
    id: impl Into<ElementId>,
    target: f32,
    enabled: bool,
    apply: impl FnOnce(Div, f32) -> Div + 'static,
) -> AnyElement {
    if !enabled {
        return apply(view, target).into_any_element();
    }
    // Critical damping, in logical pixels. No overshoot at the ends of a track.
    view.with_spring(
        id,
        SpringAnimation::new(SpringConfig::new(1600., 80., 1.))
            .to(target)
            .with_epsilon(0.15),
        apply,
    )
    .into_any_element()
}

fn ease_out(t: f32) -> f32 {
    1. - (1. - t).powi(3)
}

// One outstanding frame per window. Content only owns height. A page switch
// owns both dimensions until its final frame, so layout can't fight the resize.
#[derive(Clone, Copy, Default)]
pub(super) struct Sizing {
    pub measurement: Option<(i32, usize)>,
    run: Option<Resize>,
    #[cfg(feature = "visual-tests")]
    changes: u32,
}

#[derive(Clone, Copy)]
struct Resize {
    from: Size<Pixels>,
    to: Size<Pixels>,
    start: Instant,
    frames: u8,
    last: u8,
}

impl Sizing {
    pub fn destination(self) -> Option<Size<Pixels>> {
        self.run.map(|r| r.to)
    }

    pub fn page_size(self) -> Option<Size<Pixels>> {
        self.destination().filter(|_| self.measurement.is_none())
    }

    fn request(
        &mut self,
        measurement: Option<(i32, usize)>,
        from: Size<Pixels>,
        to: Size<Pixels>,
        animate: bool,
        now: Instant,
    ) -> bool {
        if measurement.is_some() && (self.page_size().is_some() || self.measurement == measurement)
        {
            return false;
        }
        self.measurement = measurement;
        let queued = self.run.is_some();
        let distance = (from.width - to.width)
            .abs()
            .max((from.height - to.height).abs());
        if distance < px(1.) && !queued {
            return false;
        }
        // Small changes (e.g. a wrapped input line) settle in a single frame.
        let frames = if !animate || distance < px(32.) {
            1
        } else if measurement.is_some() {
            10
        } else {
            12
        };
        self.run = Some(Resize {
            from,
            to,
            start: now,
            frames,
            last: 0,
        });
        !queued
    }

    // Limit native resizes even on high refresh displays. Skip missed frames
    // rather than replaying them when layout or the compositor was busy.
    fn sample(&mut self, now: Instant, animate: bool) -> Option<Size<Pixels>> {
        let r = self.run.as_mut()?;
        let frame = (now.saturating_duration_since(r.start).as_secs_f32() * 60.).round() as u8;
        if !animate || r.frames == 1 || frame >= r.frames {
            let end = r.to;
            self.run = None;
            return Some(end);
        }
        if frame <= r.last {
            return None;
        }
        r.last = frame;
        let t = frame as f32 / r.frames as f32;
        // A gentle start, then decelerate to zero without overshooting.
        let t = t * (0.6 + t * (1.8 - 1.4 * t));
        let lerp = |a: Pixels, b: Pixels| a + (b - a) * t;
        Some(size(
            lerp(r.from.width, r.to.width),
            lerp(r.from.height, r.to.height),
        ))
    }
}

impl Panel {
    pub(super) fn resize_page(&self, to: Size<Pixels>, w: &mut Window, cx: &Context<Self>) {
        self.start_resize(None, to, cx.entity().downgrade(), w, cx);
    }

    pub(super) fn start_resize(
        &self,
        measurement: Option<(i32, usize)>,
        to: Size<Pixels>,
        panel: WeakEntity<Self>,
        w: &mut Window,
        cx: &App,
    ) {
        let mut sizing = self.measured.get();
        let animate = self.config.motion
            && !cx.reduce_motion()
            && (measurement.is_none() || (self.anchor.is_none() && !self.streaming));
        let schedule = sizing.request(measurement, w.viewport_size(), to, animate, Instant::now());
        self.measured.set(sizing);
        if schedule {
            Self::resize_frame(panel, w);
        }
    }

    fn resize_frame(panel: WeakEntity<Self>, w: &mut Window) {
        w.on_next_frame(move |w, cx| {
            let Some(view) = panel.upgrade() else { return };
            let p = view.read(cx);
            let mut sizing = p.measured.get();
            if w.is_maximized()
                || w.is_fullscreen()
                || sizing
                    .measurement
                    .is_some_and(|(_, generation)| p.editor.is_some() || p.transition != generation)
            {
                sizing.run = None;
                p.measured.set(sizing);
                return;
            }
            let page = sizing.measurement.is_none();
            let animate = p.config.motion && !cx.reduce_motion() && (page || !p.streaming);
            let next = sizing.sample(Instant::now(), animate);
            let anchor = p.anchor.filter(|point| {
                !page
                    && (!p.services.preview
                        || matches!(point, light_dict::platform::CardAnchor::Region(_)))
            });
            if sizing.run.is_some() {
                Self::resize_frame(panel, w);
            } else if page {
                // Measure the destination view once, including when the last
                // frame rounded to the previous device pixel.
                cx.notify(view.entity_id());
            }
            let current = w.viewport_size();
            let next = next.filter(|s| {
                (s.width - current.width).abs() >= px(1.)
                    || (s.height - current.height).abs() >= px(1.)
            });
            #[cfg(feature = "visual-tests")]
            if next.is_some() {
                sizing.changes += 1;
            }
            view.read(cx).measured.set(sizing);
            let Some(target) = next else { return };
            if let Some(point) = anchor {
                native::resize_card(w, point, target, cx);
                return;
            }
            #[cfg(windows)]
            native::resize_panel(w, target, cx);
            #[cfg(target_os = "macos")]
            w.resize(target);
        });
    }
}

const TRANSITION: Duration = Duration::from_millis(145);

pub(super) fn enter(
    view: Div,
    id: impl Into<ElementId>,
    enabled: bool,
    offset: Point<f32>,
) -> AnyElement {
    if !enabled {
        return view.into_any_element();
    }
    view.with_animation(
        id,
        Animation::new(TRANSITION).with_easing(ease_out),
        move |view, t| {
            // A relative offset leaves the measured content height unchanged.
            // Keep text on whole pixels and legible even on the first frame.
            let rest = 1. - t;
            view.relative()
                .left(px((offset.x * rest).round()))
                .top(px((offset.y * rest).round()))
                .opacity(1. - 0.42 * rest)
        },
    )
    .into_any_element()
}

// Changing tabs replaces content immediately. Only the incoming text travels,
// with a short, bounded offset in the direction of the newly selected tab.
pub(super) fn swap(view: Div, id: &'static str, index: usize, enabled: bool) -> AnyElement {
    let target = index as f32 * 100.;
    glide(view, id, target, enabled, move |v, pos| {
        let remaining = ((target - pos) / 100.).clamp(-1., 1.);
        v.relative()
            .left(px((remaining * 5.).round()))
            .opacity(1. - 0.32 * remaining.abs())
    })
}

pub(super) fn progress(id: impl Into<ElementId>, fraction: f32, enabled: bool, cx: &App) -> Div {
    let c = palette(cx);
    div().h(px(5.)).rounded_full().bg(rgb(c.soft)).child(glide(
        div().h_full().rounded_full().bg(rgb(c.accent)),
        id,
        fraction.clamp(0., 1.) * 1000.,
        enabled,
        |v, x| v.w(relative((x / 1000.).clamp(0., 1.))),
    ))
}

#[cfg(feature = "visual-tests")]
impl Panel {
    pub(crate) fn resize_stats(&self) -> (u32, bool) {
        let state = self.measured.get();
        (state.changes, state.run.is_some())
    }

    pub(crate) fn preview_motion(
        &mut self,
        page: i32,
        step: usize,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        assert!(self.services.preview);
        match (page, step) {
            (67, 0) => {
                self.transition += 1;
                self.preview_sense(63, w, cx);
                self.close_sense(w, cx);
            }
            (67, 1) => self.context_for_word(w, cx),
            (67, 2) => self.busy = true,
            (67, 3) => {
                self.close_sense(w, cx);
            }
            (67, 4) => self.toggle_definitions(),
            (67, 5) => {
                self.config.motion = false;
                self.toggle_definitions();
            }
            (67, 6) => {
                self.config.motion = true;
                self.reset();
                self.original.clear();
                self.input.update(cx, |s, cx| s.set_value("", w, cx));
            }
            (68, 0) => {
                self.navigate(Page::General, w, cx);
                assert_eq!(self.startup, Ok(false));
                self.toggle_startup(cx);
                assert_eq!(self.startup, Ok(true));
            }
            (68, 1) => self.navigate(Page::Updates, w, cx),
            (68, 2) => self.config.auto_check_updates = true,
            (68, 3) => self.preview_speech(53, w, cx),
            (68, 4) => self.preview_speech(54, w, cx),
            (68, 5) => {
                self.config.motion = false;
                self.navigate(Page::General, w, cx);
                assert_eq!(self.startup, Ok(true));
                self.toggle_startup(cx);
                assert_eq!(self.startup, Ok(false));
            }
            (69, 0 | 2 | 4) => {
                self.config.motion = step != 4;
                self.show_settings(w, cx);
            }
            (69, 1 | 3 | 5) => self.back_to_search(w, cx),
            _ => unreachable!(),
        }
        cx.notify();
    }
}

#[cfg(test)]
mod tests {
    use super::{Duration, Instant, Sizing, preferences_size, px, search_size, size};

    #[test]
    fn bounds_native_work_and_skips_missed_frames() {
        let mut state = Sizing::default();
        let now = Instant::now();
        let to = preferences_size();
        assert!(state.request(None, search_size(), to, true, now));
        let samples: Vec<_> = (0..=400)
            .filter_map(|ms| state.sample(now + Duration::from_millis(ms), true))
            .collect();
        assert_eq!(samples.len(), 12);
        assert!(
            samples
                .windows(2)
                .all(|s| s[0].width < s[1].width && s[0].height < s[1].height)
        );
        assert_eq!(samples.last(), Some(&to));
        assert!(state.destination().is_none());
        assert!(state.request(None, to, search_size(), true, now));
        assert_eq!(
            state.sample(now + Duration::from_millis(300), true),
            Some(search_size())
        );
        assert!(state.run.is_none());
    }

    #[test]
    fn query_retargets_in_flight_and_page_owns_both_axes() {
        let mut state = Sizing::default();
        let now = Instant::now();
        let from = search_size();
        let tall = size(from.width, px(500.));
        assert!(state.request(Some((500, 1)), from, tall, true, now));
        let halfway = now + Duration::from_millis(83);
        let mid = state.sample(halfway, true).unwrap();
        assert!(mid.height > from.height && mid.height < tall.height);
        assert!(!state.request(Some((500, 1)), mid, tall, true, halfway));
        assert!(!state.request(Some((140, 2)), mid, from, true, halfway));
        let smaller = state
            .sample(halfway + Duration::from_millis(17), true)
            .unwrap();
        assert!(smaller.height < mid.height && smaller.height > from.height);
        assert!(!state.request(None, smaller, preferences_size(), true, halfway));
        assert!(!state.request(Some((500, 3)), smaller, tall, true, halfway));
        assert_eq!(state.page_size(), Some(preferences_size()));
        assert_eq!(state.sample(halfway, false), Some(preferences_size()));
        assert!(state.run.is_none());
    }

    #[test]
    fn small_and_disabled_changes_only_take_one_frame() {
        let mut state = Sizing::default();
        let now = Instant::now();
        let from = search_size();
        let to = size(from.width, from.height + px(23.));
        assert!(state.request(Some((163, 1)), from, to, true, now));
        assert_eq!(state.sample(now, true), Some(to));
        assert!(!state.request(Some((163, 1)), to, to, true, now));
        assert!(state.request(None, to, preferences_size(), false, now));
        assert_eq!(state.sample(now, true), Some(preferences_size()));
        assert!(state.run.is_none());
    }
}
