//! Finds a file by pieces of its name; with nothing typed, one of those that were in front lately.

mod find_file;
mod fuzzy;
mod recent;

use crate::asked::Asked;
use crate::choices::{Choice, Choices, ChoicesEvent};
use crate::look;
use crate::state::State;
use crate::workspace::Close;
use find_file::{FileFinder, FoundFile, marked_parts, name_start};
use gpui_kit::*;
use recent::Recent;

const SHOWN: usize = 50;

pub struct QuickOpen {
    state: State,
    recent: Recent,
    /// The front window's file.
    front: Option<String>,
    choices: Entity<Choices>,
    open: Option<Open>,
}

struct Open {
    finder: FileFinder,
    /// What had the keyboard before, and gets it back.
    before: Option<FocusHandle>,
}

impl EventEmitter<Asked> for QuickOpen {}

impl QuickOpen {
    pub fn new(state: State, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let choices = cx.new(|cx| Choices::new("File name", window, cx));

        cx.subscribe_in(&choices, window, |this, _, event, _, cx| match event {
            ChoicesEvent::Typed => this.list(true, cx),
            ChoicesEvent::Chosen(path) => {
                this.open = None;
                cx.emit(Asked::Found { path: path.clone() });
                cx.notify();
            }
        })
        .detach();

        cx.observe(&state.files, |this, _, cx| {
            let finder = this.finder(cx);

            if let Some(open) = &mut this.open {
                open.finder = finder;
                this.list(false, cx);
            }
        })
        .detach();

        Self { recent: Recent::new(state.kept.clone()), state, front: None, choices, open: None }
    }

    pub fn show_front(&mut self, path: Option<String>) {
        if let Some(path) = path.as_ref().filter(|path| self.front.as_ref() != Some(path)) {
            self.recent.add(path);
        }

        self.front = path;
    }

    pub fn open(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.open.is_some() {
            return;
        }

        self.open = Some(Open { finder: self.finder(cx), before: window.focused(cx) });
        self.choices.update(cx, |choices, cx| choices.clear(window, cx));
        self.choices.focus_handle(cx).focus(window, cx);
        self.list(true, cx);
    }

    fn close(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(before) = self.open.take().and_then(|open| open.before) {
            before.focus(window, cx);
        }

        cx.notify();
    }

    /// Empties the field first, if there is something in it.
    fn step_back(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.choices.read(cx).typed(cx).is_empty() {
            self.close(window, cx);
        } else {
            self.choices.update(cx, |choices, cx| choices.clear(window, cx));
            self.list(true, cx);
        }
    }

    fn finder(&self, cx: &App) -> FileFinder {
        FileFinder::new(self.state.files.read(cx).get().map_or(&[], Vec::as_slice))
    }

    fn lately(&self, cx: &App) -> Vec<FoundFile> {
        let all = self.state.files.read(cx).get();

        let is_there = |path: &&String| {
            self.front.as_ref() != Some(*path) && all.is_some_and(|files| files.contains(path))
        };

        let found = |path: &String| FoundFile { path: path.clone(), matched: Vec::new() };
        self.recent.paths().iter().filter(is_there).map(found).collect()
    }

    /// The highlight starts over when something else is looked for.
    fn list(&mut self, starts_over: bool, cx: &mut Context<Self>) {
        let Some(open) = &self.open else {
            return;
        };

        let typed = self.choices.read(cx).typed(cx);
        let is_blank = typed.trim().is_empty();
        let found = if is_blank { self.lately(cx) } else { open.finder.find(&typed, SHOWN) };
        let is_missing = !is_blank && found.is_empty() && self.state.files.read(cx).get().is_some();
        let shown = found.into_iter().map(choice).collect();

        self.choices.update(cx, |choices, cx| {
            choices.show(shown, starts_over.then_some(0), is_missing.then_some("No such file"), cx);
        });

        cx.notify();
    }
}

fn choice(found: FoundFile) -> Choice {
    let start = name_start(&found.path);
    let length = found.path.chars().count();
    let start = found.path.get(..start).unwrap_or_default().chars().count();
    let name = marked_parts(&found, start..length);
    let folder = marked_parts(&found, 0..start.saturating_sub(1));

    Choice {
        key: found.path,
        row: Box::new(move |cx| look::file_choice(name.iter().cloned(), folder.iter().cloned(), cx)),
    }
}

impl Render for QuickOpen {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if self.open.is_none() {
            return div();
        }

        look::quick_open_layer(window)
            .on_action(cx.listener(|this, _: &Close, window, cx| this.step_back(window, cx)))
            // The keyboard doesn't leave it for what is under it.
            .capture_key_down(|event, _, cx| {
                if event.keystroke.key == "tab" {
                    cx.stop_propagation();
                }
            })
            .on_mouse_down(MouseButton::Left, cx.listener(|this, _, window, cx| this.close(window, cx)))
            .child(
                look::quick_open_popup(window, cx)
                    .id("quick-open")
                    .role(Role::Dialog)
                    .aria_label("Open a file")
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .child(self.choices.clone())
                    .test_support(),
            )
    }
}
