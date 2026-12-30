//! Opens windows, each beside what it was opened from; what is open already comes to the front instead.

use super::Workspace;
use crate::api::{Change, CommitView, DiffOf, DiffText, Lines, Run, Source, Thread, ToShow};
use crate::asked::Asked;
use crate::code::{self, CodeWindow, DiffWindow, Room};
use crate::doc_files::doc_name;
use crate::look::code::char_width;
use crate::look::docs::TARGET_TOP;
use crate::look::{self, code_row, design, ui_line};
use crate::screen::{Area, Content, Host, List, Origin, Panel, PanelId, Tab, View};
use crate::server::Server;
use crate::sidebar::UNCOMMITTED_ROW;
use crate::windows::body::{Body, Making, Shown};
use crate::windows::note_window::{NoteWindow, ThreadStatus};
use crate::windows::placement::{self, Extent, Frame, From};
use crate::windows::threads::Places;
use crate::windows::{MarkRead, placement::thread_height};
use anyhow::{Context as _, Result};
use gpui_kit::*;

/// The texts a window shows, loaded before it opens, for its size depends on them.
enum Loaded {
    Code(Source),
    Diff { commits: Option<(Run, Vec<CommitView>)>, diff: DiffText, room: Room },
    Nothing,
}

impl Loaded {
    fn ask(server: &Server, content: &Content) -> Result<Self> {
        if let Content::Code { path, .. } = content {
            return Ok(Self::Code(server.file(path)?));
        }

        let Some(of) = content.diff() else {
            return Ok(Self::Nothing);
        };

        let commits = match &of {
            DiffOf::Commits(run) => Some((run.clone(), server.commit(run)?)),
            DiffOf::Uncommitted | DiffOf::Change { .. } => None,
        };

        let diff = server.diff(&of)?;
        Ok(Self::Diff { commits, room: code::room(&diff.patch, &of), diff })
    }

    fn fit(&self, from: Option<From>, look: &TextLook, screen: Extent) -> Extent {
        match self {
            Self::Code(Source { text, .. }) => {
                let inside = text.split('\n').count() as f32 * look.row + design().code.padding * 2.;
                placement::fit_code(text, look.letter, inside, screen)
            }
            Self::Diff { commits, diff, room } => {
                let body = commits.as_ref().filter(|(run, _)| run.is_one());
                let body = body.and_then(|(_, commits)| commits.first()).map(|commit| commit.body.as_str());
                let info = body.map_or(0., |body| look::code::commit_height(body, look.line));
                let text = format!("{}\n{}", body.unwrap_or_default(), diff.patch);
                let inside = info + room.apart + room.rows * look.row;
                placement::fit_diff(placement::fit_code(&text, look.letter, inside, screen), from, screen)
            }
            Self::Nothing => Extent { width: 0., height: 0. },
        }
    }
}

/// What the size of a window with text depends on.
struct TextLook {
    /// How wide a letter of code is.
    letter: f32,
    /// How high a row of code is.
    row: f32,
    /// How high a line of anything else is.
    line: f32,
}

impl Workspace {
    /// Does what a part of the window asked for; `asker` is the window it came from.
    pub fn answer(
        &mut self,
        asker: Option<PanelId>,
        asked: &Asked,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match asked.clone() {
            Asked::Code { path, lines, origin } => {
                self.open_code(Content::Code { path, lines }, origin, window, cx);
            }
            Asked::Commit { hash, origin } => {
                self.open_diff(Content::Commits(Run::of_one(&hash)), Some(origin), window, cx);
            }
            Asked::Uncommitted { origin } => {
                self.open_diff(Content::Uncommitted, Some(origin), window, cx);
            }
            Asked::Committed { run } => {
                if let Some(id) = asker {
                    self.committed(id, &run, cx);
                }
            }
            Asked::DiffFile { of, path } => self.show_diff_file(&of, &path, window, cx),
            Asked::Change { path, branch, origin } => {
                self.open_diff(Content::Change { path, branch }, Some(origin), window, cx);
            }
            Asked::Extend { run, origin, takes_focus } => self.extend(run, origin, takes_focus, window, cx),
            Asked::Found { path } => self.open_found(&path, window, cx),
            Asked::Comment { path, lines } => {
                let file = path.trim_start_matches(".reading/docs/");
                let doc = Host::Doc(file.trim_end_matches(".md").to_owned());
                self.open_note(&asker.map_or(doc, Host::Window), &path, lines, window, cx);
            }
            Asked::Sent { thread } => {
                if let Some(draft) = asker {
                    self.promote(draft, thread, window, cx);
                }
            }
            Asked::Branch(name) => self.choose_branch(name, cx),
            Asked::View(view) => self.show_view(view, cx),
        }
    }

