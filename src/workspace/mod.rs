//! Joins the sidebar, the docs and the windows over them, and is the only one to change what is on screen.

mod keys;
mod opening;

use crate::api::{CommitView, Event, Run};
use crate::docs::DocsPage;
use crate::look;
use crate::quick_open::QuickOpen;
use crate::screen::{Area, Content, Host, Layout, Origin, PanelId, Screen, Tab, View};
use crate::sidebar::Sidebar;
use crate::state::State;
use crate::title::Title;
use crate::windows::Drag;
use crate::windows::body::Shown;
use crate::windows::placement::Extent;
use crate::windows::threads::Places;
use futures::StreamExt as _;
use gpui_kit::component::resizable::{ResizableState, h_resizable, resizable_panel};
use gpui_kit::component::{ActiveTheme as _, v_flex};
use gpui_kit::*;
use std::collections::HashMap;

pub use keys::{Back, Close, Forward, Next, OWN_LETTERS, Previous, init, shortcut};

/// What was on screen, kept under this name.
pub const LAYOUT: &str = "layout";
const SIDEBAR: &str = "sidebar";

pub struct Workspace {
    pub state: State,
    pub screen: Screen,
    /// Of every window on screen, and of those Back and Forward can bring.
    pub shown: HashMap<PanelId, Shown>,
    pub drag: Option<Drag>,
    pub places: Places,
    /// Commits that windows show, newest first.
    commits: HashMap<Run, Vec<CommitView>>,
    /// Waits for the list it goes through to load.
    turning: Option<(PanelId, isize)>,
    title: Entity<Title>,
    sidebar: Entity<Sidebar>,
    docs: Entity<DocsPage>,
    quick_open: Entity<QuickOpen>,
    split: Entity<ResizableState>,
    focus: FocusHandle,
}

impl Workspace {
    /// `landing` is shown when nothing is remembered.
    pub fn new(state: State, landing: View, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let places = Places::default();
        let sidebar = cx.new(|cx| Sidebar::new(&state, &places, cx));
        let title = cx.new(|cx| Title::new(state.clone(), window, cx));

        cx.subscribe_in(&title, window, |this, _, asked, window, cx| this.answer(None, asked, window, cx))
            .detach();

        let docs = cx.new(|cx| DocsPage::new(state.clone(), places.clone(), window, cx));

        cx.subscribe_in(&sidebar, window, |this, _, asked, window, cx| {
            this.answer(None, asked, window, cx);
        })
        .detach();

        cx.subscribe_in(&docs, window, |this, _, asked, window, cx| this.answer(None, asked, window, cx))
            .detach();

        let quick_open = cx.new(|cx| QuickOpen::new(state.clone(), window, cx));

        cx.subscribe_in(&quick_open, window, |this, _, asked, window, cx| {
            this.answer(None, asked, window, cx);
        })
        .detach();

        cx.observe(&state.comments, |_, _, cx| cx.notify()).detach();
        cx.observe_in(&state.branches, window, |this, _, _, cx| this.branches_changed(cx)).detach();

        cx.observe_in(&state.branch, window, |this, _, window, cx| this.turn_when_loaded(window, cx))
            .detach();

        cx.observe_in(&state.commits, window, |this, _, window, cx| this.turn_when_loaded(window, cx))
            .detach();

        cx.on_app_quit(|this, cx| {
            this.remember(cx);
            async {}
        })
        .detach();

        let focus = cx.focus_handle();
        focus.focus(window, cx);
        // Keys would go nowhere once what had the keyboard is gone from the screen.
        cx.on_focus_lost(window, |this, window, cx| this.focus.focus(window, cx)).detach();

        let layout: Layout =
            state.kept.get(LAYOUT).unwrap_or_else(|| Layout { view: landing, ..Layout::default() });

        let view = layout.view.clone();

        let mut this = Self {
            state,
            screen: Screen::new(layout),
            shown: HashMap::new(),
            drag: None,
            places,
            commits: HashMap::new(),
            turning: None,
            title,
            sidebar,
            docs,
            quick_open,
            split: cx.new(|_| ResizableState::default()),
            focus,
        };

        this.state.choose_branch(view.branch, view.tab, cx);
        this.show_missing(window, cx);
        this.changed(cx);
        this.listen(window, cx);
        this
    }

