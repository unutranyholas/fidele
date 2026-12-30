//! Lists to choose from: a field with a list under it, and menus.

use super::{design, icon, ui_line, ui_text};
use gpui_kit::component::{ActiveTheme as _, h_flex, v_flex};
use gpui_kit::*;

const FIELD: Pixels = px(33.);
const LIST_MOST: Pixels = px(400.);
/// Of the window's height.
const LIST_PART: f32 = 0.5;

const PICKER: Pixels = px(420.);
const QUICK_OPEN: Pixels = px(560.);
/// Of the window's width.
const WIDEST: f32 = 0.9;
/// From the top of the window, of its height.
const QUICK_OPEN_TOP: f32 = 0.12;

/// Between the picker's button and its list.
pub const PICKER_GAP: Pixels = px(4.);

fn popup(width: Pixels, window: &Window, cx: &App) -> Div {
    let theme = cx.theme();

    v_flex()
        .w(width.min(window.viewport_size().width * WIDEST))
        .overflow_hidden()
        .rounded(theme.radius_lg)
        .border_1()
        .border_color(theme.border)
        .bg(theme.background)
        .text_color(theme.foreground)
        .shadow_md()
}

pub fn picker_popup(window: &Window, cx: &App) -> Div {
    popup(PICKER, window, cx)
}

/// Over the whole window, which it keeps from the pointer.
pub fn quick_open_layer(window: &Window) -> Div {
    h_flex()
        .absolute()
        .inset_0()
        .items_start()
        .justify_center()
        .pt(window.viewport_size().height * QUICK_OPEN_TOP)
        .occlude()
}

pub fn quick_open_popup(window: &Window, cx: &App) -> Div {
    popup(QUICK_OPEN, window, cx)
}

pub fn choices_field(cx: &App) -> Div {
    h_flex().h(FIELD).flex_none().px_3().border_b_1().border_color(cx.theme().border).text_size(ui_text())
}

pub fn choices_list(window: &Window) -> Div {
    div().max_h((window.viewport_size().height * LIST_PART).min(LIST_MOST)).p_1()
}

pub fn choices_empty(cx: &App) -> Div {
    let text = ui_text();
    div().px_3().py_2().text_size(text).line_height(ui_line()).text_color(cx.theme().muted_foreground)
}

/// A row of a list or a menu.
pub fn choice() -> Div {
    let text = ui_text();
    h_flex().text_size(text).line_height(ui_line())
}

pub fn choice_box(is_highlighted: bool, cx: &App) -> Div {
    let background = if is_highlighted { cx.theme().accent } else { transparent_black() };
    div().px_2().py_1().rounded(cx.theme().radius).cursor_pointer().bg(background)
}

pub fn named_choice(name: &str, about: &str, is_chosen: bool, cx: &App) -> Div {
    let weight = if is_chosen { FontWeight::BOLD } else { FontWeight::NORMAL };

    choice()
        .justify_between()
        .gap_6()
        .child(div().flex_none().max_w_full().truncate().font_weight(weight).child(name.to_owned()))
        .child(div().min_w_0().truncate().text_color(cx.theme().muted_foreground).child(about.to_owned()))
}

/// A file's name and folder, each in parts that match what was typed or not.
pub fn file_choice(
    name: impl IntoIterator<Item = (String, bool)>,
    folder: impl IntoIterator<Item = (String, bool)>,
    cx: &App,
) -> Div {
    choice()
        .gap_2()
        .child(div().flex_none().child(marked(name, cx)))
        .child(div().min_w_0().truncate().text_color(cx.theme().muted_foreground).child(marked(folder, cx)))
}

fn marked(parts: impl IntoIterator<Item = (String, bool)>, cx: &App) -> StyledText {
    let mut text = String::new();
    let mut matches = Vec::new();

    for (part, is_match) in parts {
        let from = text.len();
        text.push_str(&part);

        if is_match {
            matches.push(from..text.len());
        }
    }

    let bold = HighlightStyle {
        color: Some(cx.theme().foreground),
        font_weight: Some(FontWeight::BOLD),
        ..HighlightStyle::default()
    };

    StyledText::new(text).with_highlights(matches.into_iter().map(|range| (range, bold)))
}

fn menu_icon(data: &'static [u8], cx: &App) -> Svg {
    icon(data, px(design().icons.menu), cx.theme().muted_foreground)
}

/// A ring for what is read, a full circle for what isn't.
pub fn read_icon(is_read: bool, cx: &App) -> Svg {
    menu_icon(if is_read { include_bytes!("icons/read.svg") } else { include_bytes!("icons/unread.svg") }, cx)
}

pub fn focus_icon(cx: &App) -> Svg {
    menu_icon(include_bytes!("icons/scan.svg"), cx)
}

pub fn menu_item(sign: Svg, is_disabled: bool, cx: &App) -> Div {
    let design = design();
    let place = h_flex().flex_none().justify_center().size(px(design.icons.menu)).child(sign);

    choice()
        .gap(px(design.title.gap))
        .child(place)
        .text_color(cx.theme().foreground)
        .opacity(if is_disabled { 0.4 } else { 1. })
}