    /// Does what an agent asked for; the keyboard stays where it is.
    pub fn show(&mut self, what: ToShow, window: &mut Window, cx: &mut Context<Self>) {
        let view = self.screen.now().view.clone();

        match what {
            ToShow::Code { path, lines } => {
                self.open_code(Content::Code { path, lines }, None, window, cx);
            }
            ToShow::Commits(run) => self.open_diff(Content::Commits(run), None, window, cx),
            ToShow::Change { path, branch } => {
                self.open_diff(Content::Change { path, branch }, None, window, cx);
            }
            ToShow::Uncommitted => self.open_diff(Content::Uncommitted, None, window, cx),
            ToShow::Branch { branch } => self.show_branch(branch, cx),
            ToShow::Doc { name, line } => self.show_doc(name, line, cx),
            ToShow::Thread { id } => self.show_thread(id, window, cx),
            ToShow::Folder { path } => self.show_view(View { tab: Tab::Files, scope: path, ..view }, cx),
            ToShow::Tab { tab } => self.show_view(View { tab, ..view }, cx),
        }
    }

    fn open_code(
        &mut self,
        content: Content,
        origin: Option<Origin>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let start = |content: &Content| match content {
            Content::Code { path, lines } => Some((path.clone(), lines.map(|(from, _)| from))),
            Content::Commits(_)
            | Content::Uncommitted
            | Content::Change { .. }
            | Content::Thread { .. }
            | Content::Draft { .. } => None,
        };

        // A name leads to another window each time, a row or a link of a doc to the same one.
        let same = self.screen.now().panels.iter().find(|panel| {
            matches!(origin, Some(Origin::Mark { .. }))
                && panel.origin == origin
                && start(&panel.content) == start(&content)
        });

        if let Some(id) = same.map(|panel| panel.id) {
            return self.bring_to_front(id, true, window, cx);
        }

        // One an agent opened must not take the keyboard from what is being typed.
        let takes_focus = origin.is_some();

        self.load(content, window, cx, move |this, content, loaded, window, cx| {
            this.open(content, loaded, origin, takes_focus, window, cx);
        });
    }

    fn open_diff(
        &mut self,
        content: Content,
        origin: Option<Origin>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let takes_focus = origin.is_some();

        if let Some(same) = self.screen.now().showing(&content) {
            return self.bring_to_front(same, takes_focus, window, cx);
        }

        self.load(content, window, cx, move |this, content, loaded, window, cx| {
            match this.screen.now().showing(&content) {
                Some(same) => this.bring_to_front(same, takes_focus, window, cx),
                None => this.open(content, loaded, origin, takes_focus, window, cx),
            }
        });
    }

    /// A window with uncommitted changes shows the commits they went into.
    fn committed(&mut self, id: PanelId, run: &Run, cx: &mut Context<Self>) {
        self.screen.change_always(id, |panel| {
            panel.content = Content::Commits(run.clone());
            panel.origin = Some(Origin::Mark { area: Area::Side(List::Commits), key: run.last.clone() });
        });

        if self.screen.now().view.listed == Some(DiffOf::Uncommitted) {
            self.screen.change(|layout| layout.view.listed = Some(DiffOf::Commits(run.clone())));
        }

        let actions = self.actions(&Content::Commits(run.clone()), cx);

        if let Some(shown) = self.shown.get_mut(&id) {
            shown.actions = actions;
        }

        self.load_commits(run.clone(), cx);
        self.changed(cx);
    }

