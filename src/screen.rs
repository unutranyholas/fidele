//! What is on screen, and the steps Back and Forward go through.

use crate::api::{DiffOf, Lines, Readable, Run};
use crate::windows::placement::Frame;
use serde::{Deserialize, Serialize};

/// A step holds the views of its windows.
const MOST_STEPS: usize = 50;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct PanelId(pub usize);

/// What has lines that comments can be on: a window of code or a doc, by its name.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Host {
    Window(PanelId),
    Doc(String),
}

/// What a window shows.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Content {
    Code {
        path: String,
        lines: Option<Lines>,
    },
    Commits(Run),
    /// What isn't committed yet.
    Uncommitted,
    /// What a branch did to a file; without a name, the one that is checked out.
    Change {
        path: String,
        branch: Option<String>,
    },
    Thread {
        parent: Host,
        thread: String,
    },
    Draft {
        parent: Host,
        path: String,
        lines: Lines,
    },
}

impl Content {
    pub fn path(&self) -> Option<&str> {
        match self {
            Self::Code { path, .. } | Self::Change { path, .. } => Some(path),
            Self::Commits(_) | Self::Uncommitted | Self::Thread { .. } | Self::Draft { .. } => None,
        }
    }

    /// A note belongs to a window or a doc and closes with it.
    pub fn parent(&self) -> Option<&Host> {
        match self {
            Self::Thread { parent, .. } | Self::Draft { parent, .. } => Some(parent),
            Self::Code { .. } | Self::Commits(_) | Self::Uncommitted | Self::Change { .. } => None,
        }
    }

    pub fn is_note(&self) -> bool {
        self.parent().is_some()
    }

    pub fn diff(&self) -> Option<DiffOf> {
        match self {
            Self::Commits(run) => Some(DiffOf::Commits(run.clone())),
            Self::Uncommitted => Some(DiffOf::Uncommitted),
            Self::Change { path, branch } => {
                Some(DiffOf::Change { path: path.clone(), branch: branch.clone() })
            }
            Self::Code { .. } | Self::Thread { .. } | Self::Draft { .. } => None,
        }
    }

    pub fn readable(&self) -> Option<Readable> {
        match self {
            Self::Code { path, .. } => Some(Readable::Files { paths: vec![path.clone()] }),
            Self::Commits(run) => Some(Readable::Diff { of: DiffOf::Commits(run.clone()), paths: None }),
            Self::Uncommitted => Some(Readable::Diff { of: DiffOf::Uncommitted, paths: None }),
            Self::Change { path, branch } => {
                Some(Readable::Changes { paths: vec![path.clone()], branch: branch.clone() })
            }
            Self::Thread { .. } | Self::Draft { .. } => None,
        }
    }
}

impl From<DiffOf> for Content {
    fn from(of: DiffOf) -> Self {
        match of {
            DiffOf::Commits(run) => Self::Commits(run),
            DiffOf::Uncommitted => Self::Uncommitted,
            DiffOf::Change { path, branch } => Self::Change { path, branch },
        }
    }
}

/// A list in the sidebar.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum List {
    Files,
    Commits,
    /// The files that all changes of the branch are in.
    Changes,
    /// The files of the chosen commits.
    DiffFiles,
}

/// The part of the window that something was opened from.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Area {
    Side(List),
    /// A doc in the middle.
    Page,
}

/// Where a window was opened from.
#[derive(Clone, Debug, PartialEq)]
pub enum Origin {
    /// Something with a place of its own in an area: a row by its file or commit, a link of a doc by its number.
    Mark { area: Area, key: String },
    /// A name in another window's code: its line, and its left edge from the code's and its width.
    Name { panel: PanelId, path: String, line: usize, left: f32, width: f32 },
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Panel {
    pub id: PanelId,
    pub content: Content,
    #[serde(skip)]
    pub origin: Option<Origin>,
    /// The file of its diff that was last chosen in the sidebar.
    #[serde(skip)]
    pub file: Option<String>,
    pub frame: Frame,
    /// The first line on screen, once it was scrolled.
    pub top: Option<usize>,
}

/// The sidebar's tabs.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Tab {
    Files,
    #[default]
    #[serde(alias = "Branch")]
    Changes,
    Commits,
    Docs,
}

/// What shows around the windows.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct View {
    pub tab: Tab,
    /// The branch the sidebar shows instead of the one that is checked out.
    pub branch: Option<String>,
    /// The commits whose files the Commits tab lists.
    pub listed: Option<DiffOf>,
    /// The folder the Files tab shows, with its slash; empty for all.
    pub scope: String,
    /// None for the first one.
    pub doc: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Layout {
    pub view: View,
    /// Back to front.
    pub panels: Vec<Panel>,
}

