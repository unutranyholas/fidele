//! The middle of the window: a doc. The sidebar lists them.

mod blocks;
mod diagram;
pub mod doc;
mod doc_view;
mod drawing;
mod inline;
mod picture;
pub mod pictures;
mod tags;
mod zoom;

pub use blocks::Look;
pub use tags::{Label, Letters};

use crate::api::DocEntry;
use crate::asked::Asked;
use crate::look::docs as look;
use crate::screen::View;
use crate::state::State;
use crate::windows::threads::Places;
use doc_view::DocView;
use gpui_kit::component::v_flex;
use gpui_kit::*;
use std::collections::HashSet;

/// The doc a view shows, the first one when it names none.
pub fn chosen<'a>(entries: &'a [DocEntry], view: &View) -> Option<&'a DocEntry> {
    entries.iter().find(|entry| Some(&entry.name) == view.doc.as_ref()).or_else(|| entries.first())
}

/// The view with this doc in it.
pub fn view_of(entries: &[DocEntry], name: &str, view: &View) -> View {
    let is_first = entries.first().is_some_and(|entry| entry.name == name);
    let doc = (!is_first).then(|| name.to_owned());
    View { doc, ..view.clone() }
}

pub struct DocsPage {
    state: State,
    places: Places,
    view: View,
    /// Links that windows were opened from.
    marks: HashSet<String>,
    shown: Shown,
    /// A line of a doc to scroll to once that doc is shown.
    target: Option<(String, usize)>,
}

enum Shown {
    Nothing,
    Doc { name: String, view: Entity<DocView> },
}

impl EventEmitter<Asked> for DocsPage {}

impl DocsPage {
    pub fn new(state: State, places: Places, _: &mut Window, cx: &mut Context<Self>) -> Self {
        cx.observe(&state.docs, |this, _, cx| this.show_chosen(cx)).detach();

        Self {
            state,
            places,
            view: View::default(),
            marks: HashSet::new(),
            shown: Shown::Nothing,
            target: None,
        }
    }

    pub fn scroll_to(&mut self, name: String, line: usize, cx: &mut Context<Self>) {
        self.target = Some((name, line));
        self.show_chosen(cx);
    }

    /// What to show, and which of its links have windows.
    pub fn show(&mut self, view: View, marks: HashSet<String>, cx: &mut Context<Self>) {
        self.view = view;
        self.marks = marks;
        self.show_chosen(cx);
    }

    fn entries<'a>(&self, cx: &'a App) -> &'a [DocEntry] {
        self.state.docs.read(cx).get().map_or(&[], Vec::as_slice)
    }

    /// A doc that is shown already stays as it is, scrolled where it was.
    fn show_chosen(&mut self, cx: &mut Context<Self>) {
        match chosen(self.entries(cx), &self.view).cloned() {
            Some(entry) => self.show_doc(entry.name, cx),
            None => self.shown = Shown::Nothing,
        }

        cx.notify();
    }

    fn show_doc(&mut self, name: String, cx: &mut Context<Self>) {
        let same = if let Shown::Doc { name: shown, view } = &self.shown
            && *shown == name
        {
            Some(view.clone())
        } else {
            None
        };

        let view = same.unwrap_or_else(|| {
            let (state, places) = (self.state.clone(), self.places.clone());
            let view = cx.new(|cx| DocView::new(name.clone(), state, places, cx));
            cx.subscribe(&view, |_, _, asked: &Asked, cx| cx.emit(asked.clone())).detach();
            view
        });

        let target = self.target.take_if(|(doc, _)| *doc == name);

        view.update(cx, |view, cx| {
            view.mark(self.marks.clone(), cx);

            if let Some((_, line)) = target {
                view.scroll_to(line, cx);
            }
        });

        self.shown = Shown::Doc { name, view };
    }
}

impl Render for DocsPage {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let page = v_flex().size_full();

        let content = match &self.shown {
            Shown::Doc { view, .. } => view.clone().into_any_element(),
            Shown::Nothing if self.state.docs.read(cx).get().is_none() => return page,
            Shown::Nothing => {
                let text = "No docs yet: write one in .reading/docs.";
                let note = look::nothing(cx).id("nothing").role(Role::Label).aria_label(text);
                return page.child(note.test_support().child(text));
            }
        };

        page.child(div().flex_1().min_h_0().child(content))
    }
}

/// In place of what can't be shown.
fn problem_note(problem: String) -> impl IntoElement + Styled {
    div().id("problem").role(Role::Label).aria_label(problem.clone()).test_support().child(problem)
}
