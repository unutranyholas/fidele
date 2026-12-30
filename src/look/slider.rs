//! The slider over a tree.

use super::{ui_line, ui_text};
use gpui_kit::base::slider::{SliderIndicator, SliderThumb, SliderTrack};
use gpui_kit::component::{ActiveTheme as _, h_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

const THUMB: Pixels = px(12.);
const LINE: Pixels = px(2.);

pub fn slider() -> Div {
    let text = ui_text();

    h_flex().gap_2().text_size(text).line_height(ui_line())
}

/// Around something round, or with round corners.
pub fn ring(width: Pixels, cx: &App) -> BoxShadow {
    BoxShadow {
        color: cx.theme().ring,
        offset: point(px(0.), px(0.)),
        blur_radius: px(0.),
        spread_radius: width,
        inset: false,
    }
}

pub fn slider_number(is_last: bool, cx: &App) -> Div {
    let theme = cx.theme();
    let foreground = theme.foreground;
    let ring = ring(px(1.), cx);

    div()
        .w_6()
        .flex_none()
        .cursor_pointer()
        .rounded(theme.radius)
        .text_color(theme.muted_foreground)
        .when(is_last, |this| this.text_right())
        .hover(move |style| style.text_color(foreground))
        .focus_visible(move |style| style.shadow(vec![ring]))
}

pub fn slider_track(track: SliderTrack) -> SliderTrack {
    track.flex().items_center().h_5().w_full().px(THUMB / 2.).cursor_pointer()
}

pub fn slider_bar(bar: SliderIndicator, cx: &App) -> SliderIndicator {
    bar.relative().w_full().h(LINE).rounded_full().bg(cx.theme().border)
}

/// Yellow while the slider leaves something out.
fn slider_color(is_on: bool, cx: &App) -> Hsla {
    if is_on { cx.theme().primary } else { cx.theme().muted_foreground }
}

/// Between the thumbs.
pub fn slider_line(from: usize, to: usize, is_on: bool, cx: &App) -> Div {
    let at = |percent: usize| relative(percent as f32 / 100.);
    div().absolute().h_full().left(at(from)).right(at(100 - to)).rounded_full().bg(slider_color(is_on, cx))
}

pub fn slider_thumb(
    thumb: SliderThumb,
    percent: usize,
    is_on: bool,
    has_ring: bool,
    cx: &App,
) -> SliderThumb {
    let theme = cx.theme();
    let ring = if has_ring { vec![ring(px(2.), cx)] } else { Vec::new() };

    thumb
        .absolute()
        .top((LINE - THUMB) / 2.)
        .left(relative(percent as f32 / 100.))
        .ml(-THUMB / 2.)
        .size(THUMB)
        .rounded_full()
        .border_1()
        .border_color(slider_color(is_on, cx))
        .bg(theme.background)
        .shadow(ring)
}
