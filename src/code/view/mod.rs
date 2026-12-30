//! Lines of code on screen, one file under another: what windows of files and of diffs share.

mod draw;
mod find;
mod find_bar;
mod follow;
mod pointer;
mod usages_menu;

use super::item::{Item, Place};
use super::reading::{LOOK, LOOKS_IN_REPORT, Reading};
use super::rows::{Gap, Row, Side};
use super::sides::{Change, Shown, Spot, Stack};
use crate::api::Lines;
use crate::asked::Asked;
use crate::look::code_row;
use crate::reading::marks::Mark;
use crate::screen::PanelId;
use crate::state::{self, State};
use crate::windows::body::Making;
use crate::windows::threads::Places;
use crate::workspace::shortcut;
use find::Finding;
use follow::{Hanging, LinkAt};
use gpui_kit::*;
use pointer::{Picking, Selection};
use std::collections::HashSet;
use std::ops::Range;
use std::time::Instant;

actions!(code, [Find, CloseFind, Copy, LineUp, LineDown, PageUp, PageDown, ToStart, ToEnd]);

const CONTEXT: &str = "Code";
const OUT_OF_FIELDS: Option<&str> = Some("Code && !Input");
/// As far as a browser scrolls with an arrow key.
const KEY_STEP: f32 = 40.;

pub fn init(cx: &mut App) {
    cx.bind_keys([
        shortcut("secondary-f", Find, Some(CONTEXT), cx),
        shortcut("secondary-c", Copy, OUT_OF_FIELDS, cx),
        shortcut("secondary-up", ToStart, OUT_OF_FIELDS, cx),
        shortcut("secondary-down", ToEnd, OUT_OF_FIELDS, cx),
        KeyBinding::new("home", ToStart, OUT_OF_FIELDS),
        KeyBinding::new("end", ToEnd, OUT_OF_FIELDS),
        KeyBinding::new("up", LineUp, OUT_OF_FIELDS),
        KeyBinding::new("down", LineDown, OUT_OF_FIELDS),
        KeyBinding::new("pageup", PageUp, OUT_OF_FIELDS),
        KeyBinding::new("pagedown", PageDown, OUT_OF_FIELDS),
        KeyBinding::new("shift-space", PageUp, OUT_OF_FIELDS),
        KeyBinding::new("space", PageDown, OUT_OF_FIELDS),
        KeyBinding::new("escape", CloseFind, Some("CodeFind")),
        KeyBinding::new("escape", CloseFind, Some("CodeFind > Input")),
    ]);

    usages_menu::init(cx);
}

/// A line on screen, by the files' order: one that stayed is in both columns and has both numbers.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct LineKey {
    pub item: usize,
    pub before: Option<usize>,
    pub after: Option<usize>,
}

pub enum Happened {
    /// Lines of these files came on screen.
    OnScreen(Vec<usize>),
    /// All the lines that were read of the texts on screen.
    Read(Vec<LineKey>),
    /// A file was marked by hand as a whole.
    Marked { path: SharedString, mark: Mark },
}

/// Words over the first file.
pub struct Info {
    pub signed: String,
    pub body: String,
}

pub struct CodeView {
    panel: PanelId,
    places: Places,
    state: State,
    focus: FocusHandle,
    items: Vec<Item>,
    /// Where the rows of the items are.
    stack: Stack,
    row_height: f32,
    /// Where the changes are in all the height of the stack.
    changes: Vec<Change>,
    /// And what is read.
    unread: Vec<Range<f32>>,
    info: Option<Info>,
    info_height: f32,
    scroll: ScrollHandle,
    ongoing: OngoingScroll,
    /// Lines whose numbers were clicked.
    picked: Option<Picking>,
    selection: Option<Selection>,
    /// What the pressed button drags.
    is_picking: bool,
    is_selecting: bool,
    /// The link under the pointer.
    hovered: Option<LinkAt>,
    /// The item and the hunk of left-out lines under the pointer.
    hovered_gap: Option<(usize, usize)>,
    cursor: CursorStyle,
    find: Finding,
    usages: Option<Hanging>,
    /// The last search of usages: the answer to an older one doesn't count.
    asked_usages: usize,
    on_screen: Vec<usize>,
    reading: Reading<LineKey>,
    _watch: Option<Task<()>>,
}

impl EventEmitter<Asked> for CodeView {}
impl EventEmitter<Happened> for CodeView {}

