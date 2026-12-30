//! What takes its colour from a palette; hues and steps are in `themes/design.json`.

use super::design::save_fonts;
use super::palette::{self, STEPS, Tint};
use super::{Letters, Typeface, code, design, fonts, save_number};
use gpui_kit::component::{ActiveTheme as _, Colorize as _, Theme, ThemeConfig, ThemeRegistry};
use gpui_kit::*;
use serde::Deserialize;
use std::rc::Rc;

/// What has a hue of its own.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Deserialize)]
pub enum Palette {
    Focus,
    Unread,
    Deleted,
    Added,
    Waves,
}

impl Palette {
    pub const ALL: [Self; 5] = [Self::Focus, Self::Unread, Self::Deleted, Self::Added, Self::Waves];

    pub fn label(self) -> &'static str {
        match self {
            Self::Focus => "Focus",
            Self::Unread => "Unread",
            Self::Deleted => "Deleted",
            Self::Added => "Added",
            Self::Waves => "Waves",
        }
    }

    pub fn parts(self) -> &'static [Part] {
        match self {
            Self::Focus => &[Part::Focus],
            Self::Unread => &[Part::Unread],
            Self::Deleted => &[Part::DeletedLines, Part::DeletedWords, Part::Deletions],
            Self::Added => &[Part::AddedLines, Part::AddedWords, Part::Additions],
            Self::Waves => &[Part::Waves],
        }
    }
}

/// What takes a step of a palette.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Deserialize)]
pub enum Part {
    Focus,
    Unread,
    DeletedLines,
    AddedLines,
    DeletedWords,
    AddedWords,
    Deletions,
    Additions,
    Waves,
}

impl Part {
    pub fn label(self) -> &'static str {
        match self {
            Self::Focus => "Focus",
            Self::Unread => "Unread",
            Self::DeletedLines => "Deleted lines",
            Self::AddedLines => "Added lines",
            Self::DeletedWords => "Deleted words",
            Self::AddedWords => "Added words",
            Self::Deletions => "Deleted, numbers",
            Self::Additions => "Added, numbers",
            Self::Waves => "Waves",
        }
    }

    fn palette(self) -> Palette {
        match self {
            Self::Focus => Palette::Focus,
            Self::Unread => Palette::Unread,
            Self::DeletedLines | Self::DeletedWords | Self::Deletions => Palette::Deleted,
            Self::AddedLines | Self::AddedWords | Self::Additions => Palette::Added,
            Self::Waves => Palette::Waves,
        }
    }

    /// Lies over other colours and lets them through.
    fn is_over(self) -> bool {
        matches!(self, Self::DeletedWords | Self::AddedWords | Self::Waves)
    }
}

pub fn tint(palette: Palette) -> Tint {
    design().tints[&palette]
}

/// From 1, as Radix counts them.
pub fn step(part: Part) -> usize {
    design().steps[&part]
}

/// The twelve steps of a hue in the theme on screen.
pub fn scale(tint: Tint, cx: &App) -> [Hsla; STEPS] {
    palette::scale(tint, cx.theme().is_dark(), code::back(cx))
}

pub fn color(part: Part, cx: &App) -> Hsla {
    let color = scale(tint(part.palette()), cx)[step(part) - 1];
    if part.is_over() { palette::see_through(color, code::back(cx), 0.) } else { color }
}

pub fn save_typeface(letters: Letters, typeface: &Typeface, cx: &mut App) {
    save_fonts(letters, typeface);
    show_themes(cx);
}

pub fn save_tint(palette: Palette, Tint { hue, intensity }: Tint, cx: &mut App) {
    let name = format!("{palette:?}");
    save_number(&["tints", &name, "hue"], hue);
    save_number(&["tints", &name, "intensity"], intensity);
    show_themes(cx);
}

pub fn save_step(part: Part, step: usize, cx: &mut App) {
    save_number(&["steps", &format!("{part:?}")], step as f32);
    show_themes(cx);
}

fn show_themes(cx: &mut App) {
    put_themes(cx);
    Theme::change(cx.theme().mode, None, cx);
    cx.refresh_windows();
}

const THEMES: [&str; 2] = ["Fidele Light", "Fidele Dark"];

/// Takes the app's themes as they are on disk, with the focus colour and the fonts in them.
pub fn put_themes(cx: &mut App) {
    let (tint, step) = (tint(Palette::Focus), step(Part::Focus));
    let themes = ThemeRegistry::global(cx).themes();

    let [light, dark] = [false, true].map(|is_dark| {
        let focus = palette::scale(tint, is_dark, code::back_of(is_dark))[step - 1];
        themes.get(THEMES[usize::from(is_dark)]).map(|theme| with_design(theme, focus, cx))
    });

    Theme::update(cx, |theme| {
        if let Some(light) = light {
            theme.light_theme = light;
        }

        if let Some(dark) = dark {
            theme.dark_theme = dark;
        }
    });
}

fn with_design(theme: &Rc<ThemeConfig>, focus: Hsla, cx: &App) -> Rc<ThemeConfig> {
    let mut theme = ThemeConfig::clone(theme);
    fonts::put_in(&mut theme, cx);
    // GPUI Kit makes the colours of hovered and pressed buttons from this one.
    theme.colors.primary = Some(focus.to_hex().into());
    theme.colors.selection = Some(focus.opacity(0.4).to_hex().into());
    Rc::new(theme)
}