    /// Scrolls the window with a diff to one of its files; a window that was closed opens again.
    fn show_diff_file(&mut self, of: &DiffOf, path: &str, window: &mut Window, cx: &mut Context<Self>) {
        let shows = |panel: &&Panel| panel.content.diff().as_ref() == Some(of);

        let Some(id) = self.screen.now().panels.iter().rfind(shows).map(|panel| panel.id) else {
            let path = path.to_owned();

            let key = match of {
                DiffOf::Commits(run) => &run.last,
                DiffOf::Uncommitted | DiffOf::Change { .. } => UNCOMMITTED_ROW,
            };

            let origin = Origin::Mark { area: Area::Side(List::Commits), key: key.to_owned() };

            return self.load(of.clone().into(), window, cx, move |this, content, loaded, window, cx| {
                let of = content.diff();
                this.open(content, loaded, Some(origin), true, window, cx);

                if let Some(of) = of {
                    this.show_diff_file(&of, &path, window, cx);
                }
            });
        };

        self.screen.change(|layout| {
            layout.bring_to_front(id);

            if let Some(panel) = layout.find_mut(id) {
                panel.file = Some(path.to_owned());
            }
        });

        self.changed(cx);
        self.focus_front(window, cx);

        if let Some(Shown { body: Body::Diff(diff), .. }) = self.shown.get(&id) {
            diff.update(cx, |diff, cx| diff.show_file(path, cx));
        }
    }

    /// A file found by its name: its window, if there is one, or a new one, as if opened from the sidebar.
    fn open_found(&mut self, path: &str, window: &mut Window, cx: &mut Context<Self>) {
        let is_open =
            |panel: &&Panel| matches!(&panel.content, Content::Code { path: open, .. } if open == path);

        let open = self.screen.now().panels.iter().rfind(is_open).map(|panel| panel.id);

        let list = match self.screen.now().view.tab {
            Tab::Changes => List::Changes,
            Tab::Files | Tab::Commits | Tab::Docs => List::Files,
        };

        if let Some(open) = open {
            self.bring_to_front(open, true, window, cx);
        } else {
            let origin = Origin::Mark { area: Area::Side(list), key: path.to_owned() };
            let content = Content::Code { path: path.to_owned(), lines: None };
            self.open_code(content, Some(origin), window, cx);
        }

        self.sidebar.read(cx).reveal(list, path, cx);
    }

    /// Shows a run of commits in the place of the window it was extended from, unless that one has comments open.
    fn extend(
        &mut self,
        run: Run,
        origin: Origin,
        takes_focus: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.load(Content::Commits(run), window, cx, move |this, content, loaded, window, cx| {
            if let Some(same) = this.screen.now().showing(&content) {
                return this.bring_to_front(same, takes_focus, window, cx);
            }

            let Loaded::Diff { commits: Some((_, commits)), .. } = &loaded else {
                return;
            };

            let extended = this.screen.now().front_shown().filter(|front| {
                let Content::Commits(run) = &front.content else {
                    return false;
                };

                let shown = this.commits_of(run).unwrap_or_default();
                let is_part = shown.iter().any(|shown| commits.iter().any(|each| each.hash == shown.hash));

                is_part && this.screen.now().notes_of(&Host::Window(front.id)).next().is_none()
            });

            match extended.map(|front| (front.id, front.frame)) {
                Some((id, frame)) => {
                    this.put(Some(id), (content, Some(origin), frame), loaded, window, cx);

                    if takes_focus {
                        this.focus_front(window, cx);
                    }
                }
                None => this.open(content, loaded, Some(origin), takes_focus, window, cx),
            }
        });
    }

