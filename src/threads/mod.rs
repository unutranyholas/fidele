//! Threads of comments as markdown files, one each, so an agent reads them as files.

mod file;
pub mod order;
mod yaml;

use crate::api::{AGENT, Lines, Message, Status, Thread};
use crate::checkout::Checkout;
use anyhow::{Context as _, Result, bail, ensure};
use file::{file_of, thread_in};
use jiff::Timestamp;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Mutex;

/// Why files can't be read, by thread: told once, though the list is asked for every second.
type Unreadable = HashMap<String, String>;

pub struct Threads {
    checkout: Checkout,
    folder: PathBuf,
    /// Held for as long as a change takes: two at once would lose one of them.
    changing: Mutex<Unreadable>,
}

impl Threads {
    pub fn of(checkout: Checkout) -> Result<Self> {
        let folder = checkout.notes().join("comments");
        std::fs::create_dir_all(&folder)?;
        Ok(Self { checkout, folder, changing: Mutex::default() })
    }

    /// One by its id, only looked at: a window may be writing it.
    pub fn look(checkout: &Checkout, id: &str) -> Result<Thread> {
        let folder = checkout.notes().join("comments");
        let is_there = is_id(id) && folder.join(format!("{id}.md")).is_file();
        ensure!(is_there, "There is no thread {id}");

        let threads = Self { checkout: checkout.clone(), folder, changing: Mutex::default() };
        threads.placed(threads.load(id)?)
    }

    /// By path and line, each where its lines are now. One whose file can't be read is left out.
    pub fn all(&self) -> Result<Vec<Thread>> {
        let mut unreadable = self.changing.lock().unwrap();
        let mut threads = Vec::new();

        for entry in std::fs::read_dir(&self.folder)? {
            let name = entry?.file_name().to_string_lossy().into_owned();

            let Some(id) = name.strip_suffix(".md").filter(|id| is_id(id)) else {
                continue;
            };

            match self.load(id) {
                Ok(thread) => {
                    unreadable.remove(id);
                    threads.push(self.where_it_is(thread)?);
                }
                Err(error) => {
                    let reason = format!("{error:#}");

                    if unreadable.insert(id.to_owned(), reason.clone()).as_ref() != Some(&reason) {
                        eprintln!("A thread of comments is left out: {reason}");
                    }
                }
            }
        }

        threads.sort_by_cached_key(|thread| (order::order_of(&thread.path), thread.lines.0));
        Ok(threads)
    }

    pub fn start(&self, path: &str, lines: Lines, message: Message) -> Result<Thread> {
        let _changing = self.changing.lock().unwrap();

        self.save(Thread {
            id: new_id(),
            path: path.to_owned(),
            lines,
            snippet: snippet_of(&self.lines_of(path)?, lines),
            status: Status::Open,
            lost: false,
            messages: vec![message],
        })
    }

    /// A reader's reply opens a resolved thread again: the agent waits on open ones only.
    pub fn reply(&self, id: &str, message: Message) -> Result<Thread> {
        self.change(id, |thread| {
            if message.author != AGENT {
                thread.status = Status::Open;
            }

            thread.messages.push(message);
        })
    }

    pub fn set_status(&self, id: &str, status: Status) -> Result<Thread> {
        self.change(id, |thread| thread.status = status)
    }

    /// Puts the thread on other lines, in any file: for code that moved or was rewritten, which the snippet can't find.
    pub fn place(&self, id: &str, path: &str, lines: Lines) -> Result<Thread> {
        let code = self.lines_of(path)?;
        let (first, last) = lines;

        if !(1 <= first && first <= last && last <= code.len()) {
            bail!("{path} has no lines {first}-{last}");
        }

        self.change(id, |thread| {
            path.clone_into(&mut thread.path);
            thread.lines = lines;
            thread.snippet = snippet_of(&code, lines);
            thread.lost = false;
        })
    }

    fn change(&self, id: &str, change: impl FnOnce(&mut Thread)) -> Result<Thread> {
        let _changing = self.changing.lock().unwrap();
        let mut thread = self.load(id)?;
        change(&mut thread);
        self.save(thread)
    }

    fn where_it_is(&self, thread: Thread) -> Result<Thread> {
        let before = (thread.lines, thread.lost);
        let placed = self.placed(thread)?;
        if before == (placed.lines, placed.lost) { Ok(placed) } else { self.save(placed) }
    }

    fn placed(&self, thread: Thread) -> Result<Thread> {
        let place = place_now(&thread, &self.lines_of(&thread.path)?);
        let (lines, lost) = place.map_or((thread.lines, true), |lines| (lines, false));
        Ok(Thread { lines, lost, ..thread })
    }

    /// Of a file that is gone there are none.
    fn lines_of(&self, path: &str) -> Result<Vec<String>> {
        let text = self.checkout.find(path)?;
        Ok(text.map(|text| text.split('\n').map(ToOwned::to_owned).collect()).unwrap_or_default())
    }

    fn load(&self, id: &str) -> Result<Thread> {
        if !is_id(id) {
            bail!("{id} is not a thread");
        }

        let name = format!("{id}.md");

        let source = std::fs::read_to_string(self.folder.join(&name))
            .with_context(|| format!("comments/{name} can't be read"))?;

        // It is written back under its id: one in the file could lead elsewhere.
        Ok(Thread { id: id.to_owned(), ..thread_in(&name, &source)? })
    }

    /// The file is swapped whole: an agent may read it at the same moment.
    fn save(&self, thread: Thread) -> Result<Thread> {
        let file = self.folder.join(format!("{}.md", thread.id));
        let next = self.folder.join(format!(".{}.next", thread.id));
        std::fs::write(&next, file_of(&thread))?;
        std::fs::rename(next, file)?;
        Ok(thread)
    }
}

/// Whether it can only name a file in the folder.
fn is_id(id: &str) -> bool {
    !id.is_empty() && !id.starts_with('.') && !id.contains(['/', '\\', '\0'])
}

fn new_id() -> String {
    let letters: String = std::iter::repeat_with(|| fastrand::char('a'..='z')).take(6).collect();
    format!("{}-{letters}", Timestamp::now().strftime("%Y-%m-%d"))
}

fn snippet_of(code: &[String], (first, last): Lines) -> String {
    let from = first.saturating_sub(1).min(code.len());
    code[from..last.clamp(from, code.len())].join("\n")
}

/// Where the thread's lines are now, the nearest place first; none when they are gone.
fn place_now(thread: &Thread, code: &[String]) -> Option<Lines> {
    let (first, last) = thread.lines;
    let span = last.saturating_sub(first);
    let is_at = |start: usize| snippet_of(code, (start, start + span)) == thread.snippet;

    if !code.is_empty() && is_at(first) {
        return Some(thread.lines);
    }

    (1..=code.len())
        .flat_map(|distance| [first.checked_sub(distance), Some(first + distance)])
        .flatten()
        .find(|&start| start >= 1 && start + span <= code.len() && is_at(start))
        .map(|start| (start, start + span))
}

#[cfg(test)]
mod tests;