impl Focusable for CodeView {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl CodeView {
    pub fn new(
        Making { id, places }: Making,
        state: State,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        cx.observe(&state.comments, |this, _, cx| this.mark_comments(cx)).detach();

        cx.subscribe(&state.by_hand, |this, _, mark, cx| {
            if *mark == Mark::Unread {
                let on_screen = this.lines_on_screen(None);
                this.reading.forget(on_screen);
            }

            this.items.iter_mut().for_each(Item::let_go);
            this.find_unread();
            cx.notify();
        })
        .detach();

        let watch = (!state::is_driven()).then(|| Self::watch(window, cx));

        Self {
            panel: id,
            places,
            state,
            focus: cx.focus_handle(),
            items: Vec::new(),
            stack: Stack::default(),
            row_height: code_row(),
            changes: Vec::new(),
            unread: Vec::new(),
            info: None,
            info_height: 0.,
            scroll: ScrollHandle::new(),
            ongoing: OngoingScroll::default(),
            picked: None,
            selection: None,
            is_picking: false,
            is_selecting: false,
            hovered: None,
            hovered_gap: None,
            cursor: CursorStyle::Arrow,
            find: Finding::default(),
            usages: None,
            asked_usages: 0,
            on_screen: Vec::new(),
            reading: Reading::default(),
            _watch: watch,
        }
    }

    pub fn items(&self) -> &[Item] {
        &self.items
    }

    pub fn on_screen(&self) -> &[usize] {
        &self.on_screen
    }

    /// Changes the files; what is on screen stays in its place.
    pub fn change<T>(&mut self, cx: &mut Context<Self>, change: impl FnOnce(&mut Vec<Item>) -> T) -> T {
        let anchor = self.anchor();
        let answer = change(&mut self.items);
        self.lay_out(self.stack.height());
        self.hovered = None;
        self.mark_comments(cx);
        self.search_again();

        if let Some(anchor) = anchor {
            self.hold(&anchor);
        }

        cx.notify();
        answer
    }

    /// Other texts than before: what was read of those is forgotten.
    pub fn show(&mut self, make: impl FnOnce(&mut Vec<Item>) -> Vec<Item>, cx: &mut Context<Self>) {
        self.reading = Reading::default();
        self.selection = None;
        self.on_screen.clear();
        self.change(cx, |items| *items = make(items));
    }

    pub fn set_info(&mut self, info: Info, cx: &mut Context<Self>) {
        self.info = Some(info);
        cx.notify();
    }

    fn mark_comments(&mut self, cx: &mut Context<Self>) {
        let threads = self.state.comments.read(cx).get().map_or(&[][..], Vec::as_slice);

        for item in &mut self.items {
            item.mark_comments(threads);
        }

        cx.notify();
    }

    fn open_gap(&mut self, item: usize, gap: Gap, is_all: bool, cx: &mut Context<Self>) {
        self.hovered_gap = None;
        self.change(cx, |items| items[item].open_gap(gap, is_all));
    }

    fn lay_out(&mut self, height: f32) {
        for item in &mut self.items {
            item.set_row_height(self.row_height);
        }

        self.stack = Stack::new(self.items.iter().map(|item| item.columns.clone()), height);
        self.changes = self.stack.changes();
        self.find_unread();
    }

    fn find_unread(&mut self) {
        let places = |(file, item): (usize, &Item)| {
            let rows = item.unread_rows();
            rows.into_iter().filter_map(|rows| self.stack.place_in_all(file, &rows)).collect::<Vec<_>>()
        };

        self.unread = self.items.iter().enumerate().flat_map(places).collect();
    }

    /// The window or its rows are of another height: what is on screen stays in its place, and the top at the top.
    fn fit(&mut self, height: f32, row_height: f32) {
        let is_same = |a: f32, b: f32| (a - b).abs() < f32::EPSILON;

        if is_same(self.stack.height(), height) && is_same(self.row_height, row_height) {
            return;
        }

        let anchor = self.anchor().filter(|_| self.scroll.offset().y < px(0.));
        self.row_height = row_height;
        self.lay_out(height);

        if let Some(anchor) = anchor {
            self.hold(&anchor);
        }
    }

    /// What is above the files is scrolled first.
    fn scrolled(&self) -> f32 {
        -f32::from(self.scroll.offset().y) - self.info_height
    }

    fn scroll_to(&self, scrolled: f32) {
        self.scroll.set_offset(point(px(0.), px(-(scrolled + self.info_height).max(0.))));
    }

    /// The code on screen stays where it is, unless the heading over it is what's on screen.
    fn measured_info(&mut self, height: f32) {
        let scrolled = self.scrolled();
        let is_at_top = self.scroll.offset().y >= px(0.);
        self.info_height = height;

        if !is_at_top {
            self.scroll_to(scrolled);
        }
    }