impl Layout {
    pub fn front(&self) -> Option<&Panel> {
        self.panels.last()
    }

    /// The front window that isn't a comment.
    pub fn front_shown(&self) -> Option<&Panel> {
        self.panels.iter().rfind(|panel| !panel.content.is_note())
    }

    /// Where a window's thread starts: at the file chosen in the sidebar, while the files there are the window's.
    pub fn origin_of(&self, panel: &Panel) -> Option<Origin> {
        let is_listed = self.view.listed.is_some() && self.view.listed == panel.content.diff();

        match &panel.file {
            Some(file) if is_listed => {
                Some(Origin::Mark { area: Area::Side(List::DiffFiles), key: file.clone() })
            }
            Some(_) | None => panel.origin.clone(),
        }
    }

    pub fn find(&self, id: PanelId) -> Option<&Panel> {
        self.panels.iter().find(|panel| panel.id == id)
    }

    pub fn find_mut(&mut self, id: PanelId) -> Option<&mut Panel> {
        self.panels.iter_mut().find(|panel| panel.id == id)
    }

    /// The window that shows the same.
    pub fn showing(&self, content: &Content) -> Option<PanelId> {
        self.panels.iter().find(|panel| panel.content == *content).map(|panel| panel.id)
    }

    pub fn notes_of<'a>(&'a self, host: &'a Host) -> impl Iterator<Item = &'a Panel> {
        self.panels.iter().filter(move |panel| panel.content.parent() == Some(host))
    }

    /// Puts a window in front. The sidebar lists the files of commits that come to the front.
    pub fn add(&mut self, panel: Panel) {
        if matches!(panel.content, Content::Commits(_) | Content::Uncommitted) {
            self.view.listed = panel.content.diff();
        }

        self.panels.push(panel);
    }

    pub fn bring_to_front(&mut self, id: PanelId) {
        if let Some(at) = self.panels.iter().position(|panel| panel.id == id) {
            let panel = self.panels.remove(at);
            self.add(panel);
        }
    }

    /// With its notes.
    pub fn close(&mut self, id: PanelId) {
        let host = Host::Window(id);
        self.panels.retain(|panel| panel.id != id && panel.content.parent() != Some(&host));
    }
}

/// A new step when something opens or the view changes; the rest rewrites the current one, as does going back to the
/// branch that is checked out: a step to one that is gone would lead there again.
fn is_step(before: &Layout, after: &Layout) -> bool {
    let (was, is) = (&before.view, &after.view);

    after.panels.len() > before.panels.len()
        || is.doc != was.doc
        || is.scope != was.scope
        || (is.branch.is_some() && is.branch != was.branch)
}

pub struct Screen {
    steps: Vec<Layout>,
    at: usize,
    ids: usize,
}

impl Screen {
    pub fn new(layout: Layout) -> Self {
        let ids = layout.panels.iter().map(|panel| panel.id.0).max().unwrap_or_default();
        Self { steps: vec![layout], at: 0, ids }
    }

    pub fn now(&self) -> &Layout {
        &self.steps[self.at]
    }

    pub fn new_id(&mut self) -> PanelId {
        self.ids += 1;
        PanelId(self.ids)
    }

    /// Changes made together are one step at most.
    pub fn change(&mut self, change: impl FnOnce(&mut Layout)) {
        let mut next = self.now().clone();
        change(&mut next);

        if !is_step(self.now(), &next) {
            self.steps[self.at] = next;
            return;
        }

        self.steps.truncate(self.at + 1);
        self.steps.push(next);

        if self.steps.len() > MOST_STEPS {
            self.steps.remove(0);
        }

        self.at = self.steps.len() - 1;
    }

    /// Changes a window in every step: Back and Forward show it as it is now.
    pub fn change_always(&mut self, id: PanelId, change: impl Fn(&mut Panel)) {
        self.steps.iter_mut().filter_map(|layout| layout.find_mut(id)).for_each(change);
    }

    /// Whether some step has this window, so that Back or Forward can bring it.
    pub fn is_remembered(&self, id: PanelId) -> bool {
        self.steps.iter().any(|layout| layout.find(id).is_some())
    }

    /// Whether there was a step to go to.
    pub fn back(&mut self) -> bool {
        let can = self.at > 0;
        self.at -= usize::from(can);
        can
    }