    /// Puts the next file or commit of the sidebar's list in a window's place, or the previous one with `by` -1.
    pub fn turn(&mut self, id: PanelId, by: isize, window: &mut Window, cx: &mut Context<Self>) {
        let view = &self.screen.now().view;

        let Some(panel) = self.screen.now().find(id) else {
            return;
        };

        let in_branch = |path: &str| self.state.branch_file(path, cx).is_some();

        let (list, key) = match &panel.content {
            Content::Uncommitted => (List::Commits, UNCOMMITTED_ROW),
            Content::Commits(run) => {
                (List::Commits, if by > 0 { run.first.as_str() } else { run.last.as_str() })
            }
            // The Changes tab lists another branch's files.
            Content::Change { branch, .. } if *branch != view.branch => return,
            Content::Change { path, .. } => (List::Changes, path.as_str()),
            Content::Code { path, .. } if view.tab == Tab::Changes && in_branch(path) => {
                (List::Changes, path.as_str())
            }
            Content::Code { path, .. } => (List::Files, path.as_str()),
            Content::Thread { .. } | Content::Draft { .. } => return,
        };

        let (frame, sidebar) = (panel.frame, self.sidebar.read(cx));

        let Some(all) = sidebar.all(list, cx) else {
            self.turning = Some((id, by));
            let tab = if list == List::Commits { Tab::Commits } else { Tab::Changes };
            return self.state.reload_tab(tab, cx);
        };

        let Some(at) = all.iter().position(|each| each == key) else {
            return;
        };

        let shows = |each: &&String| sidebar.shows(list, each, cx);
        let next = if by > 0 { all[at + 1..].iter().find(shows) } else { all[..at].iter().rev().find(shows) };

        let Some(next) = next.cloned() else {
            return;
        };

        let content = match list {
            List::Commits if next == UNCOMMITTED_ROW => Content::Uncommitted,
            List::Commits => Content::Commits(Run::of_one(&next)),
            List::Changes | List::DiffFiles => self.content_in_branch(&next, cx),
            List::Files => Content::Code { path: next.clone(), lines: None },
        };

        let origin = Origin::Mark { area: Area::Side(list), key: next.clone() };

        self.load(content, window, cx, move |this, content, loaded, window, cx| {
            // It may be closed or turned by now.
            if this.screen.now().find(id).is_some() {
                this.put(Some(id), (content, Some(origin), frame), loaded, window, cx);
                this.focus_front(window, cx);
                let sidebar = this.sidebar.read(cx);
                sidebar.reveal(list, &next, cx);
                sidebar.reveal(List::Files, &next, cx);
            }
        });
    }

    pub fn turn_when_loaded(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some((id, by)) = self.turning.take() {
            self.turn(id, by, window, cx);
        }

        cx.notify();
    }

    /// A file the checked out branch added opens as code, any other as what the branch did to it.
    fn content_in_branch(&self, path: &str, cx: &App) -> Content {
        let branch = self.screen.now().view.branch.clone();
        let is_added = self.state.branch_file(path, cx).is_some_and(|file| file.change == Change::Added);

        if branch.is_none() && is_added {
            Content::Code { path: path.to_owned(), lines: None }
        } else {
            Content::Change { path: path.to_owned(), branch }
        }
    }

