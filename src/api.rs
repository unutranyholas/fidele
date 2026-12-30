//! What is asked and answered.

use crate::screen::Tab;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::PathBuf;

/// First and last line, counted from 1.
pub type Lines = (usize, usize);

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Source {
    pub text: String,
    pub version: String,
}

/// A place in a file; lines count from 1.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct Target {
    pub path: String,
    pub line: usize,
}

/// A name in a file: where it is used it leads to its definition, where it is defined to its usages.
/// Columns count from 0, in UTF-16 units as in JavaScript.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Link {
    Definition { line: usize, from: usize, to: usize, target: Target },
    Usages { line: usize, from: usize, to: usize },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Usage {
    pub path: String,
    pub line: usize,
    /// The top-level declaration the name is used in; absent in code that runs at the top level, like a test.
    pub within: Option<String>,
}

/// Lines with text: read ones and all.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Progress {
    pub seen: usize,
    pub total: usize,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SeenLines {
    pub version: String,
    pub lines: Vec<usize>,
}

/// What can be marked read as a whole.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Readable {
    Files {
        paths: Vec<String>,
    },
    /// All of a diff, or these files of it.
    Diff {
        of: DiffOf,
        paths: Option<Vec<String>>,
    },
    Changes {
        paths: Vec<String>,
        branch: Option<String>,
    },
}

/// Neighbouring commits, the oldest and the newest of them included; both are the same for one commit.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Run {
    pub first: String,
    pub last: String,
}

impl Run {
    pub fn of_one(hash: &str) -> Self {
        Self { first: hash.to_owned(), last: hash.to_owned() }
    }

    pub fn is_one(&self) -> bool {
        self.first == self.last
    }
}

/// What a diff shows: commits, what isn't committed yet, or all a branch did to one file. With no `branch` it is the folder on disk, uncommitted changes too.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum DiffOf {
    Commits(Run),
    Uncommitted,
    Change { path: String, branch: Option<String> },
}

/// Git's patch, three lines of context. `version` names its text: line numbers belong to it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DiffText {
    pub version: String,
    /// The commit it starts from, or git's empty tree.
    pub from: String,
    pub patch: String,
}

/// `after` numbers lines of the new text, `before` those of the old one.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DiffLines {
    pub after: Vec<usize>,
    pub before: Vec<usize>,
}

/// Lines by the file's path after the diff, or before it for a deleted file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VersionLines {
    pub version: String,
    pub files: HashMap<String, DiffLines>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BothTexts {
    pub before: String,
    pub after: String,
}

/// A file of a diff.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DiffFile {
    pub path: String,
    pub edits: Edits,
    pub lines: Progress,
}

/// Lines a diff takes out and puts in, blank ones too.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Edits {
    pub deleted: usize,
    pub added: usize,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Commits {
    /// None when all is committed, and for a branch that isn't checked out.
    pub uncommitted: Option<Progress>,
    /// Newest first.
    pub list: Vec<CommitEntry>,
    /// The branch these commits left; none for that branch itself, which lists its last ones.
    pub base: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CommitEntry {
    pub hash: String,
    pub subject: String,
    /// ISO 8601.
    pub date: String,
    pub seen: usize,
    pub total: usize,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CommitView {
    pub hash: String,
    pub subject: String,
    pub body: String,
    pub author: String,
    pub date: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Change {
    Added,
    Modified,
    Deleted,
}

/// A file that isn't as it was where the branch began.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BranchFile {
    pub path: String,
    pub change: Change,
    pub edits: Edits,
    pub lines: Progress,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HeadKind {
    Branch,
    Detached,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Head {
    pub kind: HeadKind,
    pub name: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Branches {
    pub head: Head,
    /// The one with the latest commit first.
    pub names: Vec<String>,
}

/// One of the folders a repository is checked out in.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Worktree {
    pub folder: PathBuf,
    /// None while a commit is checked out in it.
    pub branch: Option<String>,
}

/// Who the agent signs as; anyone else is a reader who waits for its answer.
pub const AGENT: &str = "Claude";

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Status {
    Open,
    Resolved,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Message {
    pub author: String,
    pub at: String,
    pub text: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Thread {
    pub id: String,
    pub path: String,
    pub lines: Lines,
    /// The lines as they read when the thread started.
    pub snippet: String,
    pub status: Status,
    /// The commented lines are gone from the file.
    pub lost: bool,
    pub messages: Vec<Message>,
}

impl Thread {
    /// It is open, and its last word isn't the agent's.
    pub fn is_unanswered(&self) -> bool {
        self.status == Status::Open && self.messages.last().is_none_or(|last| last.author != AGENT)
    }
}

/// What an agent does about a comment.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Attention {
    /// No agent listens: the comment waits for one.
    Unheard,
    Sent,
    /// An agent has it, and this many in all.
    Taken {
        doing: Option<String>,
        comments: usize,
    },
    /// The agent waits for the reader in its terminal.
    Blocked {
        why: String,
    },
    /// The agent finished or was interrupted, and didn't answer.
    Dropped,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DocEntry {
    pub name: String,
    pub title: String,
}

/// A link of a doc that leads nowhere now, a fact that doesn't hold, or a doc that can't be read at all.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct BrokenLink {
    pub doc: String,
    pub line: usize,
    pub problem: String,
}

/// What an agent asks to see; a branch without a name is the one that is checked out.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum ToShow {
    Code {
        path: String,
        #[serde(skip_serializing_if = "Option::is_none")]
        lines: Option<Lines>,
    },
    Commits(Run),
    /// What a branch did to a file.
    Change {
        path: String,
        branch: Option<String>,
    },
    /// The sidebar with a branch's changes.
    Branch {
        branch: Option<String>,
    },
    /// By its name, in the middle, from a line of its source on.
    Doc {
        name: String,
        #[serde(skip_serializing_if = "Option::is_none")]
        line: Option<usize>,
    },
    /// Of comments, beside its lines.
    Thread {
        id: String,
    },
    /// In the Files tab, with its slash; empty for all files.
    Folder {
        path: String,
    },
    Uncommitted,
    Tab {
        tab: Tab,
    },
}

/// What is told when something changed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Event {
    /// Anything may have changed.
    Hello,
    Files {
        paths: Vec<String>,
    },
    Comments,
    Agents,
    Reading,
    Docs,
    Commits,
    Branches,
    Show(ToShow),
    /// The window comes to the front, with the keyboard.
    Front,
}
