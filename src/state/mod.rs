//! What the server knows, as the window last heard it. Each source tells those who observe it when it changes.

mod events;
mod kept;
mod live;

pub use kept::Kept;
pub use live::Live;

use crate::api::*;
use crate::reading::marks::Mark;
use crate::server::Server;
use gpui_kit::{App, AppContext as _, Context, Entity, EventEmitter};
use std::collections::HashMap;

#[derive(Clone)]
pub struct State {
    pub server: Server,
    pub kept: Kept,
    /// Every file of the checkout.
    pub files: Entity<Live<Vec<String>>>,
    pub versions: Entity<Versions>,
    /// By file, of those in the chosen folder.
    pub reading: Entity<Live<HashMap<String, Progress>>>,
    pub by_hand: Entity<ByHand>,
    pub marks: Entity<Marks>,
    pub comments: Entity<Live<Vec<Thread>>>,
    pub attention: Entity<Live<HashMap<String, Attention>>>,
    pub worktrees: Entity<Live<Vec<Worktree>>>,
    pub branches: Entity<Live<Branches>>,
    /// The files the chosen branch changed.
    pub branch: Entity<Live<Vec<BranchFile>>>,
    /// Of the chosen branch.
    pub commits: Entity<Live<Commits>>,
    /// Of the front one of the windows with commits.
    pub diff_files: Entity<Live<Vec<DiffFile>>>,
    pub docs: Entity<Live<Vec<DocEntry>>>,
}

/// Goes up for a file when it changes: its text is read again.
#[derive(Default)]
pub struct Versions {
    files: HashMap<String, usize>,
}

impl Versions {
    pub fn of(&self, path: &str) -> usize {
        self.files.get(path).copied().unwrap_or_default()
    }

    pub fn files_changed(&mut self, paths: Vec<String>, cx: &mut Context<Self>) {
        for path in paths {
            *self.files.entry(path).or_default() += 1;
        }

        cx.notify();
    }
}

/// Tells when the reader marks something as a whole, or takes that back: windows show it at once.
pub struct ByHand;

impl EventEmitter<Mark> for ByHand {}

/// Notifies when lines were read or a branch moved. The counts of files don't tell: a deleted line isn't in them.
pub struct Marks;

impl State {
    pub fn new(server: Server, kept: Kept, cx: &mut App) -> Self {
        let live = Asking { server: &server };

        Self {
            files: live.about(Server::files, cx),
            versions: cx.new(|_| Versions::default()),
            reading: live.about(Server::reading, cx),
            by_hand: cx.new(|_| ByHand),
            marks: cx.new(|_| Marks),
            comments: live.about(Server::comments, cx),
            attention: live.about(Server::attention, cx),
            worktrees: live.about(Server::worktrees, cx),
            branches: live.about(Server::branches, cx),
            branch: live.about(|server| server.branch(None), cx),
            commits: live.about(|server| server.commits(None), cx),
            diff_files: live.about(|_| Ok(Vec::new()), cx),
            docs: live.about(Server::docs, cx),
            server,
            kept,
        }
    }

    /// Asks something of the server without waiting for the answer.
    pub fn tell(&self, cx: &App, what: impl FnOnce(&Server) -> anyhow::Result<()> + Send + 'static) {
        let server = self.server.clone();

        cx.background_spawn(async move {
            if let Err(error) = what(&server) {
                eprintln!("{error:#}");
            }
        })
        .detach();
    }

    pub fn mark(&self, what: Readable, mark: Mark, cx: &mut App) {
        self.by_hand.update(cx, |_, cx| cx.emit(mark));

        self.tell(cx, move |server| match mark {
            Mark::Read => server.mark_all_read(&what),
            Mark::Unread => server.mark_all_unread(&what),
        });
    }

    pub fn undo_mark(&self, cx: &mut App) {
        self.by_hand.update(cx, |_, cx| cx.emit(Mark::Unread));
        self.tell(cx, Server::undo_mark);
    }

    pub fn thread(&self, id: &str, cx: &App) -> Option<Thread> {
        self.comments.read(cx).get()?.iter().find(|thread| thread.id == id).cloned()
    }

    /// The thread on these lines of a file, an open one first; a reply opens a resolved one again.
    pub fn thread_on(&self, path: &str, (from, to): Lines, cx: &App) -> Option<Thread> {
        let threads = self.comments.read(cx).get()?.iter();

        let on_lines = |thread: &&Thread| {
            thread.path == path && !thread.lost && thread.lines.0 <= to && from <= thread.lines.1
        };

        threads.filter(on_lines).min_by_key(|thread| thread.status != Status::Open).cloned()
    }

    pub fn branch_file(&self, path: &str, cx: &App) -> Option<BranchFile> {
        self.branch.read(cx).get()?.iter().find(|file| file.path == path).cloned()
    }
}

/// Whether an agent drives this window: what is on its screen nobody has read. Tests set `FIDELE_READS`.
pub fn is_driven() -> bool {
    cfg!(feature = "driver") && std::env::var_os("FIDELE_READS").is_none()
}

struct Asking<'a> {
    server: &'a Server,
}

impl Asking<'_> {
    fn about<T: PartialEq + Send + 'static>(
        &self,
        ask: impl Fn(&Server) -> anyhow::Result<T> + Send + Sync + 'static,
        cx: &mut App,
    ) -> Entity<Live<T>> {
        let server = self.server.clone();
        cx.new(|_| Live::new(move || ask(&server)))
    }
}
