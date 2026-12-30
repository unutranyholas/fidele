//! What commits or a branch changed, in a window.

use super::item::{Item, Prepared, Seen};
use super::lines::{self, Lines};
use super::lines_now::LinesNow;
use super::view::{CodeView, Happened, Info, LineKey};
use crate::api::{DiffLines, DiffOf, DiffText, Edits, Readable, Run, VersionLines};
use crate::asked::Asked;
use crate::diffs::patch::{self, FileDiff, Kind};
use crate::local_time::local_time;
use crate::reading::marks::Mark;
use crate::server::Server;
use crate::state::State;
use crate::windows::body::Making;
use anyhow::Result;
use gpui_kit::component::highlighter::HighlightTheme;
use gpui_kit::component::{ActiveTheme as _, Theme};
use gpui_kit::*;
use std::collections::{HashMap, HashSet};

pub struct DiffWindow {
    of: DiffOf,
    state: State,
    view: Entity<CodeView>,
    /// Of the diff on screen.
    version: Option<String>,
    /// The commit it starts from.
    from: Option<String>,
    loading: Loading,
    /// Files whose whole texts are asked for, or here.
    prepared: HashSet<SharedString>,
    /// How many times a file, and what is known of its links, had changed when its links and lines were last asked for.
    asked: HashMap<SharedString, usize>,
}

/// One request runs at a time; of those asked for meanwhile only one more runs, after it.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Loading {
    No,
    Runs,
    RunsAgain,
}

impl EventEmitter<Asked> for DiffWindow {}

impl Focusable for DiffWindow {
    fn focus_handle(&self, cx: &App) -> FocusHandle {
        self.view.focus_handle(cx)
    }
}

impl DiffWindow {
    /// `diff` is the text, if it is known already.
    pub fn new(
        making: Making,
        of: DiffOf,
        diff: Option<DiffText>,
        state: State,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let view = cx.new(|cx| CodeView::new(making, state.clone(), window, cx));

        cx.subscribe(&view, |_, _, asked: &Asked, cx| cx.emit(asked.clone())).detach();

        cx.subscribe(&view, |this, _, happened, cx| match happened {
            Happened::OnScreen(files) => this.load_files(files, cx),
            Happened::Read(read) => this.mark_read(read, cx),
            Happened::Marked { path, mark } => this.mark_file(path, *mark, cx),
        })
        .detach();

        // The threads follow the lines, so what is around is drawn again too.
        cx.observe(&view, |_, _, cx| cx.notify()).detach();
        cx.observe(&state.marks, |this, _, cx| this.load_seen(cx)).detach();

        cx.observe(&state.versions, |this, _, cx| {
            this.load_on_screen(cx);

            if this.is_on_disk() {
                this.load_seen(cx);
            }
        })
        .detach();

        cx.observe_global::<Theme>(|this, cx| {
            this.prepared.clear();
            this.load_on_screen(cx);
        })
        .detach();

        cx.on_release(|this, cx| this.leave(cx)).detach();

        let mut this = Self {
            of,
            state,
            view,
            version: None,
            from: None,
            loading: Loading::No,
            prepared: HashSet::new(),
            asked: HashMap::new(),
        };

        this.load_info(cx);

        match diff {
            Some(diff) => this.show(diff, cx),
            None => this.load(cx),
        }

        this
    }

    pub fn show_file(&self, path: &str, cx: &mut Context<Self>) {
        self.view.update(cx, |view, cx| view.show_file(path, cx));
    }

    /// Of all its files.
    pub fn edits(&self, cx: &App) -> Edits {
        let files =
            self.view.read(cx).items().iter().filter_map(|item| Some(item.diff.as_ref()?.file.edits()));

        files.fold(Edits::default(), |all, file| Edits {
            deleted: all.deleted + file.deleted,
            added: all.added + file.added,
        })
    }

    /// Whether the new text is that of the files now: line numbers are the same then.
    fn is_on_disk(&self) -> bool {
        matches!(self.of, DiffOf::Uncommitted | DiffOf::Change { branch: None, .. })
    }

    /// Who made the commit, if it is one.
    fn load_info(&self, cx: &mut Context<Self>) {
        let DiffOf::Commits(run) = &self.of else {
            return;
        };

        if !run.is_one() {
            return;
        }

        let (server, run): (Server, Run) = (self.state.server.clone(), run.clone());

        cx.spawn(async move |this, cx| {
            let commits = cx.background_spawn(async move { server.commit(&run) }).await?;

            this.update(cx, |this, cx| {
                if let Some(commit) = commits.into_iter().next() {
                    let signed = format!("{} · {}", commit.author, local_time(&commit.date));
                    let info = Info { signed, body: commit.body };
                    this.view.update(cx, |view, cx| view.set_info(info, cx));
                }
            })
        })
        .detach_and_log_err(cx);
    }

