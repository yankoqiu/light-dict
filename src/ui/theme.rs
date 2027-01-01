use gpui::{App, Global, Hsla, Window, rgb};
use gpui_component::{Theme, ThemeMode};
use light_dict::settings::{Appearance, Settings};

/// Surfaces and type are shared by the query panel, library and preferences.
/// A chosen color can be arbitrarily bright or dark, so give text and solid
/// buttons distinct shades instead of using the raw swatch for both.
#[derive(Clone, Copy)]
pub(super) struct Palette {
    pub paper: u32,
    pub soft: u32,
    pub sidebar: u32,
    pub raised: u32,
    pub hover: u32,
    pub line: u32,
    pub border: u32,
    pub ink: u32,
    pub text: u32,
    pub muted: u32,
    pub icon: u32,
    pub faint: u32,
    pub track: u32,
    pub danger: u32,
    pub accent: u32,
    pub button: u32,
    pub pressed: u32,
    pub wash: u32,
    pub tint: u32,
    pub highlight: u32,
    pub selection: u32,
}
impl Global for Palette {}

pub(super) fn palette(cx: &App) -> Palette {
    *cx.global::<Palette>()
}

pub(super) fn mix(from: u32, to: u32, percent: u32) -> u32 {
    let channel = |shift: u32| {
        let a = (from >> shift) & 255;
        let b = (to >> shift) & 255;
        ((a * (100 - percent) + b * percent + 50) / 100) << shift
    };
    channel(16) | channel(8) | channel(0)
}

/// The theme stores opaque sRGB. Flatten an optional picker alpha against
/// the current window surface so the selected swatch stays the same on reload.
pub(super) fn swatch_rgb(value: Hsla, paper: u32) -> u32 {
    let rgba = value.to_rgb();
    let bg = rgb(paper);
    let byte = |fg: f32, bg: f32| ((fg * rgba.a + bg * (1. - rgba.a)) * 255.).round() as u32;
    byte(rgba.r, bg.r) << 16 | byte(rgba.g, bg.g) << 8 | byte(rgba.b, bg.b)
}

fn luminance(color: u32) -> f32 {
    let channel = |shift: u32| {
        let s = ((color >> shift) & 255) as f32 / 255.;
        if s <= 0.04045 {
            s / 12.92
        } else {
            ((s + 0.055) / 1.055).powf(2.4)
        }
    };
    0.2126 * channel(16) + 0.7152 * channel(8) + 0.0722 * channel(0)
}

pub(super) fn check_color(background: u32) -> u32 {
    if luminance(background) > 0.18 {
        0x0b1624
    } else {
        0xffffff
    }
}

fn readable(color: u32, background: u32) -> u32 {
    let bg = luminance(background) + 0.05;
    let target = if bg > 0.23 { 0 } else { 0xffffff };
    for step in 0..=20 {
        let shade = mix(color, target, step * 5);
        let fg = luminance(shade) + 0.05;
        if fg.max(bg) >= 4.5 * fg.min(bg) {
            return shade;
        }
    }
    target
}

impl Palette {
    fn new(color: u32, dark: bool) -> Self {
        let pair = |light, night| if dark { night } else { light };
        let paper = pair(0xffffff, 0x171b23);
        let base = readable(color, paper);
        // Keep very dark custom fills visible against dark surfaces as well.
        let button = if dark && luminance(color) < 0.14 {
            readable(mix(base, color, 28), 0xffffff)
        } else {
            readable(color, 0xffffff)
        };
        let tint = mix(paper, base, pair(9, 19));
        let highlight = mix(paper, base, pair(14, 26));
        Self {
            paper,
            soft: pair(0xf1f4f8, 0x262d39),
            sidebar: pair(0xf5f7fa, 0x11151c),
            raised: pair(0xffffff, 0x384355),
            hover: pair(0xe8edf4, 0x303949),
            line: pair(0xe5eaf1, 0x2f3744),
            border: pair(0xd8e0eb, 0x414c5b),
            ink: pair(0x141b27, 0xf1f5fc),
            text: pair(0x303c4e, 0xd8e0ed),
            muted: pair(0x606e81, 0xa9b5c8),
            icon: pair(0x576578, 0xb8c3d5),
            faint: pair(0x8894a5, 0x8998b0),
            track: pair(0xbac5d2, 0x536175),
            danger: pair(0xb33e36, 0xff9d90),
            accent: readable(color, highlight),
            button,
            pressed: mix(button, 0, 14),
            wash: mix(paper, base, pair(4, 9)),
            tint,
            highlight,
            selection: mix(paper, base, pair(23, 35)),
        }
    }
}

pub(super) fn apply(s: &Settings, w: &Window, cx: &mut App) {
    preview(s.appearance, s.theme_color, w, cx);
}

pub(super) fn preview(appearance: Appearance, color: u32, w: &Window, cx: &mut App) {
    let mode = match appearance {
        Appearance::System => ThemeMode::from(w.appearance()),
        Appearance::Light => ThemeMode::Light,
        Appearance::Dark => ThemeMode::Dark,
    };
    let c = Palette::new(color, mode.is_dark());
    cx.set_global(c);
    if Theme::global(cx).mode != mode {
        Theme::change(mode, None, cx);
    }
    // Native GPUI components (inputs, menus, tooltips, color picker) must
    // use the same surfaces and focus/selection colors as our custom rows.
    Theme::update(cx, |theme| {
        let t = &mut theme.colors;
        t.background = rgb(c.paper).into();
        t.foreground = rgb(c.ink).into();
        t.muted = rgb(c.soft).into();
        t.muted_foreground = rgb(c.muted).into();
        t.border = rgb(c.line).into();
        t.input = rgb(c.border).into();
        t.popover = t.background;
        t.popover_foreground = t.foreground;
        t.tab_bar_segmented = t.muted;
        t.tab_active = rgb(c.raised).into();
        t.tab_foreground = t.muted_foreground;
        t.tab_active_foreground = t.foreground;
        t.list = t.background;
        t.list_hover = rgb(c.wash).into();
        t.list_active = rgb(c.tint).into();
        t.accent = t.list_active;
        t.accent_foreground = rgb(c.accent).into();
        t.link = t.accent_foreground;
        t.ring = t.link;
        t.caret = t.link;
        t.selection = rgb(c.selection).into();
        t.primary = rgb(c.button).into();
        t.primary_foreground = rgb(0xffffff).into();
        t.primary_hover = rgb(c.pressed).into();
        t.primary_active = t.primary_hover;
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn picker_preserves_srgb_and_flattens_transparency() {
        for color in [0x1669df, 0x079897, 0x8056df, 0x018c80, 0x403d3e] {
            assert_eq!(swatch_rgb(rgb(color).into(), 0xffffff), color);
        }
        assert_eq!(swatch_rgb(gpui::hsla(0., 0., 0., 0.5), 0xffffff), 0x808080);
    }

    #[test]
    fn arbitrary_accent_colors_keep_labels_readable() {
        for dark in [false, true] {
            for seed in [
                0, 0xffffff, 0xffff00, 0x888888, 0x0000ff, 0x1669df, 0xe24062,
            ] {
                let c = Palette::new(seed, dark);
                for (fg, bg) in [
                    (c.button, 0xffffff),
                    (c.accent, c.highlight),
                    (c.accent, c.paper),
                    (c.accent, c.tint),
                ] {
                    let a = luminance(fg) + 0.05;
                    let b = luminance(bg) + 0.05;
                    assert!(a.max(b) / a.min(b) >= 4.5, "{fg:06x} over {bg:06x}");
                }
            }
        }
    }
}
