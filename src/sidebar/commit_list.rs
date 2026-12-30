//! What isn't committed yet, then the branch's commits, the newest first, and the branch that this one left. The files of
//! the chosen ones are under the list. Shift with a click or an arrow makes a run of neighbours.

use super::cursor::Cursor;
use super::runs::{Chosen, commits_in};
use crate::api::{CommitEntry, Commits, DiffOf, Progress};
use crate::asked::Asked;
use crate::local_time::local_time;
use crate::look::{self, Dot, Line, RowLook};
use crate::read_slider::read_words;
use crate::screen::{Area, List, Origin, View};
use crate::state::State;
use crate::windows::threads::{Places, frame_of};
use crate::workspace::{Next, OWN_LETTERS, Previous};
use gpui_kit::component::ElementExt as _;
use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::*;
use std::collections::HashSet;
use std::ops::Range;

/// The row of what isn't committed yet, and the window it opens.
pub const UNCOMMITTED: &str = "Uncommitted";

/// Its key among the hashes of commits.
pub const UNCOMMITTED_ROW: &str = "uncommitted";

/// The key of the last row.
const BASE_ROW: &str = "base";

const AREA: Area = Area::Side(List::Commits);

/// As many letters of a hash as tell commits apart.
const SHORT_HASH: usize = 11;

pub struct CommitList {
    state: State,
    places: Places,
    cursor: Cursor,
    chosen: Chosen,
    view: View,
    /// Rows with windows opened from here.
    origins: HashSet<String>,
}

#[derive(Clone, Copy)]
enum Row<'a> {
    Uncommitted(Progress),
    Commit(&'a CommitEntry),
    /// The branch that this one left.
    Base(&'a str),
}

impl<'a> Row<'a> {
    fn key(self) -> &'a str {
        match self {
            Self::Uncommitted(_) => UNCOMMITTED_ROW,
            Self::Commit(commit) => &commit.hash,
            Self::Base(_) => BASE_ROW,
        }
    }

    fn name(self) -> &'a str {
        match self {
            Self::Uncommitted(_) => UNCOMMITTED,
            Self::Commit(commit) => &commit.subject,
            Self::Base(name) => name,
        }
    }

    fn lines(self) -> Progress {
        match self {
            Self::Uncommitted(lines) => lines,
            Self::Commit(CommitEntry { seen, total, .. }) => Progress { seen: *seen, total: *total },
            Self::Base(_) => Progress::default(),
        }
    }

    fn about(self) -> String {
        let read = read_words(self.lines());

        match self {
            Self::Uncommitted(_) => read,
            Self::Base(name) => format!("Show {name}"),
            Self::Commit(CommitEntry { hash, date, .. }) => {
                let short = hash.get(..SHORT_HASH).unwrap_or(hash);
                format!("{read} · {} · {short}", local_time(date))
            }
        }
    }
}

impl EventEmitter<Asked> for CommitList {}

impl CommitList {
    pub fn new(state: State, places: Places, cx: &mut Context<Self>) -> Self {
        cx.observe(&state.commits, |this, _, cx| this.show_chosen(cx)).detach();

        Self {
            state,
            places,
            cursor: Cursor::new(look::row_height, cx),
            chosen: Chosen::default(),
            view: View::default(),
            origins: HashSet::new(),
        }
    }

