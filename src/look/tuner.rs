//! The window where colours and sizes are tried.

use super::code;
use gpui_kit::base::slider::{SliderIndicator, SliderThumb, SliderTrack};
use gpui_kit::component::input::NumberInput;
use gpui_kit::component::{ActiveTheme as _, Sizable as _, StyledExt as _, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

pub const WINDOW: Size<Pixels> = size(px(440.), px(800.));
const TEXT: Pixels = px(12.);
const LINE: Pixels = px(16.);
pub const ROW: Pixels = px(24.);
const BAR: Pixels = px(10.);
const THUMB: Size<Pixels> = size(px(6.), px(16.));
const NAME: Pixels = px(130.);
const FIELD: Size<Pixels> = size(px(84.), px(20.));
const STEPPER: Pixels = px(14.);
const RESET: Pixels = px(20.);

pub fn tuner(cx: &App) -> Div {
    let theme = cx.theme();

    v_flex()
        .size_full()
        .p_3()
        .gap_3()
        .bg(theme.background)
        .text_color(theme.foreground)
        .text_size(TEXT)
        .line_height(LINE)
}

pub fn themes() -> Div {
    h_flex().gap_1()
}

pub fn choice(is_chosen: bool, cx: &App) -> Div {
    let theme = cx.theme();

    div()
        .px_2()
        .py_1()
        .rounded(theme.radius)
        .cursor_pointer()
        .when(is_chosen, |this| this.bg(theme.muted).font_medium())
}

pub fn group() -> Div {
    v_flex().flex_none()
}

pub fn row() -> Div {
    h_flex().h(ROW).gap_2()
}

const SWATCH: Pixels = px(16.);

/// A step of a palette, to be chosen; on what code lies on.
pub fn swatch(color: Hsla, is_chosen: bool, cx: &App) -> Div {
    let theme = cx.theme();
    let border = if is_chosen { theme.foreground } else { transparent_black() };

    div()
        .p(px(1.))
        .rounded(px(5.))
        .border_1()
        .border_color(border)
        .cursor_pointer()
        .child(div().size(SWATCH).rounded(px(3.)).bg(code::back(cx).blend(color)))
}

pub fn swatches() -> Div {
    h_flex().flex_1().justify_between()
}

/// Of a hue and an intensity, side by side.
pub fn channels() -> Div {
    h_flex().items_start().gap_2().pb_1()
}

/// The field is under its slider, as wide as it.
pub fn channel(bar: impl IntoElement, field: NumberInput) -> Div {
    v_flex().flex_1().min_w_0().child(div().flex().w_full().child(bar)).child(field.w_full())
}

/// Of a palette or of sizes that belong together.
pub fn group_name(name: impl Into<SharedString>) -> Div {
    self::name(name).font_medium()
}

pub fn name(name: impl Into<SharedString>) -> Div {
    div().w(NAME).flex_none().truncate().child(name.into())
}

pub fn field(field: NumberInput) -> NumberInput {
    field.with_size(STEPPER).flex_none().w(FIELD.width).h(FIELD.height)
}

pub fn reset_place() -> Div {
    div().w(RESET).flex_none()
}

pub fn select(select: impl IntoElement) -> Div {
    h_flex().flex_1().min_w_0().h(FIELD.height).child(select)
}

pub fn track(track: SliderTrack) -> SliderTrack {
    track.flex().items_center().h(ROW).w_full().cursor_pointer()
}

/// `colours` go along it from the least value to the most.
pub fn bar(bar: SliderIndicator, colours: &[Hsla], cx: &App) -> SliderIndicator {
    // Each goes on under those after it: side by side they leave seams.
    let parts = colours.iter().enumerate().map(|(at, color)| {
        let from = relative(at as f32 / colours.len() as f32);
        div().absolute().top_0().bottom_0().right_0().left(from).bg(*color)
    });

    bar.relative()
        .w_full()
        .h(BAR)
        .rounded(px(2.))
        .bg(cx.theme().muted)
        .child(div().absolute().inset_0().overflow_hidden().rounded(px(2.)).children(parts))
}

pub fn thumb(thumb: SliderThumb, place: f32, has_focus: bool, cx: &App) -> SliderThumb {
    let theme = cx.theme();

    thumb
        .absolute()
        .top((BAR - THUMB.height) / 2.)
        .left(relative(place))
        .ml(-THUMB.width / 2.)
        .w(THUMB.width)
        .h(THUMB.height)
        .rounded(px(2.))
        .border_1()
        .border_color(if has_focus { theme.foreground } else { theme.muted_foreground })
        .bg(theme.background)
}
