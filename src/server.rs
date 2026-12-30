//! What the window asks about its checkout. The calls block: make them on a background thread.

use crate::api::*;
use crate::checkout::{Checkout, inside};
use crate::diffs::branch;
use crate::diffs::commits::Commits as CountedCommits;
use crate::diffs::ranges::{Range, Ranges};
use crate::docs::doc::{Diagram, DiagramAsked, Doc};
use crate::local::answers::{Answers, Author};
use crate::reading::files::Files;
use crate::reading::marks::{Mark, ReadMarks};
use crate::reading::prints::{Known, LinePrints, progress_of};
use crate::reading::text_version;
use crate::typescript::DeclaredName;
use anyhow::{Context as _, Result, bail};
use futures::channel::mpsc;
use std::collections::{BTreeSet, HashMap};
use std::path::PathBuf;
use std::sync::Arc;

#[derive(Clone)]
pub struct Server {
    parts: Arc<Parts>,
}

struct Parts {
    checkout: Checkout,
    marks: ReadMarks,
    files: Files,
    ranges: Ranges,
    commits: CountedCommits,
    answers: Arc<Answers>,
}

impl Parts {
    fn told(&self, is_new: bool) {
        if is_new {
            self.answers.events.publish(&Event::Reading);
        }
    }

    fn range_of(&self, of: &DiffOf) -> Result<Range> {
        match of {
            DiffOf::Commits(run) => self.commits.range(run),
            DiffOf::Uncommitted => branch::uncommitted(&self.checkout),
            DiffOf::Change { path, branch } => {
                let range = branch::range(&self.checkout, branch.as_deref())?;
                Ok(Range { path: Some(inside(path)?), ..range })
            }
        }
    }

    fn lines_of(&self, what: &Readable) -> Result<Vec<LinePrints>> {
        match what {
            Readable::Files { paths } => {
                let paths: Vec<_> = all_inside(paths)?.into_iter().collect();
                self.files.printed(&paths)
            }
            Readable::Diff { of, paths: None } => self.changed_in(&self.range_of(of)?, |_| true),
            Readable::Diff { of, paths: Some(paths) } => {
                let paths = all_inside(paths)?;
                self.changed_in(&self.range_of(of)?, |path| paths.contains(path))
            }
            Readable::Changes { paths, branch } => {
                let paths = all_inside(paths)?;
                let range = branch::range(&self.checkout, branch.as_deref())?;
                self.changed_in(&range, |path| paths.contains(path))
            }
        }
    }

    fn changed_in(&self, range: &Range, is_asked: impl Fn(&str) -> bool) -> Result<Vec<LinePrints>> {
        let files = self.ranges.files(range)?;
        Ok(files.iter().filter(|file| is_asked(&file.path)).flat_map(|file| file.changed.clone()).collect())
    }

    fn mark_all(&self, what: &Readable, mark: Mark) -> Result<()> {
        let prints = self.lines_of(what)?.concat();
        self.told(self.marks.mark_all(prints, mark)?);
        Ok(())
    }
}

impl Server {
    pub fn of(answers: Answers) -> Result<Self> {
        let checkout = answers.checkout().clone();

        let parts = Parts {
            marks: ReadMarks::in_file(marks_file()?),
            files: Files::of(checkout.clone()),
            ranges: Ranges::of(checkout.clone()),
            commits: CountedCommits::of(checkout.clone()),
            checkout,
            answers: Arc::new(answers),
        };

        Ok(Self { parts: Arc::new(parts) })
    }

    /// What happens from now on; the first event asks for all there is.
    pub fn events(&self) -> mpsc::UnboundedReceiver<Event> {
        let (sender, receiver) = mpsc::unbounded();
        self.answers().events.tell_to(sender.clone());
        _ = sender.unbounded_send(Event::Hello);
        receiver
    }

    pub fn root(&self) -> String {
        self.parts.checkout.root().to_string_lossy().into_owned()
    }