    fn listen(&self, window: &Window, cx: &mut Context<Self>) {
        let mut events = self.state.server.events();

        cx.spawn_in(window, async move |this, cx| {
            while let Some(event) = events.next().await {
                let told = this.update_in(cx, |this, window, cx| {
                    this.state.take(&event, this.screen.now().view.tab, cx);

                    if let Event::Show(what) = event {
                        this.show(what, window, cx);
                    } else if event == Event::Front {
                        window.activate_window();
                    }
                });

                if told.is_err() {
                    return;
                }
            }
        })
        .detach();
    }

    pub fn commits_of(&self, run: &Run) -> Option<&[CommitView]> {
        self.commits.get(run).map(Vec::as_slice)
    }

    /// The row that stands for something in the sidebar now: its own, or its folded folder's.
    pub fn row_in(&self, area: Area, key: String, cx: &App) -> String {
        match area {
            Area::Side(list) => self.sidebar.read(cx).row_of(list, &key, cx),
            Area::Page => key,
        }
    }

    /// A chosen branch that is gone or gets checked out is let go of.
    fn branches_changed(&mut self, cx: &mut Context<Self>) {
        let Some(branches) = self.state.branches.read(cx).get() else {
            return;
        };

        let is_kept =
            |name: &String| *name != branches.head.name && branches.names.iter().any(|each| each == name);

        if self.screen.now().view.branch.as_ref().is_some_and(|name| !is_kept(name)) {
            self.show_view(View { branch: None, listed: None, ..self.screen.now().view.clone() }, cx);
        }
    }

    /// Its changes; those of what is checked out without a name.
    fn show_branch(&mut self, branch: Option<String>, cx: &mut Context<Self>) {
        self.show_view(
            View { tab: Tab::Changes, branch, listed: None, ..self.screen.now().view.clone() },
            cx,
        );
    }

    /// The tabs about the folder on disk would show nothing of it.
    fn choose_branch(&mut self, name: String, cx: &mut Context<Self>) {
        let is_head = self.state.branches.read(cx).get().is_some_and(|branches| branches.head.name == name);
        let view = self.screen.now().view.clone();

        let tab = match view.tab {
            Tab::Commits => Tab::Commits,
            Tab::Files | Tab::Changes | Tab::Docs => Tab::Changes,
        };

        self.show_view(View { tab, branch: (!is_head).then_some(name), listed: None, ..view }, cx);
    }

    pub fn show_view(&mut self, view: View, cx: &mut Context<Self>) {
        let was = self.screen.now().view.clone();
        self.screen.change(|layout| layout.view = view);
        self.view_changed(&was, cx);
        self.changed(cx);
    }

    fn view_changed(&self, was: &View, cx: &mut Context<Self>) {
        let is = self.screen.now().view.clone();

        if is.branch != was.branch {
            self.state.choose_branch(is.branch, is.tab, cx);
        } else if is.tab != was.tab {
            self.state.reload_tab(is.tab, cx);
        }
    }

    /// Brings the rest in step with what is on screen.
    pub fn changed(&mut self, cx: &mut Context<Self>) {
        let screen = &self.screen;
        self.shown.retain(|id, _| screen.is_remembered(*id));

        let layout = screen.now().clone();
        let front = layout.front_shown().map(|panel| panel.content.clone());
        let mut rows = std::collections::HashSet::new();
        let mut marks = std::collections::HashSet::new();

        for panel in &layout.panels {
            match layout.origin_of(panel) {
                Some(Origin::Mark { area: Area::Page, key }) => _ = marks.insert(key),
                Some(Origin::Mark { area, key }) => _ = rows.insert((area, key)),
                Some(Origin::Name { .. }) | None => {}
            }
        }

        let path = front.as_ref().and_then(Content::path).map(str::to_owned);
        self.quick_open.update(cx, |quick_open, _| quick_open.show_front(path));

        self.title.update(cx, |title, cx| title.show(layout.view.branch.clone(), cx));

        self.sidebar.update(cx, |sidebar, cx| sidebar.show(layout.view.clone(), front.as_ref(), &rows, cx));

        self.docs.update(cx, |docs, cx| docs.show(layout.view, marks, cx));
        self.remember(cx);
        cx.notify();
    }

    pub fn remember(&self, cx: &App) {
        let mut layout = self.screen.now().clone();

        for panel in &mut layout.panels {
            panel.top = self.shown.get(&panel.id).and_then(|shown| shown.body.top(cx));
        }

        self.state.kept.set(LAYOUT, &layout);
    }

