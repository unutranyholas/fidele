//! What is asked again after each thing the server tells.

use super::State;
use crate::api::{DiffOf, Event};
use crate::screen::Tab;
use gpui_kit::App;

impl State {
    /// `tab` is the sidebar's: one that isn't shown loads when it is.
    pub fn take(&self, event: &Event, tab: Tab, cx: &mut App) {
        match event {
            Event::Files { paths } => {
                self.versions.update(cx, |versions, cx| versions.files_changed(paths.clone(), cx));
                self.files.update(cx, |files, cx| files.reload(cx));
                self.docs.update(cx, |docs, cx| docs.reload(cx));
                self.comments.update(cx, |comments, cx| comments.reload(cx));
            }
            Event::Comments => {
                self.comments.update(cx, |comments, cx| comments.reload(cx));
                self.attention.update(cx, |attention, cx| attention.reload(cx));
            }
            Event::Agents => self.attention.update(cx, |attention, cx| attention.reload(cx)),
            Event::Reading => {
                self.marks.update(cx, |_, cx| cx.notify());
                self.reading.update(cx, |reading, cx| reading.reload(cx));
                self.reload_tab(tab, cx);
            }
            Event::Docs => {
                self.versions.update(cx, |_, cx| cx.notify());
                self.docs.update(cx, |docs, cx| docs.reload(cx));
            }
            Event::Commits | Event::Branches => {
                self.marks.update(cx, |_, cx| cx.notify());
                self.worktrees.update(cx, |worktrees, cx| worktrees.reload(cx));
                self.branches.update(cx, |branches, cx| branches.reload(cx));
                self.reload_tab(tab, cx);
            }
            Event::Hello => {
                self.marks.update(cx, |_, cx| cx.notify());
                self.files.update(cx, |files, cx| files.reload(cx));
                self.docs.update(cx, |docs, cx| docs.reload(cx));
                self.comments.update(cx, |comments, cx| comments.reload(cx));
                self.attention.update(cx, |attention, cx| attention.reload(cx));
                self.reading.update(cx, |reading, cx| reading.reload(cx));
                self.worktrees.update(cx, |worktrees, cx| worktrees.reload(cx));
                self.branches.update(cx, |branches, cx| branches.reload(cx));
                self.reload_tab(tab, cx);
            }
            Event::Show(_) | Event::Front => {}
        }
    }

    /// The tabs that count changes.
    pub fn reload_tab(&self, tab: Tab, cx: &mut App) {
        match tab {
            Tab::Changes => self.branch.update(cx, |branch, cx| branch.reload(cx)),
            Tab::Commits => {
                self.commits.update(cx, |commits, cx| commits.reload(cx));
                self.diff_files.update(cx, |files, cx| files.reload(cx));
            }
            Tab::Files | Tab::Docs => {}
        }
    }

    /// Shows the changes and commits of another branch, or with no name of the one that is checked out.
    pub fn choose_branch(&self, name: Option<String>, tab: Tab, cx: &mut App) {
        let (server, branch) = (self.server.clone(), name.clone());
        self.branch.update(cx, |live, cx| live.set(move || server.branch(branch.as_deref()), cx));
        let server = self.server.clone();
        self.commits.update(cx, |live, cx| live.set(move || server.commits(name.as_deref()), cx));
        self.reload_tab(tab, cx);
    }

    /// Lists the files of another diff.
    pub fn choose_diff(&self, of: Option<DiffOf>, cx: &mut App) {
        let server = self.server.clone();

        self.diff_files.update(cx, |live, cx| {
            live.set(move || of.as_ref().map_or_else(|| Ok(Vec::new()), |of| server.diff_files(of)), cx);
            live.reload(cx);
        });
    }
}