    /// What programs of this computer are answered too.
    pub fn answers(&self) -> &Arc<Answers> {
        &self.parts.answers
    }

    pub fn comments(&self) -> Result<Vec<Thread>> {
        self.answers().comments()
    }

    pub fn attention(&self) -> Result<HashMap<String, Attention>> {
        self.answers().attention()
    }

    pub fn start_thread(&self, path: &str, lines: Lines, text: &str) -> Result<Thread> {
        self.answers().start_thread(path, lines, text)
    }

    pub fn reply(&self, id: &str, text: &str) -> Result<Thread> {
        self.answers().reply(id, text, Author::Reader)
    }

    pub fn set_status(&self, id: &str, status: Status) -> Result<Thread> {
        self.answers().set_status(id, status)
    }

    pub fn file(&self, path: &str) -> Result<Source> {
        let text = self.parts.checkout.find(path)?.with_context(|| format!("There is no file {path}"))?;
        Ok(Source { version: text_version(&text), text })
    }

    pub fn links(&self, path: &str) -> Result<Vec<Link>> {
        self.answers().typescript.links(path)
    }

    /// Of a name declared at a column of a line, in UTF-16 units.
    pub fn usages(&self, path: &str, line: usize, from: usize) -> Result<Vec<Usage>> {
        self.answers().typescript.usages(DeclaredName { path: path.to_owned(), line, from })
    }

    pub fn docs(&self) -> Result<Vec<DocEntry>> {
        self.answers().docs.list()
    }

    pub fn doc(&self, name: &str) -> Result<Doc, BrokenLink> {
        self.answers().docs.read(name)
    }

    pub fn diagram(&self, asked: &DiagramAsked) -> Result<Diagram> {
        self.answers().docs.draw(asked)
    }

    pub fn files(&self) -> Result<Vec<String>> {
        self.parts.checkout.files()
    }

    /// By file; those that docs link are counted too, whatever they are.
    pub fn reading(&self) -> Result<HashMap<String, Progress>> {
        let (listed, linked) = rayon::join(|| self.files(), || self.answers().docs.linked_files());
        let paths: BTreeSet<_> = listed?.into_iter().chain(linked?).collect();
        self.parts.files.progress(&paths.into_iter().collect::<Vec<_>>(), &*self.parts.marks.known()?)
    }

    pub fn seen_lines(&self, path: &str) -> Result<SeenLines> {
        self.parts.files.seen(&inside(path)?, &*self.parts.marks.known()?)
    }

    pub fn mark_read(&self, path: &str, seen: &SeenLines) -> Result<()> {
        let learned = self.parts.files.learned(&inside(path)?, seen, &*self.parts.marks.known()?)?;
        self.parts.told(self.parts.marks.add(learned)?);
        Ok(())
    }

    pub fn read_count(&self, what: &Readable) -> Result<Progress> {
        let lines = self.parts.lines_of(what)?;
        Ok(progress_of(lines.iter().map(Vec::as_slice), &*self.parts.marks.known()?))
    }

    pub fn mark_all_read(&self, what: &Readable) -> Result<()> {
        self.parts.mark_all(what, Mark::Read)
    }

    pub fn mark_all_unread(&self, what: &Readable) -> Result<()> {
        self.parts.mark_all(what, Mark::Unread)
    }

    /// Takes back the last time something was marked as a whole.
    pub fn undo_mark(&self) -> Result<()> {
        self.parts.told(self.parts.marks.undo()?);
        Ok(())
    }

    pub fn worktrees(&self) -> Result<Vec<Worktree>> {
        self.parts.checkout.worktrees()
    }

    pub fn branches(&self) -> Result<Branches> {
        branch::all(&self.parts.checkout)
    }

