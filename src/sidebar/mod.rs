//! The files, what the branch changed, its commits and the docs, a tab for each.

mod commit_list;
mod cursor;
mod doc_list;
mod file_tree;
mod files;
mod folds;
mod row_menu;
mod runs;
mod typing;

use crate::asked::Asked;
use crate::look;
use crate::screen::{Area, Content, List, Tab, View};
use crate::state::{Kept, State};
use crate::windows::placement::Frame;
use crate::windows::threads::Places;
use commit_list::CommitList;
pub use commit_list::{UNCOMMITTED, UNCOMMITTED_ROW};
use doc_list::DocList;
use file_tree::{FileTree, FocusFolder, Source};
use gpui_kit::component::resizable::{ResizableState, resizable_panel, v_resizable};
use gpui_kit::component::{ElementExt as _, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use std::cell::Cell;
use std::collections::HashSet;
use std::rc::Rc;

const TABS: [(Tab, &str); 4] =
    [(Tab::Files, "Files"), (Tab::Changes, "Changes"), (Tab::Commits, "Commits"), (Tab::Docs, "Docs")];

/// How high the commits may be, kept under this name.
const COMMITS: &str = "commits";

pub struct Sidebar {
    view: View,
    changes: Entity<FileTree>,
    files: Entity<FileTree>,
    commits: Entity<CommitList>,
    docs: Entity<DocList>,
    diff_files: Entity<FileTree>,
    split: Entity<ResizableState>,
    /// How high the commits are without a drag, which `split` was made for.
    commits_height: Pixels,
    kept: Kept,
    places: Places,
}

impl EventEmitter<Asked> for Sidebar {}

impl Sidebar {
    pub fn new(state: &State, places: &Places, cx: &mut Context<Self>) -> Self {
        let tree = |source, cx: &mut Context<Self>| {
            let tree = cx.new(|cx| FileTree::new(source, state.clone(), places.clone(), cx));
            cx.subscribe(&tree, |_, _, asked: &Asked, cx| cx.emit(asked.clone())).detach();

            cx.subscribe(&tree, |this, _, FocusFolder(folder), cx| {
                let scope = format!("{folder}/");
                cx.emit(Asked::View(View { tab: Tab::Files, scope, ..this.view.clone() }));
            })
            .detach();

            tree
        };

        let changes = tree(Source::Changes { branch: None }, cx);
        let files = tree(Source::Files { under: String::new() }, cx);
        let diff_files = tree(Source::Diff(None), cx);
        let commits = cx.new(|cx| CommitList::new(state.clone(), places.clone(), cx));
        cx.observe(&state.commits, |_, _, cx| cx.notify()).detach();
        cx.subscribe(&commits, |_, _, asked: &Asked, cx| cx.emit(asked.clone())).detach();

        let docs = cx.new(|cx| DocList::new(state.clone(), cx));
        cx.subscribe(&docs, |_, _, asked: &Asked, cx| cx.emit(asked.clone())).detach();

        Self {
            view: View::default(),
            changes,
            files,
            commits,
            docs,
            diff_files,
            split: cx.new(|_| ResizableState::default()),
            commits_height: Pixels::ZERO,
            kept: state.kept.clone(),
            places: places.clone(),
        }
    }

    fn tree(&self, list: List) -> Option<&Entity<FileTree>> {
        match list {
            List::Files => Some(&self.files),
            List::Changes => Some(&self.changes),
            List::DiffFiles => Some(&self.diff_files),
            List::Commits => None,
        }
    }

    /// What a list has from top to bottom, files in folded folders too; none until it is loaded.
    pub fn all(&self, list: List, cx: &App) -> Option<Vec<String>> {
        self.tree(list).map_or_else(|| self.commits.read(cx).all(cx), |tree| tree.read(cx).all())
    }

    /// Whether a list shows it, or leaves it out for how much of it was read.
    pub fn shows(&self, list: List, key: &str, cx: &App) -> bool {
        self.tree(list).is_none_or(|tree| tree.read(cx).shows(key))
    }

    /// The row that stands for a file or a commit: its own, or that of the outermost folded folder it is in.
    pub fn row_of(&self, list: List, key: &str, cx: &App) -> String {
        self.tree(list).map_or_else(|| key.to_owned(), |tree| tree.read(cx).row_of(key))
    }

    pub fn reveal(&self, list: List, key: &str, cx: &App) {
        match self.tree(list) {
            Some(tree) => tree.read(cx).reveal(key),
            None => self.commits.read(cx).reveal(key, cx),
        }
    }

    /// The lists on screen.
    fn lists(&self, cx: &App) -> &'static [List] {
        match self.view.tab {
            Tab::Files => &[List::Files],
            Tab::Changes => &[List::Changes],
            Tab::Commits if self.commits.read(cx).diff(cx).is_some() => &[List::Commits, List::DiffFiles],
            Tab::Commits => &[List::Commits],
            Tab::Docs => &[],
        }
    }

    /// The view, what the front window shows, and which files and commits have windows opened from here.
    pub fn show(
        &mut self,
        view: View,
        front: Option<&Content>,
        origins: &HashSet<(Area, String)>,
        cx: &mut Context<Self>,
    ) {
        let opened_from = |area: Area| -> HashSet<String> {
            origins.iter().filter(|(from, _)| *from == area).map(|(_, key)| key.clone()).collect()
        };

        let path = front.and_then(Content::path).map(str::to_owned);

        self.changes.update(cx, |tree, cx| {
            let source = Source::Changes { branch: view.branch.clone() };
            tree.show(source, path.clone(), opened_from(Area::Side(List::Changes)), cx);
        });

        self.files.update(cx, |tree, cx| {
            tree.show(
                Source::Files { under: view.scope.clone() },
                path,
                opened_from(Area::Side(List::Files)),
                cx,
            );
        });

        self.commits
            .update(cx, |commits, cx| commits.show(view.clone(), opened_from(Area::Side(List::Commits)), cx));

        self.diff_files.update(cx, |tree, cx| {
            tree.show(Source::Diff(view.listed.clone()), None, opened_from(Area::Side(List::DiffFiles)), cx);
        });

        self.docs.update(cx, |docs, cx| docs.show(view.clone(), cx));
        self.view = view;
        cx.notify();
    }

    fn choose_folder(&self, scope: String, cx: &mut Context<Self>) {
        if scope != self.view.scope {
            cx.emit(Asked::View(View { scope, ..self.view.clone() }));
        }
    }

    fn choose_tab(&self, tab: Tab, cx: &mut Context<Self>) {
        if tab != self.view.tab {
            cx.emit(Asked::View(View { tab, ..self.view.clone() }));
        }
    }

    /// The keyboard goes to another tab and shows it at once.
    fn on_tabs_key(&mut self, event: &KeyDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        let at = TABS.iter().position(|(tab, _)| *tab == self.view.tab).unwrap_or_default();

        let to = match event.keystroke.key.as_str() {
            "right" => (at + 1) % TABS.len(),
            "left" => (at + TABS.len() - 1) % TABS.len(),
            "home" => 0,
            "end" => TABS.len() - 1,
            _ => return,
        };

        if !event.keystroke.modifiers.modified() {
            self.choose_tab(TABS[to].0, cx);
        }
    }

    fn tabs(&self, cx: &Context<Self>) -> impl IntoElement + use<> {
        let shown = Rc::new(Cell::new(Bounds::default()));

        let tabs = TABS.map(|(tab, name)| {
            let is_shown = tab == self.view.tab;
            let place = shown.clone();

            look::tab(base::Tab::new(name), name, is_shown, cx)
                .when(is_shown, |this| this.on_prepaint(move |bounds, _, _| place.set(bounds)))
                .selected(is_shown)
                .accessibility_label(name)
                .on_click(cx.listener(move |this, _, _, cx| this.choose_tab(tab, cx)))
        });

        look::tabs_line(cx)
            .capture_key_down(cx.listener(Self::on_tabs_key))
            .child(look::tabs(base::Tabs::new("tabs")).children(tabs))
            .child(look::tab_strip(shown, cx))
    }

    /// The commits are as high as all of them need, or as the reader made them, and the files take the rest.
    fn commits_and_files(&mut self, count: usize, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let kept = self.kept.clone();
        let most = kept.get::<f32>(COMMITS).map_or(px(look::design().sidebar.commits), px);
        let all = look::rows_height(count);
        let height = all.min(most);

        if height != self.commits_height {
            self.commits_height = height;
            self.split = cx.new(|_| ResizableState::default());
        }

        v_resizable("commits-and-files")
            .with_state(&self.split)
            .on_resize(move |split, _, cx| {
                if let Some(height) = split.read(cx).sizes().first() {
                    kept.set(COMMITS, &f32::from(*height));
                }
            })
            .child(
                resizable_panel()
                    .size(height)
                    .size_range(px(look::design().sidebar.fewest_commits).min(all)..all)
                    .child(self.commits.clone()),
            )
            .child(resizable_panel().child(
                v_flex().relative().size_full().child(self.diff_files.clone()).children(look::grid(cx)),
            ))
    }

    /// The way to the folder that the Files tab shows alone; none while it shows all of them.
    fn folder_path(&self, cx: &Context<Self>) -> Option<impl IntoElement + use<>> {
        let scope = &self.view.scope;
        let steps = files::steps(scope);
        let (_, over) = steps.split_last()?;

        let crumb = |scope: &str, crumb: base::Button| {
            let scope = scope.to_owned();
            crumb.on_click(cx.listener(move |this, _, _, cx| this.choose_folder(scope.clone(), cx)))
        };

        let root = crumb("", look::root_crumb("root", cx).accessibility_label("All files"));

        let steps = steps.iter().enumerate().map(|(at, (name, scope))| {
            if at == over.len() {
                look::last_crumb(*name).into_any_element()
            } else {
                let button = look::path_crumb((*scope).to_owned(), *name, cx).accessibility_label(*name);
                look::path_step(crumb(scope, button), cx).into_any_element()
            }
        });

        Some(
            look::path_crumbs()
                .id("folder")
                .role(Role::Navigation)
                .aria_label("Folder")
                .aria_value(scope.clone())
                .child(look::path_step(root, cx))
                .children(steps)
                .test_support(),
        )
    }
}

