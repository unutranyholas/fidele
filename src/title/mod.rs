//! The title bar says what is on screen: the project, the worktree and the branch. A project and a worktree have windows
//! of their own; a branch is only shown, git and the files stay as they are.

mod picker;

use crate::api::Worktree;
use crate::app;
use crate::asked::Asked;
use crate::look;
use crate::state::State;
use gpui_kit::*;
use picker::{Item, Kind, Picker, PickerEvent, Words};
use std::path::Path;

const OTHER_FOLDER: &str = "Open another folder…";

pub struct Title {
    state: State,
    /// The branch shown instead of the one that is checked out.
    chosen: Option<String>,
    project: Entity<Picker>,
    worktree: Entity<Picker>,
    branch: Entity<Picker>,
}

impl EventEmitter<Asked> for Title {}

impl Title {
    pub fn new(state: State, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let project = Words { what: "Project", field: "Project name", empty: "No such project" };
        let worktree = Words { what: "Worktree", field: "Worktree name", empty: "No such worktree" };
        let branch = Words { what: "Branch", field: "Branch name", empty: "No such branch" };

        let [project, worktree, branch] =
            [(project, Kind::Project), (worktree, Kind::Worktree), (branch, Kind::Branch)]
                .map(|(words, kind)| cx.new(|cx| Picker::new(words, kind, window, cx)));

        cx.subscribe(&project, |this, _, event, cx| match event {
            PickerEvent::Opened => this.show_folders(cx),
            PickerEvent::Chosen(key) if key == OTHER_FOLDER => app::choose_folder(cx),
            PickerEvent::Chosen(folder) => app::show_folder(folder.into(), cx),
        })
        .detach();

        cx.subscribe(&worktree, |this, _, event, cx| match event {
            // Nothing tells of worktrees that come and go.
            PickerEvent::Opened => this.state.worktrees.update(cx, |worktrees, cx| worktrees.reload(cx)),
            PickerEvent::Chosen(folder) => app::show_folder(folder.into(), cx),
        })
        .detach();

        cx.subscribe(&branch, |_, _, event, cx| {
            if let PickerEvent::Chosen(name) = event {
                cx.emit(Asked::Branch(name.clone()));
            }
        })
        .detach();

        cx.observe(&state.branches, |this, _, cx| this.show_branches(cx)).detach();
        cx.observe(&state.worktrees, |this, _, cx| this.show_folders(cx)).detach();

        let mut this = Self { state, chosen: None, project, worktree, branch };
        this.show_folders(cx);
        this
    }

    pub fn show(&mut self, chosen: Option<String>, cx: &mut Context<Self>) {
        self.chosen = chosen;
        self.show_branches(cx);
    }

    fn head(&self, cx: &App) -> Option<String> {
        Some(self.state.branches.read(cx).get()?.head.name.clone())
    }

    /// What is checked out comes first, to be easy to go back to.
    fn show_branches(&mut self, cx: &mut Context<Self>) {
        let mut items = Vec::new();

        if let Some(branches) = self.state.branches.read(cx).get() {
            let head = &branches.head.name;
            let others = branches.names.iter().filter(|name| *name != head);

            let item = |name: &String, about: &str| Item {
                key: name.clone(),
                name: name.clone(),
                about: about.into(),
            };

            items.push(item(head, "checked out"));
            items.extend(others.map(|name| item(name, "")));
        }

        let shown = self.chosen.clone().or_else(|| self.head(cx));

        self.branch.update(cx, |branch, cx| branch.show(shown.clone().unwrap_or_default(), shown, items, cx));
    }

    fn show_folders(&mut self, cx: &mut Context<Self>) {
        let here = Path::new(&self.state.server.root()).to_path_buf();
        let worktrees = self.state.worktrees.read(cx).get().cloned().unwrap_or_default();
        let main = worktrees.first().map_or(&*here, |main| &*main.folder);
        let project = name_of(main);

        let projects = app::projects(cx)
            .into_iter()
            .filter(|folder| !worktrees.iter().any(|each| folder.starts_with(&each.folder)));

        let mut items = vec![folder_item(main, project.clone(), short(main))];
        items.extend(projects.map(|folder| folder_item(&folder, name_of(&folder), short(&folder))));
        items.push(Item { key: OTHER_FOLDER.into(), name: OTHER_FOLDER.into(), about: String::new() });
        self.project.update(cx, |picker, cx| picker.show(project, Some(key_of(main)), items, cx));

        let item = |Worktree { folder, branch }: &Worktree| {
            folder_item(folder, name_in(main, folder), branch.clone().unwrap_or_default())
        };

        let items = worktrees.iter().map(item).collect();

        self.worktree
            .update(cx, |picker, cx| picker.show(name_in(main, &here), Some(key_of(&here)), items, cx));

        cx.notify();
    }

    /// A repository with one folder has nothing to choose from.
    fn has_worktrees(&self, cx: &App) -> bool {
        self.state.worktrees.read(cx).get().is_some_and(|worktrees| worktrees.len() > 1)
    }
}

fn key_of(folder: &Path) -> String {
    folder.to_string_lossy().into_owned()
}

fn folder_item(folder: &Path, name: String, about: String) -> Item {
    Item { key: key_of(folder), name, about }
}

fn name_of(folder: &Path) -> String {
    folder.file_name().unwrap_or(folder.as_os_str()).to_string_lossy().into_owned()
}

/// A worktree is often called after its repository; what it adds tells it from the others.
fn name_in(main: &Path, folder: &Path) -> String {
    let (project, name) = (name_of(main), name_of(folder));
    let own = name.strip_prefix(&project).and_then(|rest| rest.strip_prefix(['-', '_', '.', ' ']));
    own.filter(|own| !own.is_empty()).map_or(name.clone(), ToOwned::to_owned)
}

/// With `~` for the reader's own folder.
fn short(folder: &Path) -> String {
    let home = std::env::home_dir();
    let under = home.as_ref().and_then(|home| folder.strip_prefix(home).ok());
    under.map_or_else(|| key_of(folder), |under| format!("~/{}", under.display()))
}

impl Render for Title {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let mut crumbs = look::crumbs().child(self.project.clone()).child(look::crumb_step(cx));

        if self.has_worktrees(cx) {
            crumbs = crumbs.child(self.worktree.clone()).child(look::crumb_step(cx));
        }

        div()
            .relative()
            .flex_none()
            .child(look::title_bar(cx).child(crumbs.child(self.branch.clone())))
            .children(look::grid(cx))
    }
}

#[cfg(test)]
mod tests {
    use super::name_in;
    use std::path::Path;

    #[test]
    fn a_worktree_is_called_by_what_its_name_adds_to_the_project() {
        let name = |folder: &str| name_in(Path::new("/work/website"), Path::new(folder));
        assert_eq!(name("/work/website-new-menu"), "new-menu");
        assert_eq!(name("/trees/menu"), "menu");
        assert_eq!(name("/work/websites"), "websites");
        assert_eq!(name("/work/website-"), "website-");
        assert_eq!(name("/work/website"), "website");
    }
}