    fn shown(&self) -> Shown<'_> {
        self.stack.at(self.scrolled())
    }

    fn height(&self) -> f32 {
        self.scroll.bounds().size.height.into()
    }

    fn row(&self, place: Place) -> Option<&Row> {
        self.items.get(place.item)?.rows.get(place.row)
    }

    /// The first line on screen, whole or not.
    pub fn first_line(&self) -> Option<usize> {
        let first = self.rows_on_screen().next()?;

        self.row(Place::of(first))?.line(self.side(first))
    }

    /// Selects lines of the only file and shows them.
    pub fn start_at(
        &mut self,
        lines: Option<Lines>,
        top: Option<usize>,
        height: f32,
        cx: &mut Context<Self>,
    ) {
        let show = |line: usize, y: f32| {
            self.scroll_to(self.stack.scroll_to(Spot { file: 0, column: 0, row: line.saturating_sub(1), y }));
        };

        if let Some(top) = top {
            show(top, 0.);
        } else if let Some((from, _)) = lines {
            show(from, (height - self.row_height) / 2.);
        }

        self.picked = lines.map(|(from, to)| Picking { item: 0, side: Side::After, from, to });
        cx.notify();
    }

    /// Where a line of the only file is, from the top of the code in sight.
    pub fn line_top(&self, line: usize) -> f32 {
        self.shown().top_of(Spot { file: 0, column: 0, row: line.saturating_sub(1), y: 0. })
    }

    pub fn show_file(&mut self, path: &str, cx: &mut Context<Self>) {
        if let Some(file) = self.items.iter().position(|item| item.path == path) {
            self.change(cx, |items| items[file].collapse(false));
            self.scroll_to(self.stack.scroll_to_file(file));
            cx.notify();
        }
    }

    /// Its heading stays where it is.
    fn toggle_file(&mut self, file: usize, cx: &mut Context<Self>) {
        let (scrolled, shown) = (self.scrolled(), self.shown());
        let is_over_code = shown.heading(file) > shown.top(file);

        self.hovered_gap = None;
        let is_collapsed = self.items[file].is_collapsed;
        self.change(cx, |items| items[file].collapse(!is_collapsed));
        let scrolled = if is_over_code { self.stack.scroll_to_file(file) } else { scrolled };
        self.scroll_to(scrolled.min(self.stack.end()));
    }

    /// To the next file, or to the end after the last one.
    fn mark_file(&self, file: usize, mark: Mark, cx: &mut Context<Self>) {
        cx.emit(Happened::Marked { path: self.items[file].path.clone(), mark });

        let next = file + 1;
        let is_last = next == self.items.len();
        self.scroll_to(if is_last { self.stack.end() } else { self.stack.scroll_to_file(next) });
        cx.notify();
    }

    /// Where the rows of a file come out from under its heading.
    fn under_heading(&self, file: usize) -> f32 {
        let item = &self.items[file];

        if item.has_heading { self.shown().heading(file) + item.ends()[0] } else { 0. }
    }

    fn side(&self, spot: Spot) -> Side {
        self.items[spot.file].sides[spot.column]
    }

    /// Of all the columns, those of a file one after another.
    fn rows_on_screen(&self) -> impl Iterator<Item = Spot> {
        let shown = self.shown();

        shown.files().flat_map(move |file| {
            (0..self.items[file].sides.len()).flat_map(move |column| shown.rows(file, column))
        })
    }

    /// The first lines that are whole on screen, the highest of them first.
    fn anchor(&self) -> Option<Anchor> {
        let first = |side: Side| {
            let is_whole = |spot: &Spot| spot.y >= self.under_heading(spot.file).max(0.);

            self.rows_on_screen().filter(|spot| is_whole(spot) && self.side(*spot) == side).find_map(|spot| {
                let line = self.row(Place::of(spot))?.line(side)?;
                Some(Held { path: self.items[spot.file].path.clone(), side, line, y: spot.y })
            })
        };

        match (first(Side::After), first(Side::Before)) {
            (Some(after), Some(before)) if before.y < after.y => {
                Some(Anchor { first: before, other: Some(after) })
            }
            (Some(after), before) => Some(Anchor { first: after, other: before }),
            (None, before) => before.map(|first| Anchor { first, other: None }),
        }
    }

    fn hold(&self, anchor: &Anchor) {
        let spot = |held: &Held| {
            let file = self.items.iter().position(|item| item.path == held.path)?;
            self.spot_of(file, held.side, held.line, held.y)
        };

        if let Some(first) = spot(&anchor.first) {
            let other = anchor.other.as_ref().and_then(spot);
            self.scroll_to(self.stack.hold(self.scrolled(), first, other));
        }
    }

