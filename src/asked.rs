//! What the parts of the window ask of the workspace, which alone changes what is on screen.

use crate::api::{DiffOf, Lines, Run};
use crate::screen::{Origin, View};

#[derive(Clone, Debug)]
pub enum Asked {
    Code {
        path: String,
        lines: Option<Lines>,
        origin: Option<Origin>,
    },
    Commit {
        hash: String,
        origin: Origin,
    },
    Uncommitted {
        origin: Origin,
    },
    /// The window's uncommitted changes became these commits, which it shows now.
    Committed {
        run: Run,
    },
    /// A file of a diff, in the window that shows the diff.
    DiffFile {
        of: DiffOf,
        path: String,
    },
    /// A run of commits, in the place of the window it was extended from.
    Extend {
        run: Run,
        origin: Origin,
        /// Not while the list is gone through with the keyboard.
        takes_focus: bool,
    },
    Change {
        path: String,
        branch: Option<String>,
        origin: Origin,
    },
    /// A file found by its name.
    Found {
        path: String,
    },
    /// The thread on these lines, or a new comment on them.
    Comment {
        path: String,
        lines: Lines,
    },
    /// A draft was sent and became this thread.
    Sent {
        thread: String,
    },
    /// The changes and commits of a branch; the one that is checked out stays so.
    Branch(String),
    View(View),
}
