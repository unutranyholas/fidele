//! How much of what a window shows is read, in its title: a circle that opens the menu to mark it all.

use crate::api::{Progress, Readable};
use crate::look;
use crate::mark_menu::Subject;
use crate::read_slider::read_words;
use crate::reading::marks::Mark;
use crate::state::{Live, State};
use gpui_kit::component::menu::DropdownMenu as _;
use gpui_kit::*;
use std::rc::Rc;

pub struct MarkRead {
    what: Readable,
    state: State,
    progress: Entity<Live<Progress>>,
}

impl MarkRead {
    pub fn new(what: Readable, state: State, cx: &mut Context<Self>) -> Self {
        let (server, asked) = (state.server.clone(), what.clone());

        let progress = cx.new(|cx| {
            let mut progress = Live::new(move || server.read_count(&asked));
            progress.reload(cx);
            progress
        });

        cx.observe(&progress, |_, _, cx| cx.notify()).detach();

        cx.observe(&state.marks, |this, _, cx| this.progress.update(cx, |live, cx| live.reload(cx))).detach();

        cx.observe(&state.versions, |this, _, cx| this.progress.update(cx, |live, cx| live.reload(cx)))
            .detach();

        Self { what, state, progress }
    }
}

impl Render for MarkRead {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let lines = self.progress.read(cx).get().copied().unwrap_or_default();
        let (state, what) = (self.state.clone(), self.what.clone());
        let mark = Rc::new(move |mark: Mark, cx: &mut App| state.mark(what.clone(), mark, cx));

        div().children(read_button("reading".into(), None, Subject { lines, mark, focus: None }, cx))
    }
}

/// A circle that opens the menu, with the numbers in its tooltip. `path` is of the file it is about, when there are others.
pub fn read_button(
    id: ElementId,
    path: Option<&str>,
    subject: Subject,
    cx: &App,
) -> Option<impl IntoElement + use<>> {
    let circle = look::read_circle(subject.lines, cx)?;
    let words = read_words(subject.lines);
    let label = path.map_or_else(|| words.clone(), |path| format!("{path}: {words}"));

    Some(
        look::circle_button(id, circle)
            .accessibility_label(label)
            .tooltip(words)
            .dropdown_menu_with_anchor(Anchor::TopRight, move |menu, window, cx| {
                subject.clone().fill(menu, window, cx)
            }),
    )
}