    fn open_note(
        &mut self,
        parent: &Host,
        path: &str,
        lines: Lines,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        // Lines of code dragged over are commented anew; a block of a doc is one place, however many lines it has.
        let is_one_place = lines.0 == lines.1 || matches!(parent, Host::Doc(_));
        let thread = is_one_place.then(|| self.state.thread_on(path, lines, cx)).flatten();

        let (lines, height) = thread.as_ref().map_or((lines, design().note.draft), |thread| {
            (thread.lines, thread_height(thread.messages.len()))
        });

        let content = match thread {
            Some(thread) => Content::Thread { parent: parent.clone(), thread: thread.id },
            None => Content::Draft { parent: parent.clone(), path: path.to_owned(), lines },
        };

        if let Some(same) = self.screen.now().showing(&content) {
            return self.bring_to_front(same, true, window, cx);
        }

        let old = self.screen.now().notes_of(parent).find(|note| {
            matches!(content, Content::Draft { .. }) && matches!(note.content, Content::Draft { .. })
        });

        let old = old.map(|draft| draft.id);
        let places = self.places.borrow();
        let top = places.lines(parent, path, lines).map(|lines| lines.y);
        drop(places);
        self.put_note(parent, content, (top, height), old, window, cx);
        self.focus_front(window, cx);
    }

    fn put_note(
        &mut self,
        parent: &Host,
        content: Content,
        (top, height): (Option<f32>, f32),
        old: Option<PanelId>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let around = match parent {
            Host::Window(id) => self.screen.now().find(*id).map(|panel| panel.frame),
            doc @ Host::Doc(_) => self.places.borrow().body(doc),
        };

        let notes = self.screen.now().notes_of(parent).filter(|note| Some(note.id) != old);
        let notes: Vec<_> = notes.map(|note| note.frame).collect();
        let frame = placement::note(around, top, height, &notes, self.screen_size());

        self.put(old, (content, None, frame), Loaded::Nothing, window, cx);
    }

    fn show_doc(&mut self, name: String, line: Option<usize>, cx: &mut Context<Self>) {
        let view = self.screen.now().view.clone();
        self.show_view(View { doc: Some(name.clone()), ..view }, cx);

        if let Some(line) = line {
            self.docs.update(cx, |docs, cx| docs.scroll_to(name, line, cx));
        }
    }

    fn show_thread(&self, id: String, window: &Window, cx: &mut Context<Self>) {
        let server = self.state.server.clone();

        cx.spawn_in(window, async move |this, cx| {
            let found = cx.background_spawn(async move {
                let threads = server.comments()?;

                let thread =
                    threads.into_iter().find(|thread| thread.id == id).context("The thread is gone")?;

                let is_on_doc = doc_name(&thread.path).is_some();
                let source = if is_on_doc { None } else { Some(server.file(&thread.path)?) };
                anyhow::Ok((thread, source))
            });

            let (thread, source) = found.await?;
            this.update_in(cx, |this, window, cx| this.open_thread(thread, source, window, cx))
        })
        .detach_and_log_err(cx);
    }

    /// With the doc or the code it is about. A window that doesn't have its lines in sight stays where it is.
    fn open_thread(
        &mut self,
        thread: Thread,
        source: Option<Source>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Thread { id, path, lines, messages, .. } = thread;
        let doc = doc_name(&path).map(ToOwned::to_owned);

        if let Some(name) = &doc {
            self.show_doc(name.clone(), Some(lines.0), cx);
        }

        let open = self
            .screen
            .now()
            .panels
            .iter()
            .find(|panel| matches!(&panel.content, Content::Thread { thread, .. } if *thread == id));

        if let Some((note, parent)) = open.map(|panel| (panel.id, panel.content.parent().cloned())) {
            if let Some(Host::Window(parent)) = parent {
                self.bring_to_front(parent, false, window, cx);
            }

            return self.bring_to_front(note, false, window, cx);
        }

        let (parent, top) = if let Some(name) = doc {
            let host = Host::Doc(name);
            let top = self.places.borrow().body(&host).map(|body| body.y + f32::from(TARGET_TOP));
            (host, top)
        } else if let Some((id, top)) = self.in_sight(&path, lines) {
            self.bring_to_front(id, false, window, cx);
            (Host::Window(id), Some(top))
        } else if let Some(source) = source {
            let code = Content::Code { path, lines: Some(lines) };
            self.open(code, Loaded::Code(source), None, false, window, cx);

            let Some((id, frame)) = self.screen.now().front().map(|front| (front.id, front.frame)) else {
                return;
            };

            let top = match self.shown.get(&id) {
                Some(Shown { body: Body::Code(code), .. }) => {
                    Some(frame.y + design().title.height + code.read(cx).line_top(lines.0, cx))
                }
                _ => None,
            };

            (Host::Window(id), top)
        } else {
            return;
        };

        let content = Content::Thread { parent: parent.clone(), thread: id };
        self.put_note(&parent, content, (top, thread_height(messages.len())), None, window, cx);
    }

