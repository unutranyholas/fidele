//! The insides of comments.

use super::{ui_line, ui_text};
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::{ActiveTheme as _, Sizable as _, StyledExt as _, h_flex, v_flex};
use gpui_kit::*;

const BUTTON: Pixels = px(24.);

pub fn line() -> Pixels {
    ui_line()
}

/// Two lines, the padding and the border.
pub fn field_height() -> Pixels {
    line() * 2. + px(14.)
}

pub fn note() -> Div {
    v_flex().size_full().text_size(ui_text()).line_height(line())
}

/// A message, or what is told under them; a line parts it from the one before.
pub fn message(is_first: bool, cx: &App) -> Div {
    let item = v_flex().px_4().py_2();

    if is_first { item } else { item.border_t_1().border_color(cx.theme().border) }
}

pub fn message_head(author: &str, at: &str, cx: &App) -> Div {
    let theme = cx.theme();

    h_flex()
        .mb_0p5()
        .text_color(theme.muted_foreground)
        .child(div().font_semibold().text_color(theme.foreground).child(author.to_owned()))
        .child(format!(" · {at}"))
}

/// What the commented lines were, when they are gone.
pub fn gone_lines(snippet: String, cx: &App) -> Div {
    let theme = cx.theme();

    div()
        .px_4()
        .py_2()
        .border_b_1()
        .border_color(theme.border)
        .text_color(theme.muted_foreground)
        .child("The lines this was about are gone. It was on:")
        .child(div().mt_1().font_family(theme.mono_font_family.clone()).child(snippet))
}

pub fn composer(cx: &App) -> Div {
    v_flex().flex_none().gap_1p5().border_t_1().border_color(cx.theme().border).p_2()
}

pub fn send_button(id: impl Into<ElementId>) -> Button {
    Button::new(id).primary().xsmall().h(BUTTON).px_2().font_medium()
}