    /// The row of a line, to be at some height.
    fn spot_of(&self, file: usize, side: Side, line: usize, y: f32) -> Option<Spot> {
        let item = self.items.get(file)?;
        Some(Spot { file, column: item.column_of(side)?, row: item.row_of(side, line)?, y })
    }

    /// Looks what is on screen for as long as the view lives, and tells now and then what was read.
    fn watch(window: &Window, cx: &mut Context<Self>) -> Task<()> {
        cx.spawn_in(window, async move |this, cx| {
            for look in 1_usize.. {
                cx.background_executor().timer(LOOK).await;

                let looked = this.update_in(cx, |this, window, cx| {
                    this.look(window);

                    if look.is_multiple_of(LOOKS_IN_REPORT)
                        && let Some(read) = this.take_report()
                    {
                        cx.emit(Happened::Read(read));
                    }
                });

                if looked.is_err() {
                    break;
                }
            }
        })
    }

    fn scroll_by(&mut self, by: f32, cx: &mut Context<Self>) {
        let least = -f32::from(self.scroll.max_offset().y);
        let now = f32::from(self.scroll.offset().y);
        self.scroll.set_offset(point(px(0.), px((now - by).clamp(least, 0.))));
        cx.notify();
    }

    fn page(&self) -> f32 {
        // A browser leaves an eighth of the page before on screen.
        self.height() * 0.875
    }

    /// Of the files, those whose rows are on screen; told when they change.
    fn note_on_screen(&mut self, cx: &mut Context<Self>) {
        let spots: Vec<_> = self.rows_on_screen().collect();
        let mut on_screen: Vec<usize> = spots.iter().map(|spot| spot.file).collect();
        on_screen.dedup();
        self.look_read(&spots);

        if self.on_screen != on_screen {
            self.on_screen.clone_from(&on_screen);
            cx.emit(Happened::OnScreen(on_screen));
        }
    }

    /// Lines that were read on screen look so once they have left it.
    fn look_read(&mut self, on_screen: &[Spot]) {
        let left = self.on_screen.iter().filter(|file| on_screen.iter().all(|spot| spot.file != **file));
        let gone: Vec<_> = left.copied().collect();
        let mut has_news = false;

        for file in gone {
            has_news |= self.items.get_mut(file).is_some_and(|item| item.look(std::iter::empty()));
        }

        for spots in on_screen.chunk_by(|a, b| a.file == b.file) {
            let item = &mut self.items[spots[0].file];
            let sides = item.sides;
            has_news |= item.look(spots.iter().map(|spot| (spot.row, sides[spot.column])));
        }

        if has_news {
            self.find_unread();
        }
    }

    /// Lines that are whole on screen, or in what `viewport` shows of it.
    fn lines_on_screen(&self, viewport: Option<Size<Pixels>>) -> HashSet<LineKey> {
        let body = self.scroll.bounds();

        let clip = viewport
            .map_or(body, |viewport| body.intersect(&Bounds { origin: Point::default(), size: viewport }));

        let top = f32::from(clip.top() - body.top());
        let bottom = top + f32::from(clip.size.height);

        self.rows_on_screen()
            .filter(|spot| {
                spot.y >= top.max(self.under_heading(spot.file)) && spot.y + self.row_height <= bottom
            })
            .filter_map(|spot| match self.row(Place::of(spot))? {
                Row::Line { before, after, is_changed } => {
                    // A replaced line and the one in its place are at different heights.
                    let has = |side: Side| !is_changed || self.side(spot) == side;

                    Some(LineKey {
                        item: spot.file,
                        before: before.filter(|_| has(Side::Before)),
                        after: after.filter(|_| has(Side::After)),
                    })
                }
                Row::Gap(_) | Row::Cut { .. } => None,
            })
            .collect()
    }

    fn look(&mut self, window: &Window) {
        // The driver keeps its window behind others.
        if window.is_visible() || cfg!(feature = "driver") {
            self.reading.look(&self.lines_on_screen(Some(window.viewport_size())), Instant::now());
        } else {
            self.reading.look_away();
        }
    }

    /// All the lines that were read, if there are new ones.
    pub fn take_report(&mut self) -> Option<Vec<LineKey>> {
        self.reading.report()
    }

    pub fn report_again(&mut self) {
        self.reading.report_again();
    }
}

/// A line that keeps its height on screen.
struct Held {
    path: SharedString,
    side: Side,
    line: usize,
    y: f32,
}

struct Anchor {
    first: Held,
    /// Of the other column.
    other: Option<Held>,
}