    /// The front window of code that shows these lines, and where they are.
    fn in_sight(&self, path: &str, lines: Lines) -> Option<(PanelId, f32)> {
        let places = self.places.borrow();

        self.screen.now().panels.iter().rev().find_map(|panel| {
            let has_file = matches!(&panel.content, Content::Code { path: open, .. } if open == path);
            let lines = has_file.then(|| places.lines(&Host::Window(panel.id), path, lines)).flatten()?;
            Some((panel.id, lines.y))
        })
    }

    /// A draft that was sent becomes its thread, in the same place, grown to a thread's size.
    fn promote(&mut self, draft: PanelId, thread: String, window: &mut Window, cx: &mut Context<Self>) {
        let Some(shown) = self.shown.get(&draft) else {
            return;
        };

        let has_focus = shown.body.focus_handle(cx).contains_focused(window, cx);
        self.state.comments.update(cx, |comments, cx| comments.reload(cx));

        self.screen.change(|layout| {
            if let Some(panel) = layout.find_mut(draft)
                && let Content::Draft { parent, .. } = &panel.content
            {
                panel.content = Content::Thread { parent: parent.clone(), thread };
                panel.frame.height = panel.frame.height.max(thread_height(1));
            }
        });

        self.show_window(draft, Loaded::Nothing, window, cx);
        self.changed(cx);

        if has_focus && let Some(shown) = self.shown.get(&draft) {
            shown.body.focus(window, cx);
        }
    }

    fn load(
        &self,
        content: Content,
        window: &Window,
        cx: &mut Context<Self>,
        then: impl FnOnce(&mut Self, Content, Loaded, &mut Window, &mut Context<Self>) + 'static,
    ) {
        let server = self.state.server.clone();

        cx.spawn_in(window, async move |this, cx| {
            let asked = content.clone();
            let loaded = cx.background_spawn(async move { Loaded::ask(&server, &asked) }).await;

            this.update_in(cx, |this, window, cx| match loaded {
                Ok(loaded) => then(this, content, loaded, window, cx),
                Err(error) => eprintln!("{content:?} can't be shown: {error:#}"),
            })
        })
        .detach_and_log_err(cx);
    }

    fn open(
        &mut self,
        content: Content,
        loaded: Loaded,
        origin: Option<Origin>,
        takes_focus: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let screen = self.screen_size();
        let from = origin.as_ref().and_then(|origin| self.from(origin, cx));
        let line = ui_line().into();
        let look = TextLook { letter: char_width(window, cx), row: code_row(), line };
        let size = loaded.fit(from, &look, screen);
        let frame = placement::opening(size, from, self.screen.now().panels.len(), screen);
        self.put(None, (content, origin, frame), loaded, window, cx);

        if takes_focus {
            self.focus_front(window, cx);
        }
    }

    fn from(&self, origin: &Origin, cx: &App) -> Option<From> {
        let places: &Places = &self.places;

        match origin {
            Origin::Mark { area, key } => {
                let origin = Origin::Mark { area: *area, key: self.row_in(*area, key.clone(), cx) };
                let place = places.borrow().start(&origin)?;
                Some(From { place, around: place })
            }
            Origin::Name { panel, .. } => {
                let around = self.screen.now().find(*panel)?.frame;
                let place = places.borrow().start(origin)?;
                Some(From { place, around })
            }
        }
    }