impl Render for Sidebar {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        // Rows of the other lists are nowhere: no thread starts at them.
        let shown = self.lists(cx);

        for list in [List::Files, List::Commits, List::Changes, List::DiffFiles] {
            if !shown.contains(&list) {
                self.places.borrow_mut().begin_area(Area::Side(list), Frame::default());
            }
        }

        let is_split = shown.contains(&List::DiffFiles);

        let shown = match self.view.tab {
            Tab::Files => look::rest().children(self.folder_path(cx)).child(self.files.clone()),
            Tab::Changes => look::rest().child(self.changes.clone()),
            Tab::Commits => match self.commits.read(cx).count(cx) {
                Some(count) if self.commits.read(cx).diff(cx).is_some() => {
                    look::rest().child(self.commits_and_files(count, cx))
                }
                Some(_) | None => look::rest().child(self.commits.clone()),
            },
            Tab::Docs => look::rest().child(self.docs.clone()),
        };

        // The files under the commits have a grid of their own.
        let grid = look::grid(cx).map(|grid| {
            if is_split { grid.bottom_auto().h(look::over_files(self.commits_height)) } else { grid }
        });

        look::sidebar(cx)
            .relative()
            .id("sidebar")
            .role(Role::Complementary)
            .aria_label("Sidebar")
            .child(self.tabs(cx))
            .child(shown)
            .children(grid)
            .test_support()
    }
}