    fn load(&mut self, cx: &mut Context<Self>) {
        if self.loading != Loading::No {
            self.loading = Loading::RunsAgain;
            return;
        }

        self.loading = Loading::Runs;
        let (server, of, from) = (self.state.server.clone(), self.of.clone(), self.from.clone());

        cx.spawn(async move |this, cx| {
            let diff = cx.background_spawn(async move { latest(&server, &of, from.as_deref()) }).await;

            this.update(cx, |this, cx| {
                let is_stale = std::mem::replace(&mut this.loading, Loading::No) == Loading::RunsAgain;

                match diff {
                    Ok((None, diff)) => this.show(diff, cx),
                    Ok((Some(run), diff)) => this.become_commits(run, diff, cx),
                    Err(error) => eprintln!("{error:#}"),
                }

                if is_stale {
                    this.load(cx);
                }
            })
        })
        .detach_and_log_err(cx);
    }

    /// What wasn't committed is now: the reader goes on in the same place.
    fn become_commits(&mut self, run: Run, diff: DiffText, cx: &mut Context<Self>) {
        self.leave(cx);
        self.version = None;
        self.of = DiffOf::Commits(run.clone());
        self.load_info(cx);
        self.show(diff, cx);
        cx.emit(Asked::Committed { run });
    }

    fn show(&mut self, diff: DiffText, cx: &mut Context<Self>) {
        if self.version.as_ref() == Some(&diff.version) {
            return;
        }

        self.leave(cx);
        self.version = Some(diff.version);
        self.from = Some(diff.from);
        self.prepared.clear();
        self.asked.clear();

        let is_on_disk = self.is_on_disk();

        let mut items: Vec<_> =
            patch::parse(&diff.patch).into_iter().map(|file| Item::diff(file, &self.of)).collect();

        // Files git doesn't know yet come last in the patch; once committed they are among the others.
        items.sort_by(|a, b| a.path.cmp(&b.path));

        self.view.update(cx, |view, cx| {
            view.show(
                |old| {
                    for item in &mut items {
                        if let Some(old) = old.iter_mut().find(|old| old.path == item.path) {
                            item.follow(old);
                        }

                        if is_on_disk {
                            item.now = LinesNow::Same;
                        }
                    }

                    items
                },
                cx,
            );
        });

        self.load_seen(cx);
    }

