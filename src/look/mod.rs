//! How things look: sizes, distances and the styles they make up. The numbers behind them are in `themes/design.json`,
//! fonts and most colours in `themes/fidele.json`.

mod choices;
pub mod code;
mod colours;
mod design;
pub mod docs;
mod file_types;
mod fonts;
mod grid;
pub mod note;
mod palette;
mod radix;
mod sidebar;
pub mod slider;
mod title;
pub mod tuner;

pub use choices::*;
pub use colours::*;
pub use design::{
    Design, Range, Typeface, committed_design, design, range_of, reload_design, save_number, words,
};
pub use fonts::{Axis, Letters, axes_of, families, look_again, outlined};
pub use grid::*;
pub use palette::Tint;
pub use sidebar::*;
pub use title::*;

use crate::windows::placement::{Grip, Side};
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::{ActiveTheme as _, Icon, IconName, Sizable as _, StyledExt as _, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use std::sync::Arc;

pub fn code_text() -> Pixels {
    px(design().code.font)
}

pub fn code_row() -> f32 {
    design().code.line
}

/// Of all that isn't code or a doc.
pub fn ui_text() -> Pixels {
    px(design().text.interface)
}

pub fn ui_line() -> Pixels {
    px(design().text.interface_line)
}

/// Numbers under each other are level.
fn even_digits() -> FontFeatures {
    FontFeatures(Arc::new(vec![("tnum".into(), 1)]))
}

const BRANCH: &[u8] = include_bytes!("icons/branch.svg");

fn button_icon_side() -> Pixels {
    px(design().icons.button)
}

fn icon(data: &'static [u8], side: Pixels, color: Hsla) -> Svg {
    svg().data(data).flex_none().size(side).text_color(color)
}

/// How wide an edge a hand can take hold of is, half of it outside the window, and how large a corner.
const EDGE: Pixels = px(8.);
const CORNER: Pixels = px(12.);

/// Comments have yellow windows. Only the front one has a shadow under it.
pub fn window_box(is_note: bool, is_front: bool, cx: &App) -> Div {
    let theme = cx.theme();
    let line = if is_note { theme.primary.opacity(0.6) } else { theme.foreground.opacity(0.12) };
    let soft = BoxShadow::new(px(0.), px(8.), theme.foreground.opacity(0.16)).blur_radius(px(12.));
    let radius = theme.radius_lg;

    v_flex()
        .absolute()
        .rounded(radius)
        .when(is_front, |this| this.shadow(vec![soft]))
        // The line around it. A shadow of one pixel keeps the window's radius, which makes its corners thicker.
        .child(div().absolute().inset(px(-1.)).rounded(radius + px(1.)).bg(line))
        .child(div().absolute().inset_0().rounded(radius).bg(theme.background))
}

pub fn window_title(is_note: bool, cx: &App) -> Div {
    let theme = cx.theme();

    let (border, background) = if is_note {
        (theme.primary.opacity(0.4), theme.primary.opacity(0.15))
    } else {
        (theme.border, theme.background)
    };

    h_flex()
        .h(px(design().title.height))
        .flex_none()
        .gap(px(design().title.gap))
        .pl(px(design().title.side))
        .pr(px((design().title.height - design().title.button) / 2.))
        // As much as the line under it, for the middle to be that of the whole height.
        .pt(px(1.))
        .rounded_t(theme.radius_lg)
        .border_b_1()
        .border_color(border)
        .bg(background)
        .text_size(ui_text())
}

/// A file's icon and `folder/name:line`, with the folder in grey.
pub fn path_title(path: &str, line: Option<usize>, cx: &App) -> Div {
    let (folder, name) = path.split_at(path.rfind('/').map_or(0, |slash| slash + 1));
    let grey = cx.theme().muted_foreground;

    let words = h_flex()
        .min_w_0()
        .overflow_hidden()
        .whitespace_nowrap()
        .child(div().min_w_0().truncate().text_color(grey).child(folder.to_owned()))
        .child(div().flex_none().font_medium().child(name.to_owned()))
        .children(line.map(|line| format!(":{line}")));

    // The icon is wider than its place, so it stands outside of what is cut.
    h_flex().min_w_0().gap(px(design().title.gap)).child(row_icon(name, None, cx)).child(words)
}

/// A title's main words, and something grey after them.
pub fn title(words: impl Into<SharedString>, more: Option<String>, cx: &App) -> Div {
    let more =
        more.map(|more| div().min_w_0().truncate().text_color(cx.theme().muted_foreground).child(more));

    h_flex()
        .min_w_0()
        .flex_1()
        .gap_2()
        .child(div().min_w_0().truncate().font_medium().child(words.into()))
        .children(more)
}

pub fn title_button(id: impl Into<ElementId>, icon: IconName, cx: &App) -> Button {
    let icon = Icon::new(icon).size(button_icon_side());

    Button::new(id)
        .ghost()
        .xsmall()
        .size(px(design().title.button))
        .text_color(cx.theme().muted_foreground)
        .icon(icon)
}

pub fn title_text_button(id: impl Into<ElementId>, label: &'static str) -> Button {
    Button::new(id).ghost().xsmall().px_2().font_medium().label(label)
}

/// Counts have as much room at their sides as icons have in their buttons; groups are further apart.
pub fn title_groups() -> Div {
    h_flex().flex_none().gap(px(design().title.gap))
}

pub fn title_buttons() -> Div {
    h_flex().flex_none()
}

pub fn circle_button(id: impl Into<ElementId>, circle: Div) -> Button {
    Button::new(id).ghost().xsmall().p_0().size(px(design().title.button)).child(circle)
}

/// The place of an edge or a corner a window is resized by.
pub fn grip(across: Option<Side>, down: Option<Side>) -> Div {
    let thick = if across.is_some() && down.is_some() { CORNER } else { EDGE };
    let out = px(-4.);

    div()
        .absolute()
        .map(|this| match across {
            None => this.left(EDGE).right(EDGE),
            Some(Side::Start) => this.left(out).w(thick),
            Some(Side::End) => this.right(out).w(thick),
        })
        .map(|this| match down {
            None => this.top(EDGE).bottom(EDGE),
            Some(Side::Start) => this.top(out).h(thick),
            Some(Side::End) => this.bottom(out).h(thick),
        })
        .cursor(cursor(Grip::Edge { across, down }))
}

pub fn cursor(grip: Grip) -> CursorStyle {
    match grip {
        Grip::Title => CursorStyle::ClosedHand,
        Grip::Edge { across: Some(across), down: Some(down) } if across == down => {
            CursorStyle::ResizeUpLeftDownRight
        }
        Grip::Edge { across: Some(_), down: Some(_) } => CursorStyle::ResizeUpRightDownLeft,
        Grip::Edge { across: Some(_), down: None } => CursorStyle::ResizeLeftRight,
        Grip::Edge { .. } => CursorStyle::ResizeUpDown,
    }
}