    fn listed<'a>(&self, cx: &'a App) -> Vec<Row<'a>> {
        let Some(Commits { uncommitted, list, base }) = self.state.commits.read(cx).get() else {
            return Vec::new();
        };

        uncommitted
            .map(Row::Uncommitted)
            .into_iter()
            .chain(list.iter().map(Row::Commit))
            .chain(base.as_deref().map(Row::Base))
            .collect()
    }

    /// How many rows there are; none until they are loaded.
    pub fn count(&self, cx: &App) -> Option<usize> {
        self.state.commits.read(cx).get()?;
        Some(self.listed(cx).len())
    }

    /// The diff whose files are chosen; none once nothing is left uncommitted.
    pub fn diff(&self, cx: &App) -> Option<&DiffOf> {
        let is_committed = || self.state.commits.read(cx).get().is_some_and(|all| all.uncommitted.is_none());
        self.view.listed.as_ref().filter(|of| **of != DiffOf::Uncommitted || !is_committed())
    }

    fn keys(&self, cx: &App) -> Vec<String> {
        self.listed(cx).into_iter().map(|row| row.key().to_owned()).collect()
    }

    fn hashes(&self, cx: &App) -> Vec<String> {
        let commits = self.state.commits.read(cx).get().map_or(&[][..], |commits| &commits.list);
        commits.iter().map(|commit| commit.hash.clone()).collect()
    }

    /// Those that open a window.
    pub fn all(&self, cx: &App) -> Option<Vec<String>> {
        self.state.commits.read(cx).get()?;
        Some(self.keys(cx).into_iter().filter(|key| key != BASE_ROW).collect())
    }

    pub fn reveal(&self, key: &str, cx: &App) {
        let listed = self.listed(cx);

        if let Some(at) = listed.iter().position(|row| row.key() == key) {
            self.cursor.reveal(at, listed.len());
        }
    }

    pub fn show(&mut self, view: View, origins: HashSet<String>, cx: &mut Context<Self>) {
        self.view = view;
        self.origins = origins;
        self.show_chosen(cx);
    }

    fn show_chosen(&mut self, cx: &mut Context<Self>) {
        self.chosen.show(match self.diff(cx) {
            Some(DiffOf::Commits(run)) => commits_in(run, &self.hashes(cx)).to_vec(),
            Some(DiffOf::Uncommitted) => vec![UNCOMMITTED_ROW.to_owned()],
            Some(DiffOf::Change { .. }) | None => Vec::new(),
        });

        cx.notify();
    }

    /// Where the keyboard is, or comes to first: the chosen row.
    fn cursor_place(&self, cx: &App) -> usize {
        let place = |key: &str| self.listed(cx).iter().position(|row| row.key() == key);
        let at_chosen = || place(self.chosen.rows().first()?);
        self.cursor.key().and_then(place).or_else(at_chosen).unwrap_or_default()
    }

    fn open(&mut self, key: &str, cx: &mut Context<Self>) {
        self.cursor.put(key);
        let origin = Origin::Mark { area: AREA, key: key.to_owned() };

        let base = || self.state.commits.read(cx).get()?.base.clone();

        let asked = match key {
            UNCOMMITTED_ROW => Some(Asked::Uncommitted { origin }),
            BASE_ROW => base().map(Asked::Branch),
            hash => Some(Asked::Commit { hash: hash.to_owned(), origin }),
        };

        if let Some(asked) = asked {
            cx.emit(asked);
        }

        cx.notify();
    }

    fn extend(&mut self, to: &str, takes_focus: bool, cx: &mut Context<Self>) {
        let run = self.chosen.extend(&self.hashes(cx), self.cursor.key(), to);
        self.cursor.put(to);

        if let Some(run) = run {
            let origin = Origin::Mark { area: AREA, key: run.last.clone() };
            cx.emit(Asked::Extend { run, origin, takes_focus });
        }

        cx.notify();
    }

    fn on_key(&mut self, event: &KeyDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        let keys = self.keys(cx);

        let Some(here) = keys.get(self.cursor_place(cx)) else {
            return;
        };

        let Modifiers { shift, control, alt, platform, .. } = event.keystroke.modifiers;

        match event.keystroke.key.as_str() {
            _ if control || alt || platform => return,
            "enter" if shift => self.extend(here, false, cx),
            "enter" => self.open(here, cx),
            "space" if shift => self.extend(here, false, cx),
            key => {
                let Some(at) = self.led_by(&event.keystroke, cx) else {
                    return;
                };

                self.cursor.reveal(at, keys.len());

                if shift && matches!(key, "up" | "down") {
                    self.cursor.put(here);
                    self.extend(&keys[at], false, cx);
                } else {
                    self.cursor.put(&keys[at]);
                    cx.notify();
                }
            }
        }

        cx.stop_propagation();
    }

    fn led_by(&mut self, keystroke: &Keystroke, cx: &App) -> Option<usize> {
        let at = self.cursor_place(cx);
        let names: Vec<_> = self.listed(cx).into_iter().map(Row::name).collect();
        self.cursor.led_by(keystroke, &names, at)
    }

    /// `]` and `[` go through the commits, unless a subject here goes on with that sign.
    fn type_sign(&mut self, sign: &str, cx: &mut Context<Self>) {
        let typed = Keystroke { key: sign.into(), key_char: Some(sign.into()), ..Keystroke::default() };

        match self.led_by(&typed, cx) {
            Some(at) => {
                self.cursor.put(&self.keys(cx)[at]);
                self.cursor.reveal(at, self.listed(cx).len());
                cx.notify();
            }
            None => cx.propagate(),
        }
    }

    /// The dot of a row, and the line from the one over it.
    fn track(row: Row, over: Option<Row>, cx: &App) -> Div {
        let dot = |row: Row| match row {
            Row::Uncommitted(lines) => Dot::Read(lines),
            Row::Commit(_) => Dot::Read(row.lines()),
            Row::Base(_) => Dot::Base,
        };

        let over = over.map(|over| {
            let line = if matches!(over, Row::Uncommitted(_)) { Line::Dashed } else { Line::Full };
            (dot(over), line)
        });

        look::track(dot(row), over, cx)
    }

    fn row(
        &self,
        at: usize,
        is_here: bool,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let listed = self.listed(cx);
        let row = listed[at];
        let track = Self::track(row, at.checked_sub(1).map(|at| listed[at]), cx);
        let is_base = matches!(row, Row::Base(_));
        let (key, name, about) = (row.key().to_owned(), row.name().to_owned(), row.about());
        let lines = row.lines();

        let row_look = RowLook {
            is_front: self.chosen.rows().contains(&key),
            is_origin: self.origins.contains(&key),
            has_ring: is_here && self.cursor.is_visible(window),
        };

        let is_commit = matches!(row, Row::Commit(_));
        let (places, pressed) = (self.places.clone(), key.clone());

        let row = look::commit_row(row_look, cx)
            .id(SharedString::from(key.clone()))
            .role(Role::TreeItem)
            .aria_label(name.clone())
            .aria_value(format!("{}/{}", lines.seen, lines.total))
            .aria_selected(row_look.is_front)
            .child(track)
            .child(look::commit_name(name, is_base, cx))
            .tooltip(move |window, cx| Tooltip::new(about.clone()).build(window, cx))
            .on_prepaint(move |bounds, _, _| places.borrow_mut().mark_at(AREA, &key, frame_of(bounds)))
            .on_click(cx.listener(move |this, event: &ClickEvent, _, cx| {
                // Enter comes as a click too, but the list has answered it.
                if event.is_keyboard() {
                    return;
                }

                if event.modifiers().shift && is_commit {
                    this.extend(&pressed, true, cx);
                } else {
                    this.open(&pressed, cx);
                }
            }));

        let row = row.test_support();
        if is_here { self.cursor.hold(row) } else { row }
    }
}

impl Render for CommitList {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if self.state.commits.read(cx).get().is_none() {
            return look::loading(cx).px_4().py_2();
        }

        let places = self.places.clone();

        let rows = uniform_list(
            "rows",
            self.listed(cx).len(),
            cx.processor(|this, range: Range<usize>, window, cx| {
                let here = this.cursor_place(cx);
                range.map(|at| this.row(at, at == here, window, cx)).collect()
            }),
        )
        .track_scroll(&self.cursor.scroll);

        look::rest()
            .key_context(OWN_LETTERS)
            .track_focus(&self.cursor.focus)
            .on_key_down(cx.listener(Self::on_key))
            .on_action(cx.listener(|this, _: &Next, _, cx| this.type_sign("]", cx)))
            .on_action(cx.listener(|this, _: &Previous, _, cx| this.type_sign("[", cx)))
            .on_prepaint(move |bounds, _, _| places.borrow_mut().begin_area(AREA, frame_of(bounds)))
            .child(
                look::rest()
                    .id("Commits")
                    .role(Role::Tree)
                    .aria_label("Commits")
                    .child(look::rows_box(rows))
                    .test_support(),
            )
    }
}
