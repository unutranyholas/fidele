//! How docs and diagrams look.

use super::{button_icon_side, design, ui_line, ui_text};
use crate::api::Progress;
use crate::docs::{Label, Letters, Look};
use gpui_kit::base::text::TextViewStyle;
use gpui_kit::component::{ActiveTheme as _, StyledExt as _, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

/// Of diagrams, which keep their size.
pub const DIAGRAM_TEXT: Pixels = px(12.);
/// Of the size of the letters.
const LINE: f32 = 1.625;

const WIDTH: Pixels = px(880.);
/// Of the text, without what `article` leaves at its sides.
pub const DIAGRAM_ROOM: f32 = 880. - 2. * 32.;
/// The bars in the left margin, by how far they are from the block's edge.
const COMMENT_AREA: (Pixels, Pixels) = (px(-18.), px(12.));
const COMMENT_BAR: Pixels = px(-14.);
const STALE_BAR: Pixels = px(-24.);
const BAR: Pixels = px(3.);

const LIST_INDENT: Pixels = px(20.);
const BULLET: Pixels = px(4.5);

pub fn text_size() -> Pixels {
    px(design().text.docs)
}

pub fn code_size() -> Pixels {
    text_size() * 11. / 12.
}

/// Of a click left of a block, from its edge; closer to the block there is nothing to click.
pub fn is_in_comment_area(from_edge: Pixels) -> bool {
    (COMMENT_AREA.0..COMMENT_AREA.0 + COMMENT_AREA.1).contains(&from_edge)
}

/// What a window was opened from, or names that hold the same value.
pub fn marked(cx: &App) -> Hsla {
    cx.theme().primary.opacity(0.35)
}

pub fn nothing(cx: &App) -> Div {
    let text = ui_text();
    div().px_8().py_6().text_size(text).line_height(ui_line()).text_color(cx.theme().muted_foreground)
}

/// Over a block that a doc is scrolled to.
pub const TARGET_TOP: Pixels = px(24.);

pub fn article() -> Div {
    v_flex().w_full().max_w(WIDTH).px_8().py_6().text_size(text_size()).line_height(relative(LINE))
}

pub fn stale_bar(cx: &App) -> Div {
    bar(STALE_BAR).rounded(px(2.)).bg(cx.theme().warning)
}

pub fn comment_bar(color: Hsla) -> Div {
    bar(COMMENT_BAR).bg(color)
}

pub fn comment_area() -> Div {
    bar(COMMENT_AREA.0).w(COMMENT_AREA.1).cursor_pointer()
}

fn bar(left: Pixels) -> Div {
    div().absolute().top_0().bottom_0().left(left).w(BAR)
}

pub fn text(look: Look) -> Div {
    match look {
        Look::Heading(1) => div().text_size(text_size() * 1.25).font_semibold(),
        Look::Heading(2) => div().text_size(text_size() * 7. / 6.).font_semibold(),
        Look::Heading(_) => div().font_semibold(),
        Look::Paragraph | Look::InItem => div(),
    }
}

/// Text and links in it are of one colour, that of the place they are in.
pub fn text_view(color: Hsla) -> TextViewStyle {
    TextViewStyle::default()
        .with_foreground(color)
        .with_link(color)
        .with_link_hover(color)
        .with_strong(HighlightStyle { font_weight: Some(FontWeight::MEDIUM), ..Default::default() })
}

pub fn code_in_text(cx: &App) -> StyleRefinement {
    let theme = cx.theme();

    StyleRefinement::default()
        .font_family(theme.mono_font_family.clone())
        .text_size(code_size())
        .bg(theme.secondary)
        .px_1()
        .rounded(CODE_ROUND)
}

const CODE_ROUND: Pixels = px(6.);

pub fn mono(cx: &App) -> Div {
    div().font_family(cx.theme().mono_font_family.clone()).text_size(code_size())
}

pub fn code_block(cx: &App) -> Div {
    mono(cx).w_full().p_3().rounded(px(8.)).bg(cx.theme().secondary)
}

pub fn links() -> Div {
    h_flex().items_start().flex_wrap().gap_x_3().gap_y_1()
}

pub fn list() -> Div {
    v_flex().pl(LIST_INDENT)
}

/// Before the first line of an item: its number, or a dot without one.
pub fn list_mark(number: Option<usize>, cx: &App) -> Div {
    let mark = div().absolute().top_0().right(relative(1.));

    match number {
        Some(number) => mark.pr(px(3.4)).whitespace_nowrap().child(format!("{number}.")),
        None => mark
            .h(text_size() * LINE)
            .pr(px(10.5))
            .flex()
            .items_center()
            .child(div().size(BULLET).rounded_full().bg(cx.theme().foreground)),
    }
}

pub fn quote(cx: &App) -> Div {
    let theme = cx.theme();
    v_flex().pl_3().border_l_2().border_color(theme.border).text_color(theme.muted_foreground)
}

pub fn rule(cx: &App) -> Div {
    div().h_px().bg(cx.theme().border)
}

/// The line around a table is outside of it.
pub fn table_outline(cx: &App) -> Div {
    div().absolute().inset(px(-1.)).border_1().border_color(cx.theme().border).rounded(px(9.))
}

pub fn table_row(is_first: bool, cx: &App) -> Div {
    div().flex().w_full().when(!is_first, |this| this.border_t_1().border_color(cx.theme().border))
}

const CELL_SIDE: Pixels = px(12.);

/// A cell that is `least` to `most` wide with its text. All rows have the same, so that columns stand under each other:
/// what a row has to spare goes to them by `most`, and what it lacks is taken by how much each can give.
pub fn table_cell(is_head: bool, least: Pixels, most: Pixels) -> Div {
    let (least, most) = (least + CELL_SIDE * 2., most + CELL_SIDE * 2.);
    let mut cell = div().px(CELL_SIDE).py_2().min_w(least).when(is_head, |this| this.font_medium());
    let style = cell.style();
    style.flex_basis = Some(most.into());
    style.flex_grow = Some(most.into());
    // Shares that sum up to less than one would leave a part of the lack untaken.
    style.flex_shrink = Some((most - least) / most * 1000.);
    cell
}

pub fn columns() -> Div {
    div().grid().grid_cols(2).gap_6()
}

pub fn column() -> Div {
    v_flex().min_w_0().gap(px(6.))
}

pub fn column_title(title: &str, cx: &App) -> Div {
    div()
        .text_size(code_size())
        .font_medium()
        .text_color(cx.theme().muted_foreground)
        .child(title.to_uppercase())
}

/// A name that opens code.
pub fn link(label: impl IntoElement) -> Div {
    h_flex()
        .items_baseline()
        .gap_2()
        .min_w_0()
        .cursor_pointer()
        .child(div().min_w_0().truncate().child(label))
}

pub fn link_hover(style: StyleRefinement, cx: &App) -> StyleRefinement {
    style.text_color(cx.theme().primary_foreground).underline()
}

/// What a link to a whole file has around its name and its circle: `px_1` and `gap_2`.
pub const READ_SIDES: Pixels = px(16.);

/// Beside words it stands at the middle of the line.
pub fn read_circle(lines: Progress, cx: &App) -> Option<Div> {
    super::read_circle(lines, cx).map(Styled::self_center)
}

pub fn stale_dot(cx: &App) -> Div {
    div().size(px(6.)).flex_none().rounded_full().bg(cx.theme().warning)
}

pub fn label(label: &Label, cx: &App) -> AnyElement {
    let strong = HighlightStyle { font_weight: Some(FontWeight::MEDIUM), ..Default::default() };

    let written = |text: &str, letters: Letters| match letters {
        Letters::Plain | Letters::Link => div().child(text.to_owned()),
        Letters::Strong => div().font_medium().child(text.to_owned()),
        Letters::Code => mono(cx)
            .line_height(relative(1.3))
            .px_1()
            .rounded(CODE_ROUND)
            .bg(cx.theme().secondary)
            .child(text.to_owned()),
    };

    if label.runs.iter().any(|(_, letters)| *letters == Letters::Code) {
        let pieces = label.pieces().map(|(text, letters)| written(text, letters));
        return h_flex().items_baseline().children(pieces).into_any_element();
    }

    let highlights = label.runs.iter().filter(|(_, letters)| *letters == Letters::Strong);
    let highlights: Vec<_> = highlights.map(|(range, _)| (range.clone(), strong)).collect();

    StyledText::new(label.text.clone()).with_highlights(highlights).into_any_element()
}

/// The buttons over a diagram, in its corner.
pub fn zoom_buttons(cx: &App) -> Div {
    v_flex()
        .absolute()
        .top(ZOOM_GAP)
        .right(ZOOM_GAP)
        .gap(px(2.))
        .p(px(2.))
        .border_1()
        .border_color(cx.theme().border)
        .rounded(px(6.))
}

const ZOOM_GAP: Pixels = px(8.);
/// What a diagram leaves of its place to the buttons, so that they don't cover its text.
pub const ZOOM_ROOM: f32 = 42.;

pub fn zoom_button(is_off: bool) -> Div {
    let button = div().flex().items_center().justify_center().size_6().rounded(px(5.));
    if is_off { button.opacity(0.35) } else { button.cursor_pointer() }
}

pub fn zoom_icon(path: &'static str, cx: &App) -> Svg {
    svg().path(path).size(button_icon_side()).text_color(cx.theme().foreground)
}
