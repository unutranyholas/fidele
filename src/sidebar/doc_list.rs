//! The docs, in the order of their files' names.

use super::cursor::Cursor;
use crate::api::DocEntry;
use crate::asked::Asked;
use crate::docs::{chosen, view_of};
use crate::look;
use crate::screen::View;
use crate::state::State;
use crate::workspace::OWN_LETTERS;
use gpui_kit::*;
use std::ops::Range;

pub struct DocList {
    state: State,
    view: View,
    cursor: Cursor,
}

impl EventEmitter<Asked> for DocList {}

impl DocList {
    pub fn new(state: State, cx: &mut Context<Self>) -> Self {
        cx.observe(&state.docs, |_, _, cx| cx.notify()).detach();
        Self { state, view: View::default(), cursor: Cursor::new(look::row_height, cx) }
    }

    pub fn show(&mut self, view: View, cx: &mut Context<Self>) {
        self.view = view;
        cx.notify();
    }

    fn listed<'a>(&self, cx: &'a App) -> &'a [DocEntry] {
        self.state.docs.read(cx).get().map_or(&[], Vec::as_slice)
    }

    /// Where the keyboard is, or comes to first: the doc on screen.
    fn cursor_place(&self, cx: &App) -> usize {
        let docs = self.listed(cx);
        let place = |name: &str| docs.iter().position(|doc| doc.name == name);
        let on_screen = || place(&chosen(docs, &self.view)?.name);
        self.cursor.key().and_then(place).or_else(on_screen).unwrap_or_default()
    }

    fn open(&mut self, name: &str, cx: &mut Context<Self>) {
        self.cursor.put(name);
        cx.emit(Asked::View(view_of(self.listed(cx), name, &self.view)));
        cx.notify();
    }

    fn on_key(&mut self, event: &KeyDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        let at = self.cursor_place(cx);
        let docs = self.listed(cx).to_vec();

        let Some(here) = docs.get(at) else {
            return;
        };

        if event.keystroke.key == "enter" && !event.keystroke.modifiers.modified() {
            self.open(&here.name, cx);
            return cx.stop_propagation();
        }

        let titles: Vec<_> = docs.iter().map(|doc| doc.title.as_str()).collect();

        if let Some(at) = self.cursor.led_by(&event.keystroke, &titles, at) {
            self.cursor.reveal(at, docs.len());
            self.cursor.put(&docs[at].name);
            cx.notify();
            cx.stop_propagation();
        }
    }

    fn row(
        &self,
        at: usize,
        is_here: bool,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let docs = self.listed(cx);
        let DocEntry { name, title } = docs[at].clone();
        let is_chosen = chosen(docs, &self.view).is_some_and(|doc| doc.name == name);

        let row = look::doc_row(is_chosen, is_here && self.cursor.is_visible(window), cx)
            .id(SharedString::from(name.clone()))
            .role(Role::TreeItem)
            .aria_label(title.clone())
            .aria_selected(is_chosen)
            .child(look::row_name(title))
            .on_click(cx.listener(move |this, event: &ClickEvent, _, cx| {
                // Enter comes as a click too, but the list has answered it.
                if !event.is_keyboard() {
                    this.open(&name, cx);
                }
            }))
            .test_support();

        if is_here { self.cursor.hold(row) } else { row }
    }
}

impl Render for DocList {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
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
            .child(
                look::rest()
                    .id("Docs")
                    .role(Role::Tree)
                    .aria_label("Docs")
                    .child(look::rows_box(rows))
                    .test_support(),
            )
    }
}