    pub fn forward(&mut self) -> bool {
        let can = self.at + 1 < self.steps.len();
        self.at += usize::from(can);
        can
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const HERE: Frame = Frame { x: 300., y: 40., width: 500., height: 400. };

    fn code(path: &str) -> Content {
        Content::Code { path: path.to_owned(), lines: None }
    }

    fn add(screen: &mut Screen, content: Content) -> PanelId {
        let id = screen.new_id();

        screen.change(|now| {
            now.add(Panel { id, content, origin: None, file: None, frame: HERE, top: None });
        });

        id
    }

    fn empty() -> Screen {
        Screen::new(Layout::default())
    }

    fn shown(screen: &Screen) -> Vec<usize> {
        screen.now().panels.iter().map(|panel| panel.id.0).collect()
    }

    #[test]
    fn back_and_forward_go_through_what_was_opened() {
        let mut screen = empty();
        add(&mut screen, code("a"));
        add(&mut screen, code("b"));

        assert!(screen.back());
        assert_eq!(shown(&screen), [1]);
        assert!(screen.forward());
        assert_eq!(shown(&screen), [1, 2]);
        assert!(!screen.forward());
    }

    #[test]
    fn a_thread_starts_at_the_chosen_file_while_the_files_listed_are_its_windows() {
        let mut screen = empty();
        let commit = Origin::Mark { area: Area::Side(List::Commits), key: "1".to_owned() };
        let file = Origin::Mark { area: Area::Side(List::DiffFiles), key: "a".to_owned() };
        let first = add(&mut screen, Content::Commits(Run::of_one("1")));

        screen.change(|now| {
            if let Some(panel) = now.find_mut(first) {
                panel.origin = Some(commit.clone());
                panel.file = Some("a".to_owned());
            }
        });

        let origin =
            |screen: &Screen| screen.now().find(first).and_then(|panel| screen.now().origin_of(panel));

        add(&mut screen, code("followed from it"));
        assert_eq!(origin(&screen), Some(file.clone()));
        screen.change(|now| now.view.listed = None);
        assert_eq!(origin(&screen), Some(commit.clone()));
        screen.change(|now| now.bring_to_front(first));
        assert_eq!(origin(&screen), Some(file));
        add(&mut screen, Content::Commits(Run::of_one("2")));
        assert_eq!(origin(&screen), Some(commit));
    }

    #[test]
    fn a_new_window_ends_the_way_forward() {
        let mut screen = empty();
        add(&mut screen, code("a"));
        screen.back();
        add(&mut screen, code("b"));

        assert!(!screen.forward());
        assert_eq!(shown(&screen), [2]);
    }

    #[test]
    fn closing_moving_and_bringing_to_the_front_are_no_steps() {
        let mut screen = empty();
        let a = add(&mut screen, code("a"));
        let b = add(&mut screen, code("b"));
        screen.change(|now| now.bring_to_front(a));
        assert_eq!(shown(&screen), [2, 1]);
        screen.change(|now| now.close(b));

        assert_eq!(shown(&screen), [1]);
        assert!(!screen.is_remembered(b));
        assert!(screen.is_remembered(a));
        screen.back();
        assert_eq!(shown(&screen), [1]);
    }

    #[test]
    fn a_window_in_anothers_place_is_no_step() {
        let mut screen = empty();
        let a = add(&mut screen, code("a"));
        let id = screen.new_id();

        screen.change(|now| {
            now.close(a);

            now.panels.push(Panel {
                id,
                content: code("b"),
                origin: None,
                file: None,
                frame: HERE,
                top: None,
            });
        });

        screen.back();

        assert!(shown(&screen).is_empty());
    }

    #[test]
    fn the_shown_branch_is_a_step_and_the_way_back_to_what_is_checked_out_is_not() {
        let mut screen = empty();
        screen.change(|now| now.view.tab = Tab::Files);
        assert!(!screen.back());
        screen.change(|now| now.view.branch = Some("other".into()));
        screen.change(|now| now.view.branch = None);

        assert!(screen.back());
        assert_eq!(screen.now().view, View { tab: Tab::Files, ..View::default() });
    }

    #[test]
    fn notes_close_with_their_window_and_are_not_what_is_shown() {
        let mut screen = empty();
        let a = add(&mut screen, code("a"));
        let b = add(&mut screen, code("b"));
        add(&mut screen, Content::Thread { parent: Host::Window(a), thread: "t".into() });

        assert_eq!(screen.now().front_shown().map(|panel| panel.id), Some(b));
        screen.change(|now| now.close(a));
        assert_eq!(shown(&screen), [2]);
    }

    #[test]
    fn a_layout_is_read_back_and_new_windows_get_new_ids() -> serde_json::Result<()> {
        let mut screen = empty();
        let a = add(&mut screen, code("a"));
        add(&mut screen, Content::Draft { parent: Host::Window(a), path: "a".into(), lines: (1, 2) });
        let text = serde_json::to_string(screen.now())?;
        let mut again = Screen::new(serde_json::from_str(&text)?);

        assert_eq!(again.now(), screen.now());
        assert_eq!(again.new_id(), PanelId(3));
        Ok(())
    }
}
