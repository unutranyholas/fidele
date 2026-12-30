//! The sidebar: its tabs, the slider over a tree and the rows.

use super::file_types::file_icon;
use super::palette::see_through;
use super::slider::ring;
use super::{Part, color, design, even_digits, folder_icon, icon, ui_line, ui_text};
use crate::api::Progress;
use gpui_kit::base::motion::{Spring, spring};
use gpui_kit::component::{ActiveTheme as _, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use std::cell::Cell;
use std::rc::Rc;
use std::time::Duration;

/// Of the line between commits. Two pixels of the screen have their middle between them, as circles with whole sides do.
const TRACK: Pixels = px(1.);
/// Of a dash, and of the gap after it.
const DASH: Pixels = px(2.);
/// The two rings where the branch began, with as much between them as they are thick.
const BASE: Pixels = px(10.);
const BASE_INNER: Pixels = px(6.);
const TREE: &str = "tree";
const ROW: &str = "row";
const TAB: &str = "tab";
/// Without going past the tab; a quarter of a pixel from it is there.
const TAB_SLIDE: Spring = Spring::new(Duration::from_millis(160)).with_epsilon(0.25);

/// Of files and commits.
pub fn row_height() -> Pixels {
    px(design().sidebar.row)
}

pub fn row_icon_side() -> Pixels {
    px(design().sidebar.icon)
}

fn count_text() -> Pixels {
    px(design().text.counts)
}

/// How much of the sidebar is over the files of the commits.
pub fn over_files(commits: Pixels) -> Pixels {
    px(design().sidebar.tab) + commits
}

/// How high a list of so many rows is.
pub fn rows_height(count: usize) -> Pixels {
    row_height() * count as f32 + px(design().sidebar.list_padding) * 2.
}

pub fn sidebar(cx: &App) -> Div {
    let theme = cx.theme();

    v_flex()
        .size_full()
        .bg(theme.sidebar)
        .text_color(theme.sidebar_foreground)
        .text_size(ui_text())
        .line_height(ui_line())
}

/// Over the rows of a tree, to the folder it shows. A long way goes on in the next line.
pub fn path_crumbs() -> Div {
    h_flex().flex_none().flex_wrap().px_2().pt(px(design().sidebar.list_padding))
}

/// A crumb and the slash after it, which stay in one line.
pub fn path_step(crumb: impl IntoElement, cx: &App) -> Div {
    let color = cx.theme().muted_foreground.opacity(0.5);
    let slash = h_flex().flex_none().justify_center().w_2().text_color(color).child("/");
    h_flex().min_w_0().max_w_full().child(crumb).child(slash)
}

/// To all files, with its icon in the column of the rows' signs.
pub fn root_crumb(id: impl Into<ElementId>, cx: &App) -> base::Button {
    let width = design().sidebar.sign + design().sidebar.side * 2.;
    // The icon is wider than the signs' column: with this the slash is as far from it as from a name.
    crumb_button(id, cx).flex_none().justify_center().w(px(width)).mr_1().child(folder_icon(cx))
}

pub fn path_crumb(id: impl Into<ElementId>, name: impl Into<SharedString>, cx: &App) -> base::Button {
    crumb_button(id, cx).min_w_0().px(px(design().title.gap)).child(row_name(name))
}

/// The folder that is shown leads nowhere.
pub fn last_crumb(name: impl Into<SharedString>) -> Div {
    h_flex().min_w_0().max_w_full().h(row_height()).px(px(design().title.gap)).child(row_name(name))
}

fn crumb_button(id: impl Into<ElementId>, cx: &App) -> base::Button {
    let theme = cx.theme();
    let (hovered, ring) = (theme.foreground.opacity(0.06), ring(px(1.), cx));

    base::Button::new(id)
        .flex()
        .items_center()
        .h(row_height())
        // The kit's button has lines as high as its font, and a cut name loses the tails of its letters there.
        .line_height(ui_line())
        .rounded(px(design().sidebar.corner))
        .text_color(theme.muted_foreground)
        .cursor_pointer()
        .hover(move |this| this.bg(hovered))
        .focus_visible(move |this| this.shadow(vec![ring]))
}

/// With a line under it, which the shown tab's strip covers: a border would be over it.
pub fn tabs_line(cx: &App) -> Div {
    let line = div().absolute().bottom_0().left_0().w_full().h(px(1.)).bg(cx.theme().border);
    div().relative().h(px(design().sidebar.tab)).flex_none().px_2().child(line)
}

pub fn tabs<T: Styled>(tabs: T) -> T {
    tabs.flex().flex_row()
}

/// Its name stands on a ground of its own, lower than the tab, while the pointer is over a tab that isn't shown.
pub fn tab(tab: base::Tab, name: &'static str, is_shown: bool, cx: &App) -> base::Tab {
    let theme = cx.theme();
    let hover = theme.foreground.opacity(0.06);
    let text = if is_shown { theme.foreground } else { theme.muted_foreground };

    let ground = h_flex()
        .h(row_height())
        .px_2()
        .rounded(px(design().sidebar.corner))
        .when(!is_shown, |this| this.group_hover(TAB, move |this| this.bg(hover)))
        .child(name);

    tab.group(TAB)
        .h(px(design().sidebar.tab))
        .text_size(ui_text())
        .line_height(ui_line())
        .font_weight(FontWeight::MEDIUM)
        .text_color(text)
        .cursor_pointer()
        .child(ground)
}

/// Under the shown tab, which says where it is before this is painted. It slides there from the one before.
pub fn tab_strip(shown: Rc<Cell<Bounds<Pixels>>>, cx: &App) -> impl IntoElement + use<> {
    let color = cx.theme().primary;

    canvas(
        move |line, window, cx| {
            let tab = shown.get();
            let left = spring("tab-strip-left", tab.left() - line.left(), TAB_SLIDE, window, cx);
            let width = spring("tab-strip-width", tab.size.width, TAB_SLIDE, window, cx);
            let height = px(design().sidebar.tab_line);
            Bounds::new(point(line.left() + left, line.bottom() - height), size(width, height))
        },
        move |_, strip, window, _| window.paint_quad(fill(strip, color)),
    )
    .absolute()
    .inset_0()
}

pub fn loading(cx: &App) -> Div {
    div().text_color(cx.theme().muted_foreground).child("Loading…")
}

/// Under a tree, always in sight.
pub fn foot(cx: &App) -> Div {
    v_flex().flex_none().border_t_1().border_color(cx.theme().border)
}

/// As high as the tabs over the tree, with its ends where those of the rows are.
pub fn foot_line() -> Div {
    h_flex().relative().gap_2().h(px(design().sidebar.tab)).px(px(8. + design().sidebar.side))
}

/// Beside what a tree adds up to, and narrower where that has no room.
pub fn filter_slider() -> Div {
    div().min_w_0().flex_1().max_w(px(144.))
}

/// Takes the height that is left.
pub fn rest() -> Div {
    v_flex().flex_1().min_h_0()
}

/// Around the rows of a list.
pub fn rows_box<T: Styled + InteractiveElement>(rows: T) -> T {
    rows.group(TREE).flex_1().min_h_0().px_2().py(px(design().sidebar.list_padding))
}

/// What a row shows besides its name.
#[derive(Clone, Copy)]
pub struct RowLook {
    /// It stands for what the front window shows.
    pub is_front: bool,
    /// A window was opened from it.
    pub is_origin: bool,
    /// It has the keyboard or an open menu.
    pub has_ring: bool,
}

/// Nothing in it is counted.
pub fn doc_row(is_front: bool, has_ring: bool, cx: &App) -> Div {
    row(RowLook { is_front, is_origin: false, has_ring }, cx)
}

fn row(look: RowLook, cx: &App) -> Div {
    let theme = cx.theme();
    let over = || div().absolute().inset_0().rounded(px(design().sidebar.corner));
    let hover = theme.foreground.opacity(0.06);

    let state = if look.is_front {
        over().bg(theme.sidebar.blend(theme.primary.opacity(0.35)))
    } else {
        over().group_hover(ROW, move |this| this.bg(hover))
    };

    h_flex()
        .group(ROW)
        .relative()
        .w_full()
        .h(row_height())
        .gap(px(design().sidebar.gap))
        .px(px(design().sidebar.side))
        .cursor_pointer()
        .when(look.is_origin, |this| this.rounded_xs())
        .child(state)
        .when(look.has_ring, |this| this.child(row_ring(cx)))
}

pub fn file_row(depth: usize, look: RowLook, cx: &App) -> Div {
    row(look, cx)
        .pl(px(design().sidebar.side) + px(design().sidebar.step) * depth as f32)
        .children((0..depth).map(|level| guide(level, cx)))
}

/// From a folder's sign down along what is in it, while the pointer is over the tree.
fn guide(level: usize, cx: &App) -> Div {
    div()
        .absolute()
        .top_0()
        .bottom_0()
        .left(
            px(design().sidebar.side)
                + px(design().sidebar.step) * level as f32
                + (px(design().sidebar.sign) - px(1.)) / 2.,
        )
        .w(px(1.))
        .bg(cx.theme().muted_foreground.opacity(0.2))
        .invisible()
        .group_hover(TREE, |this| this.visible())
}

pub fn commit_row(look: RowLook, cx: &App) -> Div {
    row(look, cx)
}

/// The branch the commits left stands back behind them.
pub fn commit_name(name: String, is_base: bool, cx: &App) -> Div {
    row_name(name).when(is_base, |this| this.text_color(cx.theme().muted_foreground))
}

/// What the track of commits goes through.
#[derive(Clone, Copy)]
pub enum Dot {
    /// A commit, or what will be one, by how much of it is read.
    Read(Progress),
    /// Where the branch began.
    Base,
}

impl Dot {
    fn side(self) -> Pixels {
        match self {
            Self::Read(Progress { total: 0, .. }) => px(7.),
            Self::Read(lines) => circle_side(lines.total),
            Self::Base => BASE,
        }
    }
}

#[derive(Clone, Copy)]
pub enum Line {
    Full,
    /// From what isn't committed.
    Dashed,
}

/// A commit's dot with the line up to the one over it. The line begins in the row over this one: drawn there, it would
/// end at that row's edge.
pub fn track(dot: Dot, over: Option<(Dot, Line)>, cx: &App) -> Div {
    let (row, side) = (row_height(), dot.side());
    let color = circle_color(cx);
    let plain = || div().relative().size(side).rounded_full();

    let circle = match dot {
        // A merge has no lines of its own.
        Dot::Read(lines) => read_circle(lines, cx).unwrap_or_else(|| plain().bg(color)),
        Dot::Base => {
            let ring = |side| div().flex_none().size(side).rounded_full().border_1().border_color(color);
            ring(BASE).flex().items_center().justify_center().child(ring(BASE_INNER))
        }
    };

    let line = over.map(|(over, line)| {
        let long = row - side / 2. - over.side() / 2.;
        let place = div().absolute().left_0().right_0().bottom((row + side) / 2.).h(long);

        place.child(match line {
            Line::Full => div().mx_auto().w(TRACK).h_full().bg(color),
            Line::Dashed => {
                let dash = || div().w(TRACK).h(DASH).bg(color);
                let count = ((long + DASH) / (DASH * 2.)).floor() as usize;
                let dashes = (0..count).map(|_| dash());
                v_flex().h_full().items_center().justify_center().gap(DASH).children(dashes)
            }
        })
    });

    sign_place().relative().h(row).children(line).child(circle)
}

/// Of circles, their rings and the lines between them. The row shows through as under the icons of files.
fn circle_color(cx: &App) -> Hsla {
    see_through(color(Part::Unread, cx), cx.theme().sidebar, 0.5)
}

pub fn row_name(name: impl Into<SharedString>) -> Div {
    div().min_w_0().truncate().child(name.into())
}

/// Of folders joined in one row the last says the most: without room the first ones go.
pub fn folder_name(name: impl Into<SharedString>) -> Div {
    row_name(name).text_ellipsis_start()
}

/// Whatever its size, a sign has its middle in the same column.
pub fn sign_place() -> Div {
    h_flex().flex_none().justify_center().w(px(design().sidebar.sign))
}

/// A folder's chevron, by whether it is open, or the icon of a file's type.
pub fn row_icon(name: &str, is_open: Option<bool>, cx: &App) -> Div {
    let side = row_icon_side();

    let sign = match is_open {
        Some(is_open) => {
            let turn = Transformation::rotate(percentage(if is_open { 0. } else { 0.75 }));

            icon(include_bytes!("icons/chevron.svg"), side, cx.theme().muted_foreground)
                .with_transformation(turn)
        }
        None => file_icon(name, side, cx),
    };

    sign_place().child(sign.flex_none())
}

/// What is left to read, in a column at the right edge.
fn read_sign(lines: Progress, cx: &App) -> Div {
    sign_place().children(read_circle(lines, cx))
}

/// As large as there are lines, and as full as there is left to read: it empties clockwise down to its ring.
pub fn read_circle(Progress { seen, total }: Progress, cx: &App) -> Option<Div> {
    let left = total.saturating_sub(seen) as f32 / total.max(1) as f32;
    (total > 0).then(|| pie(left, circle_side(total), cx))
}

/// Ten times the lines add the same to it, wherever it starts from.
pub fn circle_side(lines: usize) -> Pixels {
    let design = design();
    let reading = &design.reading;
    let few = reading.least_lines;
    let way = (lines as f32 / few).log(reading.most_lines / few).clamp(0., 1.);
    px((reading.least_circle + (reading.most_circle - reading.least_circle) * way).round())
}

/// A slice of a circle, up to the top clockwise, and a ring around the rest. The row shows through both, so they
/// don't lie on each other.
fn pie(share: f32, side: Pixels, cx: &App) -> Div {
    let color = circle_color(cx);
    let circle = div().relative().flex_none().size(side).rounded_full();

    if share >= 1. {
        return circle.bg(color);
    }

    if share <= 0. {
        return circle.border_1().border_color(color);
    }

    // Neither the last line left nor the first one read may be too thin to be seen.
    let turn = share.clamp(0.1, 0.9) * std::f32::consts::TAU;

    let slice = canvas(
        |_, _, _| (),
        move |place, (), window, _| {
            let (middle, radius) = (place.center(), place.size.width / 2.);
            let top = |radius: Pixels| middle - point(px(0.), radius);
            let start = |radius: Pixels| middle - point(radius * turn.sin(), radius * turn.cos());
            let is_large = turn > std::f32::consts::PI;

            let mut slice = PathBuilder::fill();
            slice.move_to(middle);
            slice.line_to(start(radius));
            slice.arc_to(point(radius, radius), px(0.), is_large, true, top(radius));
            slice.close();

            // A line is as thick on both sides of its path.
            let inner = radius - TRACK / 2.;
            let mut ring = PathBuilder::stroke(TRACK);
            ring.move_to(top(inner));
            ring.arc_to(point(inner, inner), px(0.), !is_large, true, start(inner));

            for path in [slice, ring] {
                match path.build() {
                    Ok(path) => window.paint_path(path, color),
                    Err(error) => eprintln!("{error:#}"),
                }
            }
        },
    );

    circle.child(slice.absolute().inset_0())
}

/// At the right edge of a file's row.
pub fn file_counts(edits: impl IntoIterator<Item = Div>, lines: Progress, cx: &App) -> Div {
    let edits = h_flex().gap_2().text_size(count_text()).font_features(even_digits()).children(edits);
    h_flex().ml_auto().flex_none().gap_2().child(edits).child(read_sign(lines, cx))
}

/// A line around a row that has the keyboard or an open menu.
pub fn row_ring(cx: &App) -> Div {
    div().absolute().inset_0().rounded(px(design().sidebar.corner)).border_1().border_color(cx.theme().ring)
}
