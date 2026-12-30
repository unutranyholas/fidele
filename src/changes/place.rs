use crate::checkout::{Checkout, slashed};
use anyhow::Result;
use std::path::{Path, PathBuf};

/// What a changed path is to the checkout.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Place {
    /// Of a file or a folder, from the checkout's root.
    Code(String),
    Comments,
    Docs,
    /// The folder of comments, of docs or of both: Linux doesn't tell of files that came along with a new folder.
    Notes,
    /// The log of what is checked out: it changes with every commit, amend and step of a rebase.
    Commits,
    /// Every branch has a log of its own, also when it is checked out in another worktree.
    Branches,
}

pub struct Places {
    root: PathBuf,
    head_log: PathBuf,
    branch_logs: PathBuf,
}

impl Places {
    pub fn of(checkout: &Checkout) -> Result<Self> {
        let in_git = |path| checkout.hash(&["rev-parse", "--path-format=absolute", "--git-path", path]);

        Ok(Self {
            root: checkout.root().to_owned(),
            head_log: in_git("logs/HEAD")?.into(),
            branch_logs: in_git("logs/refs/heads")?.into(),
        })
    }

    /// The folders of git that lie outside the checkout, as they do for a worktree; with whether what is under their
    /// folders counts too.
    pub fn outside(&self) -> impl Iterator<Item = (&Path, bool)> {
        let logs = self.head_log.parent().map(|folder| (folder, false));
        let folders = logs.into_iter().chain([(self.branch_logs.as_path(), true)]);
        folders.filter(|(folder, _)| !folder.starts_with(&self.root) && folder.exists())
    }

    /// None for what nobody looks at.
    pub fn at(&self, path: &Path) -> Option<Place> {
        if path == self.head_log {
            return Some(Place::Commits);
        }

        if path.starts_with(&self.branch_logs) {
            return Some(Place::Branches);
        }

        let path = slashed(path.strip_prefix(&self.root).ok()?)?;

        if matches!(path.as_str(), ".reading" | ".reading/comments" | ".reading/docs") {
            return Some(Place::Notes);
        }

        if let Some(note) = path.strip_prefix(".reading/") {
            return match note.split_once('/') {
                Some(("comments", file)) if file.strip_suffix(".md").is_some() => Some(Place::Comments),
                Some(("docs", _)) => Some(Place::Docs),
                _ => None,
            };
        }

        // An install or a commit writes thousands of files there.
        let is_noise = path.is_empty() || path.split('/').any(|name| matches!(name, ".git" | "node_modules"));
        (!is_noise).then_some(Place::Code(path))
    }
}