    /// Asks something about the diff on screen; the answer doesn't count once another is there.
    fn ask<T: Send + 'static>(
        &self,
        cx: &mut Context<Self>,
        ask: impl FnOnce(&Server, &DiffOf) -> Result<T> + Send + 'static,
        then: impl FnOnce(&mut Self, T, &mut Context<Self>) + 'static,
    ) {
        let (server, of, version) = (self.state.server.clone(), self.of.clone(), self.version.clone());

        cx.spawn(async move |this, cx| {
            let answer = cx.background_spawn(async move { ask(&server, &of) }).await?;

            this.update(cx, |this, cx| {
                if this.version == version {
                    then(this, answer, cx);
                }
            })
        })
        .detach_and_log_err(cx);
    }

    fn change(&self, path: &str, cx: &mut Context<Self>, change: impl FnOnce(&mut Item)) {
        self.view.update(cx, |view, cx| {
            view.change(cx, |items| {
                if let Some(item) = items.iter_mut().find(|item| item.path == path) {
                    change(item);
                }
            });
        });
    }

    fn load_seen(&self, cx: &mut Context<Self>) {
        self.ask(
            cx,
            |server, of| server.diff_lines(of),
            |this, seen, cx| {
                if this.version.as_ref() != Some(&seen.version) {
                    return this.load(cx);
                }

                this.view.update(cx, |view, cx| {
                    view.change(cx, |items| {
                        for item in items {
                            item.seen = seen.files.get(item.path.as_ref()).map(Seen::new);
                        }
                    });
                });
            },
        );
    }

    fn load_on_screen(&mut self, cx: &mut Context<Self>) {
        let on_screen = self.view.read(cx).on_screen().to_vec();
        self.load_files(&on_screen, cx);
    }

    /// Asks for what files on screen lack: their whole texts, their links and where their lines are now.
    fn load_files(&mut self, on_screen: &[usize], cx: &mut Context<Self>) {
        let files: Vec<FileDiff> = on_screen
            .iter()
            .filter_map(|at| self.view.read(cx).items().get(*at)?.diff.as_ref())
            .map(|diff| diff.file.clone())
            .collect();

        for file in files {
            self.load_links(file.path.clone().into(), cx);

            if self.prepared.insert(file.path.clone().into()) {
                self.prepare(file, cx);
            }
        }
    }

    fn prepare(&self, file: FileDiff, cx: &mut Context<Self>) {
        let theme = cx.theme().highlight_theme.clone();
        let path = file.path.clone();

        self.ask(
            cx,
            move |server, of| Ok(prepared(server, of, &file, &theme)),
            move |this, prepared, cx| this.change(&path, cx, |item| item.take(prepared)),
        );
    }

    /// Of the file as it is now, again after it changes.
    fn load_links(&mut self, path: SharedString, cx: &mut Context<Self>) {
        let changes = self.state.versions.read(cx).of(&path);

        if self.asked.insert(path.clone(), changes) == Some(changes) {
            return;
        }

        let is_on_disk = self.is_on_disk();
        let asked = path.clone();

        let is_new =
            move |this: &Self, path: &SharedString| this.asked.get(path).is_some_and(|last| *last == changes);

        self.ask(
            cx,
            move |server, of| {
                let now =
                    if is_on_disk { LinesNow::Same } else { LinesNow::moved(server.diff_then(of, &asked)?) };

                Ok(now)
            },
            move |this, now, cx| {
                if !is_new(this, &path) {
                    return;
                }

                let is_gone = now.is_gone();
                this.change(&path, cx, |item| item.now = now);

                if is_gone {
                    return this.change(&path, cx, |item| item.links.clear());
                }

                let asked = path.clone();

                this.ask(
                    cx,
                    move |server, _| server.links(&asked),
                    move |this, links, cx| {
                        if is_new(this, &path) {
                            this.change(&path, cx, |item| item.set_links(links));
                        }
                    },
                );
            },
        );
    }

    fn read_lines(&self, read: &[LineKey], cx: &App) -> Option<VersionLines> {
        let mut files = HashMap::<String, DiffLines>::new();
        let items = self.view.read(cx).items();

        for line in read {
            let lines = files.entry(items.get(line.item)?.path.to_string()).or_default();
            lines.after.extend(line.after);
            lines.before.extend(line.before);
        }

        Some(VersionLines { version: self.version.clone()?, files })
    }

    /// Tells what was read last of the diff that goes.
    fn leave(&mut self, cx: &mut App) {
        let read = self.view.update(cx, |view, _| view.take_report());

        if let Some(shown) = read.and_then(|read| self.read_lines(&read, cx)) {
            let of = self.of.clone();
            self.state.tell(cx, move |server| server.mark_diff_read(&of, &shown));
        }
    }

    fn mark_file(&self, path: &str, mark: Mark, cx: &mut App) {
        let file = Readable::Diff { of: self.of.clone(), paths: Some(vec![path.to_owned()]) };
        self.state.mark(file, mark, cx);
    }

    fn mark_read(&self, read: &[LineKey], cx: &mut Context<Self>) {
        let Some(shown) = self.read_lines(read, cx) else {
            return;
        };

        let (server, of) = (self.state.server.clone(), self.of.clone());

        cx.spawn(async move |this, cx| {
            let marked = cx.background_spawn(async move { server.mark_diff_read(&of, &shown) }).await;

            if marked.is_err() {
                this.update(cx, |this, cx| this.view.update(cx, |view, _| view.report_again()))?;
            }

            marked
        })
        .detach_and_log_err(cx);
    }
}

/// The diff as it is now. When nothing is left uncommitted, that of the commits it went into.
fn latest(server: &Server, of: &DiffOf, from: Option<&str>) -> Result<(Option<Run>, DiffText)> {
    let diff = server.diff(of)?;

    let made = match from {
        Some(from) if *of == DiffOf::Uncommitted && diff.patch.is_empty() && diff.from != from => {
            server.made_since(from)?
        }
        Some(_) | None => None,
    };

    Ok(match made {
        Some(run) => {
            let diff = server.diff(&DiffOf::Commits(run.clone()))?;
            (Some(run), diff)
        }
        None => (None, diff),
    })
}

/// A hunk may start inside a string or a comment: only with the whole file is that known.
fn prepared(server: &Server, of: &DiffOf, file: &FileDiff, theme: &HighlightTheme) -> Prepared {
    let is_part = matches!(file.kind, Kind::Changed | Kind::RenamedChanged);
    let whole = is_part.then(|| server.diff_file(of, &file.path)).transpose();

    let whole = whole.unwrap_or_else(|error| {
        eprintln!("{error:#}");
        None
    });

    let is_whole = whole.is_some() || !is_part;

    let texts = whole.map_or_else(
        || [lines::plain_lines(&file.before), lines::plain_lines(&file.after)],
        |texts| [lines::plain(&texts.before), lines::plain(&texts.after)],
    );

    let [mut before, mut after] = texts.map(|lines: Lines| lines.to_vec());

    lines::colour(&mut before, &file.old_path, theme);
    lines::colour(&mut after, &file.path, theme);
    lines::compare(file, &mut before, &mut after);

    Prepared { before: before.into(), after: after.into(), is_whole }
}

impl Render for DiffWindow {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        self.view.clone()
    }
}
