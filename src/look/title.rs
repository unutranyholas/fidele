//! The title bar: the project, its worktree and the branch, each a button with a list.

use super::{BRANCH, button_icon_side, design, icon, ui_line, ui_text};
use gpui_kit::component::{ActiveTheme as _, TitleBar, h_flex};
use gpui_kit::*;

/// Of the red one, and of those beside it.
const LIGHT: f32 = 14.;

pub fn title_bar(cx: &App) -> TitleBar {
    let theme = cx.theme();

    // As much over it as the line under it, for the middle to be that of the whole height.
    TitleBar::new()
        .h(px(design().title.height))
        .pt(px(1.))
        .bg(theme.title_bar)
        .border_color(theme.title_bar_border)
}

pub fn title_bar_options(title: SharedString) -> TitlebarOptions {
    let light = (design().title.height - LIGHT) / 2.;

    TitlebarOptions {
        title: Some(title),
        // The first light is as far from the top as from the side.
        traffic_light_position: Some(point(px(light), px(light))),
        ..TitleBar::title_bar_options()
    }
}

pub fn crumbs() -> Div {
    let text = ui_text();
    h_flex().min_w_0().text_size(text).line_height(ui_line())
}

/// From a crumb to what is in it.
pub fn crumb_step(cx: &App) -> Div {
    let color = cx.theme().muted_foreground.opacity(0.5);
    let next = icon(include_bytes!("icons/next.svg"), button_icon_side(), color);
    h_flex().flex_none().w_4().justify_center().child(next)
}

/// `is_main` is the one the others lead to.
pub fn crumb(is_main: bool, is_focused: bool, cx: &App) -> Div {
    let theme = cx.theme();
    let hovered = theme.accent;

    h_flex()
        .h(px(design().title.button))
        .max_w(px(design().title.widest_name))
        // With the border.
        .px(px(design().title.gap - 1.))
        .gap_1p5()
        // The kit's button has lines as high as its font, and a cut name loses the tails of its letters there.
        .line_height(ui_line())
        .rounded(theme.radius)
        .border_1()
        .border_color(if is_focused { theme.ring } else { transparent_black() })
        .text_color(if is_main { theme.foreground } else { theme.muted_foreground })
        .cursor_pointer()
        .hover(move |this| this.bg(hovered))
}

pub fn folder_icon(cx: &App) -> Svg {
    icon(include_bytes!("icons/folder.svg"), button_icon_side(), cx.theme().muted_foreground)
}

/// Lucide's `split`, turned to lead to the right.
pub fn worktree_icon(cx: &App) -> Svg {
    icon(include_bytes!("icons/worktree.svg"), button_icon_side(), cx.theme().muted_foreground)
}

/// Tells a branch from a commit and from a folder.
pub fn branch_icon(cx: &App) -> Svg {
    icon(BRANCH, button_icon_side(), cx.theme().muted_foreground)
}