    /// Gives the front window the keyboard.
    pub fn focus_front(&self, window: &mut Window, cx: &mut Context<Self>) {
        match self.screen.now().front().and_then(|front| self.shown.get(&front.id)) {
            Some(shown) => shown.body.focus(window, cx),
            None => self.focus.focus(window, cx),
        }
    }

    pub fn bring_to_front(
        &mut self,
        id: PanelId,
        takes_focus: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.screen.now().front().map(|front| front.id) != Some(id) {
            self.screen.change(|layout| layout.bring_to_front(id));
            self.changed(cx);
        }

        if takes_focus {
            self.focus_front(window, cx);
        }
    }

    pub fn close(&mut self, id: PanelId, window: &mut Window, cx: &mut Context<Self>) {
        self.screen.change(|layout| layout.close(id));
        self.changed(cx);
        self.focus_front(window, cx);
    }

    /// Of a window and its notes, which close with it, the one with a comment typed but not sent.
    fn unsent_in(&self, id: PanelId, cx: &App) -> Option<PanelId> {
        let host = Host::Window(id);
        let mut all = std::iter::once(id).chain(self.screen.now().notes_of(&host).map(|panel| panel.id));

        all.find(|id| self.shown.get(id).is_some_and(|shown| shown.body.has_unsent(cx)))
    }

    fn step(&mut self, step: fn(&mut Screen) -> bool, window: &mut Window, cx: &mut Context<Self>) {
        let was = self.screen.now().view.clone();

        if step(&mut self.screen) {
            self.view_changed(&was, cx);
            self.changed(cx);
            self.focus_front(window, cx);
        }
    }
}

impl Render for Workspace {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let Size { width, height } = window.viewport_size();
        self.places.borrow_mut().screen = Extent { width: width.into(), height: height.into() };

        let panels = &self.screen.now().panels;
        let windows: Vec<_> = panels.iter().filter_map(|panel| self.window(panel, cx)).collect();
        let follow_drag = self.follow_drag(cx);
        let kept = self.state.kept.clone();
        let width = kept.get::<f32>(SIDEBAR).map_or(px(look::design().sidebar.width), px);
        let most = window.viewport_size().width * look::design().sidebar.widest_part;
        let theme = cx.theme();

        v_flex()
            .size_full()
            .key_context(keys::CONTEXT)
            .track_focus(&self.focus)
            .on_action(cx.listener(|this, _: &Close, window, cx| this.close_front(window, cx)))
            .on_action(cx.listener(|this, _: &Next, window, cx| this.turn_front(1, window, cx)))
            .on_action(cx.listener(|this, _: &Previous, window, cx| this.turn_front(-1, window, cx)))
            .on_action(cx.listener(|this, _: &keys::MarkRead, _, cx| this.mark_front_read(cx)))
            .on_action(cx.listener(|this, _: &keys::UndoMark, _, cx| this.state.undo_mark(cx)))
            .on_action(cx.listener(|this, _: &keys::OpenFile, window, cx| {
                this.quick_open.update(cx, |quick_open, cx| quick_open.open(window, cx));
            }))
            .on_action(cx.listener(|this, _: &Back, window, cx| this.step(Screen::back, window, cx)))
            .on_action(cx.listener(|this, _: &Forward, window, cx| this.step(Screen::forward, window, cx)))
            .bg(theme.background)
            .text_color(theme.foreground)
            .child(
                div()
                    .relative()
                    .flex_1()
                    .min_h_0()
                    .child(
                        v_flex().size_full().child(self.title.clone()).child(
                            look::rest().child(
                                h_resizable("split")
                                    .with_state(&self.split)
                                    .on_resize(move |split, _, cx| {
                                        if let Some(width) = split.read(cx).sizes().first() {
                                            kept.set(SIDEBAR, &f32::from(*width));
                                        }
                                    })
                                    .child(
                                        resizable_panel()
                                            .size(width)
                                            .size_range(px(look::design().sidebar.narrowest)..most)
                                            .child(self.sidebar.clone()),
                                    )
                                    .child(
                                        resizable_panel().child(
                                            div()
                                                .relative()
                                                .size_full()
                                                .child(self.docs.clone())
                                                .children(look::grid(cx)),
                                        ),
                                    ),
                            ),
                        ),
                    )
                    .children(windows)
                    .children(follow_drag),
            )
            .child(self.quick_open.clone())
    }
}
