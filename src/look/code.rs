//! How code looks, in windows of a file and of a diff.

use super::{
    Part, button_icon_side, code_row, code_text, color, design, even_digits, path_title, row_icon, ui_line,
    ui_text,
};
use crate::api::Edits;
use crate::code::lines::{Line, Lines};
use crate::diffs::patch::FileDiff;
use gpui_kit::base::{ScrollbarStyles, ScrollbarThumbStyle, ScrollbarTrackStyle};
use gpui_kit::component::{ActiveTheme as _, h_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use std::f32::consts::TAU;
use std::ops::Range;

/// Where the other side of a diff has lines, and this one has none.
const SEAM: Pixels = px(2.);
/// A band keeps this part of its way level at each end.
const LEVEL: f32 = 0.3;
/// Whether changes are joined in one neutral colour, and not from the colour of the left side to that of the right.
const IS_QUIET: bool = false;

pub fn row_height() -> Pixels {
    px(code_row())
}

/// The place of numbers of this many digits, in whole cells of the grid.
pub fn gutter(digits: usize, letter: Pixels) -> Pixels {
    numbers_width(digits, letter) + px(design().code.edge) + px(design().code.number_gap)
}

pub fn numbers_width(digits: usize, letter: Pixels) -> Pixels {
    let cell = design().grid.cell;
    // A letter as wide as a cell may be measured a hair wider.
    let cells = (letter * digits as f32 / px(cell) - 0.01).ceil();
    px(cells * cell)
}

/// Before a line's first letter, from the edge of the column or from the numbers.
pub fn indent(is_number_last: bool) -> Pixels {
    if is_number_last { px(design().code.edge) } else { px(design().code.number_gap) }
}

/// A side of a diff that has two, or the whole width of any other file.
pub fn column(index: usize, count: usize, width: Pixels) -> (Pixels, Pixels) {
    match (index, count) {
        (0, 2) => (px(0.), (width - px(design().code.divider)) / 2.),
        (_, 2) => ((width + px(design().code.divider)) / 2., (width - px(design().code.divider)) / 2.),
        _ => (px(0.), width),
    }
}

/// Both columns of a diff have their numbers at the divider, so the left one has them after its code.
pub fn has_numbers_last(index: usize, count: usize) -> bool {
    (index, count) == (0, 2)
}

/// Where a column has its code.
pub fn text_left(index: usize, count: usize, width: Pixels, gutter: Pixels) -> Pixels {
    let (left, _) = column(index, count, width);
    if has_numbers_last(index, count) { left } else { left + gutter }
}

/// The number of a row and its code.
pub fn parts(row: Bounds<Pixels>, gutter: Pixels, is_number_last: bool) -> (Bounds<Pixels>, Bounds<Pixels>) {
    let text = size(row.size.width - gutter, row.size.height);
    let (number_left, text_left) = if is_number_last { (text.width, px(0.)) } else { (px(0.), gutter) };

    (
        Bounds::new(row.origin + point(number_left, px(0.)), size(gutter, row.size.height)),
        Bounds::new(row.origin + point(text_left, px(0.)), text),
    )
}

/// Lays an element over a column, as wide as that is.
pub fn in_column(element: Div, index: usize, count: usize) -> Div {
    match (index, count) {
        (0, 2) => element.left_0().right(relative(0.5)).mr(px(design().code.divider / 2.)),
        (_, 2) => element.left(relative(0.5)).ml(px(design().code.divider / 2.)).right_0(),
        _ => element.left_0().right_0(),
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Tone {
    Same,
    Deleted,
    Added,
}

struct Colours {
    back: u32,
    text: u32,
    number: u32,
    selected_number: u32,
    /// Over a selected line, and stronger over its number.
    selection: u32,
    selection_opacity: [f32; 2],
    quiet: u32,
}

/// As the theme of `@pierre/diffs` mixes them.
const LIGHT: Colours = Colours {
    back: 0xffffff,
    text: 0x24292e,
    number: 0x696c70,
    selected_number: 0x1a3c7b,
    selection: 0x3d4fc8,
    selection_opacity: [0.18, 0.25],
    quiet: 0xe8e8e8,
};

const DARK: Colours = Colours {
    back: 0x24292e,
    text: 0xe1e4e8,
    number: 0x999da1,
    selected_number: 0x9fc9ff,
    selection: 0x83baff,
    selection_opacity: [0.22, 0.36],
    quiet: 0x32373c,
};

fn colours(cx: &App) -> &'static Colours {
    if cx.theme().mode.is_dark() { &DARK } else { &LIGHT }
}

/// What a line has under its text.
fn line_back(tone: Tone, is_selected: bool, cx: &App) -> Hsla {
    selected(lines_back(tone, 1., cx), is_selected, 0, cx)
}

/// What a line has under its number: paler than under the text.
fn number_back(tone: Tone, is_selected: bool, cx: &App) -> Hsla {
    selected(lines_back(tone, 0.76, cx), is_selected, 1, cx)
}

fn lines_back(tone: Tone, opacity: f32, cx: &App) -> Hsla {
    match tone {
        Tone::Same => back(cx),
        Tone::Deleted => back(cx).blend(color(Part::DeletedLines, cx).opacity(opacity)),
        Tone::Added => back(cx).blend(color(Part::AddedLines, cx).opacity(opacity)),
    }
}

fn selected(back: Hsla, is_selected: bool, place: usize, cx: &App) -> Hsla {
    if !is_selected {
        return back;
    }

    let colours = colours(cx);
    back.blend(Hsla::from(rgb(colours.selection)).opacity(colours.selection_opacity[place]))
}

/// Of numbers and signs.
fn sign(tone: Tone, cx: &App) -> Hsla {
    match tone {
        Tone::Same => rgb(colours(cx).number).into(),
        Tone::Deleted => color(Part::Deletions, cx),
        Tone::Added => color(Part::Additions, cx),
    }
}

fn changed_words(tone: Tone, cx: &App) -> Hsla {
    match tone {
        Tone::Same => transparent_black(),
        Tone::Deleted => color(Part::DeletedWords, cx),
        Tone::Added => color(Part::AddedWords, cx),
    }
}

/// What code lies on.
pub fn back(cx: &App) -> Hsla {
    back_of(cx.theme().is_dark())
}

pub fn back_of(is_dark: bool) -> Hsla {
    rgb(if is_dark { DARK.back } else { LIGHT.back }).into()
}

/// A line's state, as its number and its text show it.
#[derive(Clone, Copy)]
pub struct LineState {
    pub tone: Tone,
    /// None until the server says.
    pub is_read: Option<bool>,
    pub is_selected: bool,
    pub is_commented: bool,
}

/// Paints on the inside of a window.
#[derive(Clone, Copy)]
pub struct Pen {
    pub inside: Bounds<Pixels>,
}

impl Pen {
    /// Cut by the window's lower corners, for masks have only square ones: there it is a part of the whole inside.
    pub fn fill(self, place: Bounds<Pixels>, color: impl Into<Hsla>, window: &mut Window, cx: &App) {
        let (color, radius) = (color.into(), cx.theme().radius_lg);

        if place.bottom() <= self.inside.bottom() - radius {
            window.paint_quad(fill(place, color));
            return;
        }

        let corners = Corners { bottom_left: radius, bottom_right: radius, ..Corners::default() };

        window.with_content_mask(Some(ContentMask { bounds: place }), |window| {
            window.paint_quad(fill(self.inside, color).corner_radii(corners));
        });
    }
}

/// What is behind a file's rows.
pub fn paint_sheet(pen: Pen, place: Bounds<Pixels>, window: &mut Window, cx: &App) {
    pen.fill(place, back(cx), window, cx);
}

pub fn paint_number(
    number: usize,
    state: LineState,
    place: Bounds<Pixels>,
    is_last: bool,
    pen: Pen,
    window: &mut Window,
    cx: &mut App,
) {
    let (colours, theme) = (colours(cx), cx.theme());

    let back = if state.is_commented {
        back(cx).blend(theme.primary.opacity(0.25))
    } else {
        number_back(state.tone, state.is_selected, cx)
    };

    let text = if state.is_selected && state.tone == Tone::Same {
        rgb(colours.selected_number).into()
    } else {
        sign(state.tone, cx)
    };

    let run = code_run(number.to_string().len(), text, cx);

    let mark = theme.primary;

    pen.fill(place, back, window, cx);

    if state.is_commented {
        let place = Bounds::new(point(place.right() - px(2.), place.top()), size(px(2.), row_height()));
        pen.fill(place, mark, window, cx);
    }

    let number = window.text_system().shape_line(number.to_string().into(), code_text(), &[run], None);

    // Beside its code on both sides, so that what a short number leaves empty is at the divider on both, too.
    let left = if is_last {
        place.left() + px(design().code.number_gap)
    } else {
        place.right() - px(design().code.number_gap) - number.width()
    };

    let start = point(left, place.top());

    if let Err(error) = number.paint(start, row_height(), TextAlign::Left, None, window, cx) {
        eprintln!("{error:#}");
    }
}

/// Beside the number of an unread line; bands go under it.
pub fn paint_unread_strip(place: Bounds<Pixels>, is_last: bool, pen: Pen, window: &mut Window, cx: &App) {
    let strip = px(design().reading.strip);
    let left = if is_last { place.right() - strip } else { place.left() };
    let strip = Bounds::new(point(left, place.top()), size(strip, place.size.height));
    pen.fill(strip, color(Part::Unread, cx), window, cx);
}

fn code_run(len: usize, color: Hsla, cx: &App) -> TextRun {
    TextRun {
        len,
        font: font(cx.theme().mono_font_family.clone()),
        color,
        background_color: None,
        underline: None,
        strikethrough: None,
    }
}

/// What is behind letters of a line, in bytes of its painted text.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Mark {
    ChangedWord,
    Selection,
    Found,
    /// The match that Enter goes on from.
    FoundNow,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum LinkState {
    Still,
    Hovered,
}

pub struct LineText {
    pub lines: Lines,
    /// Which of the lines.
    pub at: usize,
    pub marks: Vec<(Range<usize>, Mark)>,
    pub links: Vec<(Range<usize>, LinkState)>,
}

impl LineText {
    fn runs(&self, cx: &App) -> Vec<TextRun> {
        let Line { painted, styles, .. } = &self.lines[self.at];

        let base = code_run(0, rgb(colours(cx).text).into(), cx);

        let mut runs = Vec::with_capacity(styles.len() * 2 + 1);
        let mut at = 0;

        for (range, style) in styles {
            if range.start > at {
                runs.push(TextRun { len: range.start - at, ..base.clone() });
            }

            runs.push(TextRun {
                len: range.len(),
                font: Font {
                    weight: style.font_weight.unwrap_or_default(),
                    style: style.font_style.unwrap_or_default(),
                    ..base.font.clone()
                },
                color: style.color.unwrap_or(base.color),
                ..base.clone()
            });

            at = range.end;
        }

        if painted.len() > at {
            runs.push(TextRun { len: painted.len() - at, ..base });
        }

        runs
    }
}

/// The text of a line, shaped to find where its letters are.
pub fn shape(text: SharedString, window: &Window, cx: &App) -> ShapedLine {
    let run = code_run(text.len(), Hsla::default(), cx);

    window.text_system().shape_line(text, code_text(), &[run], None)
}

/// `start` is where the text begins, less than nothing when it is scrolled to the left.
pub fn paint_line(
    line: &LineText,
    state: LineState,
    bounds: Bounds<Pixels>,
    start: Pixels,
    pen: Pen,
    window: &mut Window,
    cx: &mut App,
) {
    let start = bounds.origin + point(start, px(0.));

    pen.fill(bounds, line_back(state.tone, state.is_selected, cx), window, cx);

    let runs = line.runs(cx);

    let shaped =
        window.text_system().shape_line(line.lines[line.at].painted.clone(), code_text(), &runs, None);

    let height = row_height();

    let place = |range: &Range<usize>| {
        let (from, to) = (shaped.x_for_index(range.start), shaped.x_for_index(range.end));
        Bounds::new(start + point(from, px(0.)), size(to - from, height))
    };

    window.with_content_mask(Some(ContentMask { bounds }), |window| {
        for (range, mark) in &line.marks {
            let primary = cx.theme().primary;

            let (color, radius) = match mark {
                Mark::ChangedWord => (changed_words(state.tone, cx), px(3.)),
                Mark::Selection => (cx.theme().selection, px(0.)),
                Mark::Found => (primary.opacity(0.35), px(0.)),
                Mark::FoundNow => (primary, px(0.)),
            };

            window.paint_quad(fill(place(range), color).corner_radii(radius));
        }

        if let Err(error) = shaped.paint(start, row_height(), TextAlign::Left, None, window, cx) {
            eprintln!("{error:#}");
        }

        let below = (row_height() - shaped.ascent - shaped.descent) / 2. + shaped.ascent + px(3.);

        let color_at = |byte: usize| {
            let mut end = 0;

            let run = runs.iter().find(|run| {
                end += run.len;
                byte < end
            });

            run.map_or(Hsla::default(), |run| run.color)
        };

        for (link, link_state) in &line.links {
            let name = place(link);
            let underline = Bounds::new(name.origin + point(px(0.), below), size(name.size.width, px(1.)));
            let color = color_at(link.start);

            // Text has no dotted underline here: every other pixel of a thin box makes one.
            window.paint_quad(match link_state {
                LinkState::Hovered => fill(underline, color),
                LinkState::Still => fill(underline, checkerboard(color.opacity(0.45), window.scale_factor())),
            });
        }
    });
}

/// Joins a change on one side of a diff to the other: deleted lines, added ones, or only one of them.
pub struct Band {
    /// From where to where it is high on each side, from the top of the window.
    pub ends: [Range<f32>; 2],
}

impl Band {
    fn colours(&self, cx: &App) -> [Hsla; 2] {
        if IS_QUIET {
            return [rgb(colours(cx).quiet).into(); 2];
        }

        let deleted = line_back(Tone::Deleted, false, cx);
        let added = line_back(Tone::Added, false, cx);

        match &self.ends {
            [left, _] if left.is_empty() => [added; 2],
            [_, right] if right.is_empty() => [deleted; 2],
            _ => [deleted, added],
        }
    }
}

/// `all` is the place of both columns.
pub fn paint_band(band: &Band, all: Bounds<Pixels>, pen: Pen, window: &mut Window, cx: &App) {
    let colours = band.colours(cx);
    let (left, width) = column(0, 2, all.size.width);

    let divider = Bounds::new(
        all.origin + point(left + width, px(0.)),
        size(px(design().code.divider), all.size.height),
    );

    let ends = [0, 1].map(|index| {
        let Range { start, end } = &band.ends[index];
        let (top, bottom) = (all.top() + px(*start), all.top() + px(*end));

        if top < bottom {
            return top..bottom;
        }

        let (left, width) = column(index, 2, all.size.width);
        let seam = Bounds::new(point(all.left() + left, top - SEAM / 2.), size(width, SEAM));
        pen.fill(seam, colours[index], window, cx);
        seam.top()..seam.bottom()
    });

    let [from, to] = ends;
    let bend = divider.size.width * LEVEL;

    let across = |path: &mut PathBuilder, from: Point<Pixels>, to: Point<Pixels>| {
        let bend = if from.x < to.x { bend } else { -bend };
        path.cubic_bezier_to(to, point(from.x + bend, from.y), point(to.x - bend, to.y));
    };

    let (at_left, at_right) = (|y| point(divider.left(), y), |y| point(divider.right(), y));
    let mut area = PathBuilder::fill();
    area.move_to(at_left(from.start));
    across(&mut area, at_left(from.start), at_right(to.start));
    area.line_to(at_right(to.end));
    across(&mut area, at_right(to.end), at_left(from.end));
    area.close();

    // A steep band would get thinner than its ends.
    let mut middle = PathBuilder::stroke(SEAM);
    let (start, end) = (at_left((from.start + from.end) / 2.), at_right((to.start + to.end) / 2.));
    middle.move_to(start);
    across(&mut middle, start, end);

    let color = linear_gradient(90., linear_color_stop(colours[0], 0.), linear_color_stop(colours[1], 1.));

    window.with_content_mask(Some(ContentMask { bounds: divider }), |window| {
        for path in [area, middle] {
            match path.build() {
                Ok(path) => window.paint_path(path, color),
                Err(error) => eprintln!("{error:#}"),
            }
        }
    });
}

/// What is beside the scrollbar. Places are parts of the whole height.
pub struct Along {
    pub changes: Vec<(Tone, Range<f32>)>,
    pub unread: Vec<Range<f32>>,
}

impl Along {
    /// From the left: what is unread, deleted lines, added ones. All of it is as wide as the scrollbar's thumb.
    pub fn paint(&self, pen: Pen, window: &mut Window, cx: &App) {
        const LEAST: Pixels = px(2.);
        let all = pen.inside;
        let width = px(design().scrollbar.mark);
        let step = px(design().scrollbar.mark_step);

        let mut paint = |place: &Range<f32>, lane: f32, color: Hsla| {
            let (top, bottom) = (all.size.height * place.start, all.size.height * place.end);

            let origin = point(
                all.right() - px(design().scrollbar.width) / 2. - px(design().scrollbar.inset) + step * lane
                    - width / 2.,
                all.top() + top,
            );

            let place = Bounds::new(origin, size(width, (bottom - top).max(LEAST)));
            pen.fill(place, color, window, cx);
        };

        for place in &self.unread {
            paint(place, if self.changes.is_empty() { 0. } else { -1. }, color(Part::Unread, cx));
        }

        for (tone, place) in &self.changes {
            paint(place, if *tone == Tone::Deleted { 0. } else { 1. }, sign(*tone, cx));
        }
    }
}

/// Goes through a row of left-out lines, from one side of a diff to the other.
pub struct Wave {
    /// Of its middle on each side, from the top of the window.
    pub heights: [f32; 2],
    pub is_hovered: bool,
}

impl Wave {
    pub fn paint(&self, all: Bounds<Pixels>, window: &mut Window, cx: &App) {
        let (length, high) = (design().wave.length, design().wave.height);
        // Between the points it is drawn through.
        let apart = length / 8.;
        let line = if self.is_hovered { design().wave.hovered_line } else { design().wave.line };

        let (left, width) = column(0, 2, all.size.width);
        let [from, to] = self.heights;

        let at = |step: usize| {
            let x = step as f32 * apart;
            let across = ((x - f32::from(left + width)) / design().code.divider).clamp(0., 1.);
            let level = from + (to - from) * across * across * (3. - 2. * across);
            let up = high * (x / length * TAU).cos();
            all.origin + point(px(x), px(level - up))
        };

        let middle = |step: usize| {
            let (here, next) = (at(step), at(step + 1));
            point((here.x + next.x) / 2., (here.y + next.y) / 2.)
        };

        let mut wave = PathBuilder::stroke(px(line));
        wave.move_to(middle(0));

        for step in 1..=(f32::from(all.size.width) / apart).ceil() as usize {
            wave.curve_to(middle(step), at(step));
        }

        match wave.build() {
            Ok(wave) => window.with_content_mask(Some(ContentMask { bounds: all }), |window| {
                window.paint_path(wave, color(Part::Waves, cx));
            }),
            Err(error) => eprintln!("{error:#}"),
        }
    }
}

/// Under a last line that has no line break.
pub fn paint_cut(
    tone: Tone,
    (number, rest): (Bounds<Pixels>, Bounds<Pixels>),
    is_last: bool,
    pen: Pen,
    window: &mut Window,
    cx: &mut App,
) {
    const WORDS: &str = "No newline at end of file";

    let colours = colours(cx);

    let run = code_run(WORDS.len(), Hsla::from(rgb(colours.text)).opacity(0.6), cx);

    pen.fill(number, number_back(tone, false, cx), window, cx);
    pen.fill(rest, line_back(tone, false, cx), window, cx);
    let words = window.text_system().shape_line(WORDS.into(), code_text(), &[run], None);

    window.with_content_mask(Some(ContentMask { bounds: rest }), |window| {
        let start = rest.origin + point(indent(is_last), px(0.));

        if let Err(error) = words.paint(start, row_height(), TextAlign::Left, None, window, cx) {
            eprintln!("{error:#}");
        }
    });
}

/// Over a file of a diff, laid out as the window's title: `counts` and buttons stand under those there.
/// `is_over_code` when it waits at the top.
pub fn heading(file: &FileDiff, is_open: bool, counts: Option<Div>, is_over_code: bool, cx: &App) -> Div {
    let design = design();
    let title = &design.title;
    let edge = (title.height - title.button) / 2.;
    let muted = cx.theme().muted_foreground;

    h_flex()
        .absolute()
        .left_0()
        .w_full()
        .when(is_over_code, |this| this.bg(back(cx)))
        .h(px(design.code.file_heading))
        .pl(px(edge))
        // The title has the button that closes the window there.
        .pr(px(edge + title.button + title.gap))
        .gap(px(title.gap))
        .cursor_pointer()
        .text_size(ui_text())
        .child(h_flex().flex_none().justify_center().size(px(title.button)).child(row_icon(
            "",
            Some(is_open),
            cx,
        )))
        .child(
            h_flex()
                .min_w_0()
                .flex_1()
                .gap(px(title.gap))
                .when(file.old_path != file.path, |this| {
                    this.child(path_title(&file.old_path, None, cx).opacity(0.7))
                        .child(div().flex_none().text_color(muted).child("→"))
                })
                .child(path_title(&file.path, None, cx)),
        )
        .children(counts)
        // Outside of its height.
        .child(div().absolute().left_0().top_full().w_full().h(px(1.)).bg(cx.theme().border))
}

/// With as much room at its sides as icons have in their buttons.
pub fn edits_line(edits: Edits, cx: &App) -> Div {
    h_flex()
        .flex_none()
        .gap_2()
        .px(px(design().title.gap))
        .font_features(even_digits())
        .children(self::edits(edits, cx))
}

/// How many lines went and came, each only if there are any.
pub fn edits(Edits { deleted, added }: Edits, cx: &App) -> impl Iterator<Item = Div> + use<> {
    let counts = [("-", deleted, sign(Tone::Deleted, cx)), ("+", added, sign(Tone::Added, cx))];

    counts
        .into_iter()
        .filter(|(_, lines, _)| *lines > 0)
        .map(|(sign, lines, color)| div().text_color(color).child(format!("{sign}{lines}")))
}

/// The row of lines that a diff leaves out, in one of its columns.
pub fn gap(index: usize, count: usize, cx: &App) -> Div {
    let colours = colours(cx);

    // Each side goes to the middle of the divider: the row can be clicked there too.
    let row = match (index, count) {
        (0, 2) => h_flex().absolute().left_0().right(relative(0.5)),
        (_, 2) => h_flex().absolute().left(relative(0.5)).right_0(),
        _ => h_flex().absolute().left_0().right_0(),
    };

    row.cursor_pointer()
        .h(row_height())
        .text_size(ui_text())
        .line_height(row_height())
        .whitespace_nowrap()
        .overflow_hidden()
        .text_color(rgb(colours.number))
}

/// Lies over the wave.
pub fn gap_words(words: String, cx: &App) -> Div {
    div().pl(px(design().code.edge)).pr_2().bg(back(cx)).child(words)
}

/// Of `commit`, when no line of it is too long.
pub fn commit_height(body: &str, line: f32) -> f32 {
    let body = if body.is_empty() { 0. } else { 8. + body.lines().count() as f32 * line };
    16. + line + body
}

/// Over the first file of a diff that is one commit.
pub fn commit(signed: String, body: &str, cx: &App) -> Div {
    div()
        .relative()
        .w_full()
        .px_4()
        .py_2()
        .bg(cx.theme().background)
        .text_size(ui_text())
        .line_height(ui_line())
        .child(div().text_color(cx.theme().muted_foreground).child(signed))
        .when(!body.is_empty(), |this| this.child(div().pt_2().child(body.to_owned())))
        // Takes no height of its own, which would put the files off the grid.
        .child(div().absolute().left_0().bottom_0().w_full().h(px(1.)).bg(cx.theme().border))
}

pub fn find_text() -> Pixels {
    ui_text() * 11. / 12.
}

pub fn find_line() -> Pixels {
    ui_line()
}

pub fn find_panel(cx: &App) -> Div {
    let theme = cx.theme();

    h_flex()
        .absolute()
        .top_2()
        .right_4()
        .gap_1()
        .p_1()
        .rounded(theme.radius)
        .border_1()
        .border_color(theme.border)
        .bg(theme.background)
        .shadow_md()
        .text_size(ui_text())
        .line_height(ui_line())
        .text_color(theme.foreground)
}

pub fn find_field(is_focused: bool, cx: &App) -> Div {
    let theme = cx.theme();

    div()
        .w_40()
        .px_2()
        .py_0p5()
        .rounded(px(4.))
        .border_1()
        .border_color(if is_focused { theme.ring } else { theme.input })
        .font_family(theme.mono_font_family.clone())
}

pub fn find_count(cx: &App) -> Div {
    div().min_w_12().text_center().text_color(cx.theme().muted_foreground)
}

pub fn find_button(icon: &'static str, color: Hsla, cx: &App) -> Div {
    let hovered = cx.theme().accent;

    div()
        .flex()
        .size_6()
        .items_center()
        .justify_center()
        .rounded(px(4.))
        .cursor_pointer()
        .hover(|this| this.bg(hovered))
        .child(svg().path(icon).size(button_icon_side()).text_color(color))
}

/// Between a name and the menu under it.
pub const MENU_GAP: Pixels = px(4.);

pub fn menu(cx: &App) -> Div {
    let theme = cx.theme();

    div()
        .max_h(px(320.))
        .max_w(px(560.))
        .p_1()
        .rounded(theme.radius)
        .border_1()
        .border_color(theme.border)
        .bg(theme.background)
        .shadow_md()
        .text_size(ui_text())
        .line_height(ui_line())
        .text_color(theme.foreground)
}

pub fn menu_item(is_highlighted: bool, cx: &App) -> Div {
    let theme = cx.theme();

    h_flex()
        .justify_between()
        .gap_6()
        .px_2()
        .py_1()
        .rounded(px(4.))
        .cursor_pointer()
        .when(is_highlighted, |this| this.bg(theme.accent))
}

pub fn menu_place(place: String, cx: &App) -> Div {
    div().flex_none().text_color(cx.theme().muted_foreground).child(place)
}

pub fn menu_words(words: &'static str, cx: &App) -> Div {
    div().px_2().py_1().text_color(cx.theme().muted_foreground).child(words)
}

/// Lies over the code, always there; what is beside it is seen through its thumb.
pub fn scrollbar(styles: ScrollbarStyles, cx: &App) -> ScrollbarStyles {
    let track = |track: ScrollbarTrackStyle| track.bg(transparent_black()).border_color(transparent_black());
    let foreground = cx.theme().foreground;
    let opacity = design().scrollbar.thumb;

    let thumb = |opacity: f32| {
        move |thumb: ScrollbarThumbStyle| {
            thumb
                .width(px(design().scrollbar.width))
                .inset(px(design().scrollbar.inset))
                .radius(px(3.))
                .min_length(px(24.))
                .bg(foreground.opacity(opacity))
        }
    };

    styles
        .track(track)
        .track_hover(track)
        .track_active(track)
        .thumb(thumb(opacity))
        .thumb_hover(thumb(opacity + 0.08))
        .thumb_active(thumb(opacity + 0.16))
}

/// Under a file, sideways.
pub fn thin_scrollbar(styles: ScrollbarStyles) -> ScrollbarStyles {
    let thumb = |thumb: ScrollbarThumbStyle| thumb.width(px(4.)).inset(px(2.));

    styles
        .track(|track| track.width(px(design().code.padding)))
        .track_hover(|track| track.width(px(design().code.padding)))
        .track_active(|track| track.width(px(design().code.padding)))
        .thumb(thumb)
        .thumb_hover(thumb)
        .thumb_active(thumb)
}

pub fn char_width(window: &Window, cx: &App) -> f32 {
    let text = window.text_system();
    let font = text.resolve_font(&font(cx.theme().mono_font_family.clone()));

    let size = code_text();
    text.ch_advance(font, size).map_or(f32::from(size) * 0.6, f32::from)
}