    /// The files a branch changed; without a name, the one that is checked out.
    pub fn branch(&self, name: Option<&str>) -> Result<Vec<BranchFile>> {
        let files = self.parts.ranges.files(&branch::range(&self.parts.checkout, name)?)?;
        let known = self.parts.marks.known()?;

        let counted = files.iter().map(|file| {
            let lines = progress_of(file.changed.iter().map(Vec::as_slice), &known);
            BranchFile { path: file.path.clone(), change: file.change, edits: file.edits, lines }
        });

        Ok(counted.collect())
    }

    /// The files of a diff of commits, or of what isn't committed.
    pub fn diff_files(&self, of: &DiffOf) -> Result<Vec<DiffFile>> {
        let files = self.parts.ranges.files(&self.parts.range_of(of)?)?;
        let known = self.parts.marks.known()?;

        let counted = files.iter().map(|file| DiffFile {
            path: file.path.clone(),
            edits: file.edits,
            lines: progress_of(file.changed.iter().map(Vec::as_slice), &known),
        });

        Ok(counted.collect())
    }

    pub fn commits(&self, branch: Option<&str>) -> Result<Commits> {
        let known = self.parts.marks.known()?;
        let base = branch::base(&self.parts.checkout, branch);

        let (list, uncommitted) = rayon::join(
            || self.parts.commits.list(branch, &known),
            || if branch.is_none() { self.uncommitted(&known) } else { Ok(None) },
        );

        Ok(Commits { list: list?, uncommitted: uncommitted?, base })
    }

    fn uncommitted(&self, known: &Known) -> Result<Option<Progress>> {
        let files = self.parts.ranges.files(&branch::uncommitted(&self.parts.checkout)?)?;
        let lines = files.iter().flat_map(|file| &file.changed).map(Vec::as_slice);
        Ok((!files.is_empty()).then(|| progress_of(lines, known)))
    }

    /// Newest first.
    pub fn commit(&self, run: &Run) -> Result<Vec<CommitView>> {
        self.parts.commits.view(run)
    }

    pub fn made_since(&self, from: &str) -> Result<Option<Run>> {
        self.parts.commits.made_since(from)
    }

    pub fn diff(&self, of: &DiffOf) -> Result<DiffText> {
        self.parts.ranges.diff(&self.parts.range_of(of)?)
    }

    /// The lines of a diff that were read.
    pub fn diff_lines(&self, of: &DiffOf) -> Result<VersionLines> {
        self.parts.ranges.lines(&self.parts.range_of(of)?, &*self.parts.marks.known()?)
    }

    pub fn diff_file(&self, of: &DiffOf, path: &str) -> Result<BothTexts> {
        self.parts.ranges.file(&self.parts.range_of(of)?, &inside(path)?)
    }

    /// For each line of a file as it is now, the line it is on in the diff's new text, or none if it isn't there.
    pub fn diff_then(&self, of: &DiffOf, path: &str) -> Result<Vec<Option<usize>>> {
        self.parts.ranges.lines_then(&self.parts.range_of(of)?, &inside(path)?)
    }

    pub fn mark_diff_read(&self, of: &DiffOf, shown: &VersionLines) -> Result<()> {
        let range = self.parts.range_of(of)?;
        let learned = self.parts.ranges.learned(&range, shown, &*self.parts.marks.known()?)?;
        self.parts.told(self.parts.marks.add(learned)?);
        Ok(())
    }
}

/// Each once, however many times it is named.
fn all_inside(paths: &[String]) -> Result<BTreeSet<String>> {
    paths.iter().map(|path| inside(path)).collect()
}

/// The file of read marks, shared by all checkouts.
fn marks_file() -> Result<PathBuf> {
    if let Some(file) = std::env::var_os("HARNESS_READ") {
        return Ok(file.into());
    }

    // An agent or a test at the window must not mark code as read by its reader.
    if cfg!(feature = "driver") {
        bail!("HARNESS_READ has to name a file for read marks");
    }

    Ok(std::env::home_dir().context("there is no home folder")?.join(".code-harness/read"))
}
