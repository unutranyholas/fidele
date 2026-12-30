//! A file's code in a window.

use super::item::{Item, Prepared, Seen};
use super::lines;
use super::view::{CodeView, Happened, LineKey};
use crate::api::{Lines, SeenLines, Source};
use crate::asked::Asked;
use crate::state::State;
use crate::windows::body::Making;
use anyhow::Result;
use gpui_kit::component::{ActiveTheme as _, Theme};
use gpui_kit::*;

pub struct CodeWindow {
    path: SharedString,
    state: State,
    view: Entity<CodeView>,
    /// The text on screen.
    source: Option<Source>,
    /// How many times the file had changed when it was last asked for.
    asked: usize,
    /// What to show once the text is here.
    target: Option<Shown>,
}

/// Where a window of a file starts.
#[derive(Clone, Copy)]
pub struct Shown {
    pub lines: Option<Lines>,
    /// The first line on screen, if not the lines.
    pub top: Option<usize>,
    /// Of the code in sight.
    pub height: f32,
}

impl EventEmitter<Asked> for CodeWindow {}

impl Focusable for CodeWindow {
    fn focus_handle(&self, cx: &App) -> FocusHandle {
        self.view.focus_handle(cx)
    }
}

impl CodeWindow {
    /// `source` is the file's text, if it is known already.
    pub fn new(
        making: Making,
        path: &str,
        source: Option<Source>,
        target: Shown,
        state: State,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let view = cx.new(|cx| CodeView::new(making, state.clone(), window, cx));

        cx.subscribe(&view, |_, _, asked: &Asked, cx| cx.emit(asked.clone())).detach();

        cx.subscribe(&view, |this, _, happened, cx| {
            if let Happened::Read(read) = happened {
                this.mark_read(read, cx);
            }
        })
        .detach();

        // The threads follow the lines, so what is around is drawn again too.
        cx.observe(&view, |_, _, cx| cx.notify()).detach();

        cx.observe(&state.versions, |this, versions, cx| {
            let version = versions.read(cx).of(&this.path);

            if this.asked != version {
                this.asked = version;
                this.load(cx);
            }
        })
        .detach();

        cx.observe(&state.marks, |this, _, cx| this.load_seen(cx)).detach();
        cx.observe_global::<Theme>(|this, cx| this.colour(cx)).detach();
        cx.on_release(|this, cx| this.leave(cx)).detach();

        let mut this = Self {
            asked: state.versions.read(cx).of(path),
            path: path.to_owned().into(),
            state,
            view,
            source: None,
            target: Some(target),
        };

        match source {
            Some(source) => this.show(source, cx),
            None => this.load(cx),
        }

        this
    }

    /// The first line on screen.
    pub fn top(&self, cx: &App) -> Option<usize> {
        self.view.read(cx).first_line()
    }

    pub fn line_top(&self, line: usize, cx: &App) -> f32 {
        self.view.read(cx).line_top(line)
    }

    fn load(&self, cx: &mut Context<Self>) {
        let (server, path) = (self.state.server.clone(), self.path.clone());
        let asked = self.asked;

        cx.spawn(async move |this, cx| {
            let source = cx.background_spawn(async move { server.file(&path) }).await?;

            this.update(cx, |this, cx| {
                if this.asked == asked {
                    this.show(source, cx);
                }
            })
        })
        .detach_and_log_err(cx);
    }

    fn show(&mut self, source: Source, cx: &mut Context<Self>) {
        if self.source.as_ref().is_some_and(|shown| shown.version == source.version) {
            return self.load_links(cx);
        }

        self.leave(cx);

        let mut item = Item::code(self.path.clone(), &source.text);
        self.source = Some(source);

        self.view.update(cx, |view, cx| {
            view.show(
                |items| {
                    if let Some(old) = items.first_mut() {
                        item.follow(old);
                    }

                    vec![item]
                },
                cx,
            );

            if let Some(Shown { lines, top, height }) = self.target.take() {
                view.start_at(lines, top, height, cx);
            }
        });

        self.colour(cx);
        self.load_links(cx);
        self.load_seen(cx);
    }

    fn version(&self) -> Option<String> {
        self.source.as_ref().map(|source| source.version.clone())
    }

    /// Asks something about the text on screen; the answer doesn't count once another is there.
    fn ask<T: Send + 'static>(
        &self,
        cx: &mut Context<Self>,
        ask: impl FnOnce() -> Result<T> + Send + 'static,
        then: impl FnOnce(&mut Self, T, &mut Context<Self>) + 'static,
    ) {
        let version = self.version();

        cx.spawn(async move |this, cx| {
            let answer = cx.background_spawn(async move { ask() }).await?;

            this.update(cx, |this, cx| {
                if this.version() == version {
                    then(this, answer, cx);
                }
            })
        })
        .detach_and_log_err(cx);
    }

    fn change(&self, cx: &mut Context<Self>, change: impl FnOnce(&mut Item)) {
        self.view.update(cx, |view, cx| {
            view.change(cx, |items| {
                if let Some(item) = items.first_mut() {
                    change(item);
                }
            });
        });
    }

    fn colour(&self, cx: &mut Context<Self>) {
        let Some(source) = &self.source else {
            return;
        };

        let (text, path) = (source.text.clone(), self.path.clone());
        let theme = cx.theme().highlight_theme.clone();

        let colour = move || {
            let mut after = lines::plain(&text).to_vec();
            lines::colour(&mut after, &path, &theme);
            Ok(Prepared { before: lines::Lines::default(), after: after.into(), is_whole: true })
        };

        self.ask(cx, colour, |this, prepared, cx| this.change(cx, |item| item.take(prepared)));
    }

    /// The code stands without its links: TypeScript may still be reading the project.
    fn load_links(&self, cx: &mut Context<Self>) {
        let (server, path) = (self.state.server.clone(), self.path.clone());

        self.ask(
            cx,
            move || server.links(&path),
            |this, links, cx| this.change(cx, |item| item.set_links(links)),
        );
    }

    fn load_seen(&self, cx: &mut Context<Self>) {
        let (server, path) = (self.state.server.clone(), self.path.clone());

        self.ask(
            cx,
            move || server.seen_lines(&path),
            |this, seen, cx| {
                if this.version().as_ref() == Some(&seen.version) {
                    this.change(cx, |item| item.seen = Some(Seen::of_file(seen.lines)));
                }
            },
        );
    }

    /// Tells what was read last of the text that goes.
    fn leave(&mut self, cx: &mut App) {
        let read = self.view.update(cx, |view, _| view.take_report());

        if let (Some(read), Some(version)) = (read, self.version()) {
            let (path, seen) = (self.path.clone(), SeenLines { version, lines: lines_of(&read) });
            self.state.tell(cx, move |server| server.mark_read(&path, &seen));
        }
    }

    fn mark_read(&self, read: &[LineKey], cx: &mut Context<Self>) {
        let Some(version) = self.version() else {
            return;
        };

        let (server, path) = (self.state.server.clone(), self.path.clone());
        let seen = SeenLines { version, lines: lines_of(read) };

        cx.spawn(async move |this, cx| {
            let marked = cx.background_spawn(async move { server.mark_read(&path, &seen) }).await;

            if marked.is_err() {
                this.update(cx, |this, cx| this.view.update(cx, |view, _| view.report_again()))?;
            }

            marked
        })
        .detach_and_log_err(cx);
    }
}

fn lines_of(read: &[LineKey]) -> Vec<usize> {
    read.iter().filter_map(|line| line.after).collect()
}

impl Render for CodeWindow {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        self.view.clone()
    }
}