    /// Adds a window in front, in the place of another or not.
    fn put(
        &mut self,
        instead: Option<PanelId>,
        (content, origin, frame): (Content, Option<Origin>, Frame),
        loaded: Loaded,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let id = self.screen.new_id();

        self.screen.change(|layout| {
            if let Some(instead) = instead {
                layout.close(instead);
            }

            layout.add(Panel { id, content, origin, file: None, frame, top: None });
        });

        self.show_window(id, loaded, window, cx);
        self.changed(cx);
    }

    /// Windows that were on screen when the program last ran load their texts themselves.
    pub fn show_missing(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let missing = self.screen.now().panels.iter().map(|panel| panel.id);
        let missing: Vec<_> = missing.filter(|id| !self.shown.contains_key(id)).collect();

        for id in missing {
            if let Some(Content::Commits(run)) = self.screen.now().find(id).map(|panel| panel.content.clone())
            {
                self.load_commits(run, cx);
            }

            self.show_window(id, Loaded::Nothing, window, cx);
        }
    }

    fn load_commits(&self, run: Run, cx: &mut Context<Self>) {
        let server = self.state.server.clone();

        cx.spawn(async move |this, cx| {
            let asked = run.clone();
            let commits = cx.background_spawn(async move { server.commit(&asked) }).await?;

            this.update(cx, |this, cx| {
                this.commits.insert(run, commits);
                cx.notify();
            })
        })
        .detach_and_log_err(cx);
    }

    fn show_window(&mut self, id: PanelId, loaded: Loaded, window: &mut Window, cx: &mut Context<Self>) {
        let Some(panel) = self.screen.now().find(id).cloned() else {
            return;
        };

        let (source, diff) = match loaded {
            Loaded::Code(source) => (Some(source), None),
            Loaded::Diff { commits, diff, .. } => {
                self.commits.extend(commits);
                (None, Some(diff))
            }
            Loaded::Nothing => (None, None),
        };

        let making = Making { id, places: self.places.clone() };
        let state = self.state.clone();

        let body = match &panel.content {
            Content::Code { path, lines } => {
                let height = panel.frame.height - design().title.height;
                let target = code::Shown { lines: *lines, top: panel.top, height };
                let code = cx.new(|cx| CodeWindow::new(making, path, source, target, state, window, cx));
                Self::hear(id, &code, window, cx);
                Body::Code(code)
            }
            content @ (Content::Commits(_) | Content::Uncommitted | Content::Change { .. }) => {
                let Some(of) = content.diff() else {
                    return;
                };

                let view = cx.new(|cx| DiffWindow::new(making, of, diff, state, window, cx));
                Self::hear(id, &view, window, cx);
                Body::Diff(view)
            }
            content @ (Content::Thread { .. } | Content::Draft { .. }) => {
                let note = cx.new(|cx| NoteWindow::new(content.clone(), state, window, cx));
                Self::hear(id, &note, window, cx);
                Body::Note(note)
            }
        };

        let actions = self.actions(&panel.content, cx);
        self.shown.insert(id, Shown { body, actions });
    }

    /// The buttons in a window's title.
    fn actions(&self, content: &Content, cx: &mut App) -> Option<AnyView> {
        let state = self.state.clone();

        match (content, content.readable()) {
            (_, Some(what)) => Some(cx.new(|cx| MarkRead::new(what, state, cx)).into()),
            (Content::Thread { thread, .. }, _) => {
                Some(cx.new(|cx| ThreadStatus::new(thread.clone(), state, cx)).into())
            }
            _ => None,
        }
    }

    fn hear<T: EventEmitter<Asked>>(id: PanelId, view: &Entity<T>, window: &Window, cx: &mut Context<Self>) {
        cx.subscribe_in(view, window, move |this, _, asked, window, cx| {
            this.answer(Some(id), asked, window, cx);
        })
        .detach();
    }
}
