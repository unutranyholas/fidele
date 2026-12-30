//! Finds text in all the files of the window.

use super::*;
use crate::code::matches::{Match, Matches};
use crate::look::code::char_width;
use crate::look::code::{Mark, column, indent, shape};
use gpui_kit::component::input::{InputEvent, InputState};

#[derive(Default)]
pub struct Finding {
    /// While the panel is open.
    pub field: Option<Entity<InputState>>,
    /// Stays for the next time.
    query: String,
    matches: Matches,
    current: Option<usize>,
    /// How far the window was scrolled when the panel opened.
    began: f32,
}

impl Finding {
    /// Which match it is, of how many.
    pub fn count(&self) -> String {
        match (self.current, self.matches.all.len()) {
            (Some(current), all) => format!("{}/{all}", current + 1),
            (None, _) if self.query.is_empty() => String::new(),
            (None, _) => "0".to_owned(),
        }
    }
}

impl CodeView {
    pub(super) fn open_find(&mut self, _: &Find, window: &mut Window, cx: &mut Context<Self>) {
        let field = match &self.find.field {
            Some(field) => field.clone(),
            None => self.make_field(window, cx),
        };

        field.update(cx, |field, cx| {
            field.focus(window, cx);
            field.select_all(window, cx);
        });

        cx.notify();
    }

    fn make_field(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Entity<InputState> {
        let query = self.find.query.clone();
        let field = cx.new(|cx| InputState::new(window, cx).placeholder("Find").default_value(query.clone()));

        cx.subscribe_in(&field, window, |this, field, event, window, cx| match event {
            InputEvent::Change => {
                let query = field.read(cx).value().to_string();
                this.search(query, window, cx);
            }
            InputEvent::PressEnter { shift, .. } => this.go_to_match(if *shift { -1 } else { 1 }, window, cx),
            InputEvent::Focus | InputEvent::Blur => cx.notify(),
        })
        .detach();

        self.find.began = self.scrolled();
        self.find.field = Some(field.clone());
        self.search(query, window, cx);
        field
    }

    /// The match stays on screen; the next search starts with the same words.
    pub(super) fn close_find(&mut self, _: &CloseFind, window: &mut Window, cx: &mut Context<Self>) {
        self.find = Finding { query: std::mem::take(&mut self.find.query), ..Finding::default() };
        self.focus.focus(window, cx);
        cx.notify();
    }

    fn search(&mut self, query: String, window: &Window, cx: &mut Context<Self>) {
        self.find.matches = Matches::of(&self.items, &query);
        self.find.current = self.first_place().and_then(|first| self.find.matches.from(first));

        if query.is_empty() {
            self.scroll_to(self.find.began);
        }

        self.find.query = query;
        self.show_match(window, cx);
        cx.notify();
    }

    /// The first row on screen, counted with the hidden ones as matches are.
    fn first_place(&self) -> Option<Place> {
        let Held { path, side, line, .. } = self.anchor()?.first;
        let item = self.items.iter().position(|item| item.path == path)?;
        let row = self.items[item].all_rows().iter().position(|row| row.line(side) == Some(line))?;

        Some(Place { item, row })
    }

    /// The files changed under an open search.
    pub(super) fn search_again(&mut self) {
        if self.find.field.is_none() {
            return;
        }

        let current = self.find.current.and_then(|at| self.find.matches.all.get(at)).cloned();
        self.find.matches = Matches::of(&self.items, &self.find.query);

        self.find.current = current.and_then(|current| {
            let is_same = |found: &Match| {
                (found.place.item, found.side, found.line, &found.span)
                    == (current.place.item, current.side, current.line, &current.span)
            };

            let same = self.find.matches.all.iter().position(is_same);
            same.or_else(|| self.find.matches.from(current.place))
        });

        if self.find.current.is_none() {
            self.find.current = self.first_place().and_then(|first| self.find.matches.from(first));
        }
    }

    pub(super) fn go_to_match(&mut self, by: isize, window: &Window, cx: &mut Context<Self>) {
        let all = self.find.matches.all.len();

        if let Some(current) = self.find.current {
            self.find.current = Some((current + all).saturating_add_signed(by) % all);
        }

        self.show_match(window, cx);
        cx.notify();
    }

    fn show_match(&mut self, window: &Window, cx: &Context<Self>) {
        let Some(found) = self.find.current.and_then(|at| self.find.matches.all.get(at)).cloned() else {
            return;
        };

        let at = found.place.item;
        self.items[at].reveal(found.side, found.line);
        self.lay_out(self.stack.height());

        let Some(spot) = self.spot_of(at, found.side, found.line, (self.height() - self.row_height) / 2.)
        else {
            return;
        };

        let top = self.shown().top_of(spot);

        if top < self.under_heading(at).max(0.) || top + self.row_height > self.height() {
            self.scroll_to(self.stack.scroll_to(spot));
        }

        self.show_across(&found, window, cx);
    }

    /// Scrolls sideways as little as the match needs.
    fn show_across(&mut self, found: &Match, window: &Window, cx: &App) {
        let letter = px(char_width(window, cx));
        let item = &self.items[found.place.item];

        let Some(line) = item.lines(found.side).get(found.line - 1) else {
            return;
        };

        let line = shape(line.painted.clone(), window, cx);
        let (from, to) = (line.x_for_index(found.span.start), line.x_for_index(found.span.end));
        let (_, width) = column(0, item.sides.len(), self.scroll.bounds().size.width);
        let room = width - self.gutter(letter) - indent(true) * 2.;
        let across = px(item.across.get());

        if to - across > room {
            item.across.set((to - room).into());
        } else if from < across {
            item.across.set(from.into());
        }
    }

    pub(super) fn found_on(
        &self,
        item: usize,
        side: Side,
        line: usize,
    ) -> impl Iterator<Item = (Range<usize>, Mark)> {
        self.find.matches.on(item, side, line).map(|(at, found)| {
            let mark = if self.find.current == Some(at) { Mark::FoundNow } else { Mark::Found };
            (found.span.clone(), mark)
        })
    }
}
