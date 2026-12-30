//! All that counts and marks a checkout's changes, for tests.

use super::commits::Commits;
use super::ranges::{Range, Ranges};
use crate::api::{Progress, Run, SeenLines, VersionLines};
use crate::checkout::Checkout;
use crate::reading::files::Files;
use crate::reading::marks::ReadMarks;
use crate::reading::prints::{Known, LinePrints, progress_of};
use anyhow::Result;

pub struct Code {
    pub checkout: Checkout,
    pub marks: ReadMarks,
    pub files: Files,
    pub ranges: Ranges,
    pub commits: Commits,
}

impl Code {
    /// Another one of the same checkout is what there is after a restart.
    pub fn of(checkout: &Checkout) -> Self {
        Self {
            checkout: checkout.clone(),
            marks: ReadMarks::in_file(checkout.root().join(".git/read")),
            files: Files::of(checkout.clone()),
            ranges: Ranges::of(checkout.clone()),
            commits: Commits::of(checkout.clone()),
        }
    }

    /// Of one commit.
    pub fn range(&self, hash: &str) -> Result<Range> {
        self.commits.range(&Run::of_one(hash))
    }

    /// Changed lines of these files, or of all when none is named.
    pub fn changed(&self, range: &Range, paths: &[&str]) -> Result<Vec<LinePrints>> {
        let files = self.ranges.files(range)?;
        let asked = files.iter().filter(|file| paths.is_empty() || paths.contains(&&*file.path));
        Ok(asked.flat_map(|file| file.changed.clone()).collect())
    }

    pub fn progress(&self, lines: &[LinePrints]) -> Result<Progress> {
        Ok(Self::progress_in(lines, &*self.marks.known()?))
    }

    pub fn progress_in(lines: &[LinePrints], known: &Known) -> Progress {
        progress_of(lines.iter().map(Vec::as_slice), known)
    }

    pub fn file_progress(&self, path: &str) -> Result<Progress> {
        self.progress(&self.files.printed(&[path.to_owned()])?)
    }

    /// Whether any line of the diff was new.
    pub fn mark(&self, range: &Range, shown: &VersionLines) -> Result<bool> {
        self.marks.add(self.ranges.learned(range, shown, &*self.marks.known()?)?)
    }

    /// Reads lines of a file as it is now.
    pub fn read(&self, path: &str, lines: &[usize]) -> Result<bool> {
        let known = self.marks.known()?;
        let seen = SeenLines { lines: lines.to_vec(), ..self.files.seen(path, &known)? };
        self.marks.add(self.files.learned(path, &seen, &known)?)
    }

    pub fn seen(&self, path: &str) -> Result<Vec<usize>> {
        Ok(self.files.seen(path, &*self.marks.known()?)?.lines)
    }
}

/// `line 1`, `line 2` and so on.
pub fn lines(count: usize) -> Vec<String> {
    (1..=count).map(|number| format!("line {number}")).collect()
}

pub fn text(lines: &[String]) -> String {
    format!("{}\n", lines.join("\n"))
}
