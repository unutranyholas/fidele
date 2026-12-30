//! Watches a checkout and tells windows what changed in it, in bursts: a checkout or an install writes thousands of files.

mod burst;
mod listed;
mod place;

use crate::api::Event;
use crate::checkout::{Checkout, is_shown};
use crate::local::answers::Answers;
use anyhow::Result;
use burst::Burst;
use listed::Listed;
use notify::{RecommendedWatcher, RecursiveMode, Watcher as _};
use place::{Place, Places};
use std::collections::BTreeSet;
use std::path::Path;
use std::sync::Arc;
use std::sync::mpsc::{Receiver, RecvTimeoutError, channel};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

/// After a change to files.
const QUIET: Duration = Duration::from_millis(150);

/// After a change to git's logs: a rebase writes them at each step.
const QUIET_LOGS: Duration = Duration::from_millis(300);

enum Change {
    /// Something in a place.
    In(Place),
    /// The system lost count of what changed.
    Unknown,
}

/// Until it is dropped.
pub struct Watching {
    watcher: Option<RecommendedWatcher>,
    telling: Option<JoinHandle<()>>,
}

pub fn watch(answers: Arc<Answers>) -> Result<Watching> {
    let checkout = answers.checkout().clone();
    let (sender, changes) = channel();
    let places = Arc::new(Places::of(&checkout)?);
    let known = places.clone();

    let mut watcher = notify::recommended_watcher(move |change: notify::Result<notify::Event>| {
        let change = match change {
            // Reading a file is no change to it.
            Ok(change) if change.kind.is_access() => return,
            Ok(change) => change,
            Err(error) => return eprintln!("Changes aren't watched well: {error}"),
        };

        let unknown = change.need_rescan().then_some(Change::Unknown);
        let known = change.paths.iter().filter_map(|path| known.at(path)).map(Change::In);

        for change in known.chain(unknown) {
            // Nobody listens any more while the watcher is being dropped.
            _ = sender.send(change);
        }
    })?;

    watcher.watch(checkout.root(), RecursiveMode::Recursive)?;

    for (folder, is_deep) in places.outside() {
        let mode = if is_deep { RecursiveMode::Recursive } else { RecursiveMode::NonRecursive };
        watcher.watch(folder, mode)?;
    }

    // Before the window asks for files: what changes after that has to differ from this list.
    let telling = Telling::of(answers, Listed::of(&checkout)?);
    let telling = std::thread::spawn(move || telling.run(&changes));
    Ok(Watching { watcher: Some(watcher), telling: Some(telling) })
}

impl Drop for Watching {
    fn drop(&mut self) {
        // The thread ends when the watcher can't send to it any more.
        drop(self.watcher.take());

        if self.telling.take().is_some_and(|thread| thread.join().is_err()) {
            eprintln!("What tells of changes failed");
        }
    }
}

struct Telling {
    checkout: Checkout,
    answers: Arc<Answers>,
    listed: Listed,
    code: Burst<String>,
    notes: Burst<()>,
    commits: Burst<()>,
    branches: Burst<()>,
}

impl Telling {
    fn of(answers: Arc<Answers>, listed: Listed) -> Self {
        Self {
            checkout: answers.checkout().clone(),
            answers,
            listed,
            code: Burst::ending_after(QUIET),
            notes: Burst::ending_after(QUIET),
            commits: Burst::ending_after(QUIET_LOGS),
            branches: Burst::ending_after(QUIET_LOGS),
        }
    }

    fn run(mut self, changes: &Receiver<Change>) {
        loop {
            let ends = [self.code.end(), self.notes.end(), self.commits.end(), self.branches.end()];

            let change = match ends.into_iter().flatten().min() {
                Some(end) => changes.recv_timeout(end.saturating_duration_since(Instant::now())),
                None => changes.recv().map_err(RecvTimeoutError::from),
            };

            let now = Instant::now();

            match change {
                Ok(Change::In(place)) => self.note(place, now),
                Ok(Change::Unknown) => self.tell_all(),
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => return,
            }

            self.tell(now);
        }
    }

    fn note(&mut self, place: Place, now: Instant) {
        match place {
            Place::Code(path) if self.listed.ignores(&path) => {}
            Place::Code(path) => self.code.add(path, now),
            Place::Notes => self.notes.add((), now),
            Place::Commits => self.commits.add((), now),
            Place::Branches => self.branches.add((), now),
            Place::Comments => self.publish(&Event::Comments),
            Place::Docs => self.publish(&Event::Docs),
        }
    }

    fn tell(&mut self, now: Instant) {
        if let Some(mut paths) = self.code.take(now) {
            if paths.iter().any(|path| self.can_move_files(path)) {
                paths.extend(self.came_or_went());
                paths.retain(|path| !self.listed.ignores(path));
            }

            paths.retain(|path| is_shown(path));
            self.tell_files(paths);
        }

        if self.notes.take(now).is_some() {
            self.publish(&Event::Comments);
            self.publish(&Event::Docs);
        }

        if self.commits.take(now).is_some() {
            self.publish(&Event::Commits);
            // An ignored file that is committed is listed from then on.
            let paths = self.came_or_went();
            self.tell_files(paths);
        }

        if self.branches.take(now).is_some() {
            self.publish(&Event::Branches);
        }
    }

    /// A folder that moves is told as one path, without its files; `.gitignore` changes which files are listed.
    fn can_move_files(&self, path: &str) -> bool {
        !is_shown(path)
            && (Path::new(path).extension().is_none() || !self.checkout.root().join(path).is_file())
    }

    /// Files that came or went since this was last asked.
    fn came_or_went(&mut self) -> BTreeSet<String> {
        match Listed::of(&self.checkout) {
            Ok(now) => {
                let before = std::mem::replace(&mut self.listed, now);
                before.differing(&self.listed).cloned().collect()
            }
            Err(error) => {
                eprintln!("The files can't be listed: {error:#}");
                BTreeSet::new()
            }
        }
    }

    fn tell_files(&self, paths: BTreeSet<String>) {
        if !paths.is_empty() {
            let paths: Vec<_> = paths.into_iter().collect();
            // Before the windows hear: what they ask then has to be answered about the new code.
            self.answers.typescript.changed(paths.clone());
            self.publish(&Event::Files { paths });
            self.publish(&Event::Reading);
        }
    }

    /// As if everything had changed.
    fn tell_all(&mut self) {
        let mut paths = self.came_or_went();
        paths.extend(self.listed.files.iter().cloned());
        self.publish(&Event::Hello);
        self.tell_files(paths);
    }

    fn publish(&self, event: &Event) {
        self.answers.events.publish(event);
    }
}

#[cfg(test)]
mod tests;
