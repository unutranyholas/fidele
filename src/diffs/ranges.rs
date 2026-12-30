//! Diffs of commits, of runs of them and of branches: all are ranges.

use super::cache::Cache;
use super::changed::{
    CONTEXT, ChangedFile, OpenedFile, WHOLE, changed_files, learned_from, lines_read, opened_files,
};
use super::patch::{FileDiff, Kind, parse};
use super::trim::{AROUND, trimmed};
use crate::api::{BothTexts, Change, DiffText, VersionLines};
use crate::checkout::{Checkout, is_shown};
use crate::reading::prints::{Known, Print};
use crate::reading::text_version;
use anyhow::{Context as _, Result};
use rayon::prelude::*;
use std::collections::HashMap;
use std::sync::{Arc, Mutex};

pub const PATCH: [&str; 7] = [
    "--patch",
    "--find-renames",
    "--no-ext-diff",
    "--no-textconv",
    "--no-color",
    "--src-prefix=a/",
    "--dst-prefix=b/",
];

/// Ranges whose diffs are kept: every open window asks for its read lines whenever something is read.
const OPEN: usize = 10;

/// States of the code that the folder on disk is compared with at a time: where the branch began, and its last commit.
const BASES: usize = 2;

/// What changed from one state of the code to another, in all files or in the one at `path`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Range {
    /// A commit's full hash, or that of git's empty tree.
    pub from: String,
    /// A commit's full hash; the folder on disk when there is none.
    pub to: Option<String>,
    pub path: Option<String>,
}

type Files = Vec<Arc<ChangedFile>>;

pub struct Ranges {
    checkout: Checkout,
    /// Of the folder on disk, by what it is compared with and by the file's patch.
    counted: Mutex<HashMap<String, HashMap<String, Files>>>,
    /// Between commits, which never change.
    changes: Cache<Range, Files>,
    opened: Cache<Range, Arc<Opened>>,
}

struct Opened {
    version: String,
    files: Vec<OpenedFile>,
}

impl Ranges {
    pub fn of(checkout: Checkout) -> Self {
        Self { checkout, counted: Mutex::default(), changes: Cache::of(OPEN), opened: Cache::of(OPEN) }
    }

    /// All the files, also for a range of one.
    pub fn files(&self, range: &Range) -> Result<Files> {
        if range.to.is_none() {
            return self.changes_now(range);
        }

        let all = Range { path: None, ..range.clone() };

        self.changes.get(&all, || {
            let files = changed_files(&self.patch(&all, CONTEXT, &[])?);
            Ok(files.into_iter().map(Arc::new).collect())
        })
    }

    /// Empty when nothing changed.
    pub fn diff(&self, range: &Range) -> Result<DiffText> {
        if let Some(version) = version_of(range) {
            return Ok(DiffText {
                version,
                from: range.from.clone(),
                patch: self.patch(range, AROUND, &self.names_of(range)?)?,
            });
        }

        // The patch and its version come from one answer of git: the file can be saved between two.
        let patches = self.whole_patches(range)?;

        Ok(DiffText {
            version: text_version(&patches.concat()),
            from: range.from.clone(),
            patch: patches.iter().map(|patch| trimmed(patch)).collect(),
        })
    }

    pub fn lines(&self, range: &Range, known: &Known) -> Result<VersionLines> {
        let opened = self.opened(range)?;
        Ok(VersionLines { version: opened.version.clone(), files: lines_read(&opened.files, known) })
    }

    /// Prints that become known when lines of a diff are read. Nothing when it changed since the window showed it.
    pub fn learned(&self, range: &Range, shown: &VersionLines, known: &Known) -> Result<Vec<Print>> {
        let opened = self.opened(range)?;

        Ok(if opened.version == shown.version {
            learned_from(&opened.files, known, &shown.files)
        } else {
            Vec::new()
        })
    }

    pub fn file(&self, range: &Range, path: &str) -> Result<BothTexts> {
        let changed = self.files(range)?.into_iter().find(|file| file.path == path);
        let changed = changed.with_context(|| format!("{path} isn't changed there"))?;

        let before = || match changed.change {
            Change::Added => Ok(String::new()),
            Change::Modified | Change::Deleted => self.text_in(&range.from, &changed.from),
        };

        let after = || match (changed.change, &range.to) {
            (Change::Deleted, _) => Ok(String::new()),
            (Change::Added | Change::Modified, Some(to)) => self.text_in(to, path),
            (Change::Added | Change::Modified, None) => Ok(self.checkout.find(path)?.unwrap_or_default()),
        };

        let (before, after) = rayon::join(before, after);
        Ok(BothTexts { before: before?, after: after? })
    }

    /// For each line of a file now, its line at the end of the range, or none for one that isn't there; empty when the
    /// file is gone.
    pub fn lines_then(&self, range: &Range, path: &str) -> Result<Vec<Option<usize>>> {
        let Some(text) = self.checkout.find(path)? else {
            return Ok(Vec::new());
        };

        let count = text.split('\n').count();

        let since = match &range.to {
            Some(to) => {
                let since = Range { from: to.clone(), to: None, path: None };
                self.patch(&since, AROUND, &[path.to_owned()])?
            }
            None => String::new(),
        };

        let files = parse(&since);
        let is_deleted = |file: &FileDiff| file.kind == Kind::Deleted && !file.hunks.is_empty();

        // Git calls a file deleted that is on disk but not in its index, and says nothing about its lines.
        Ok(if files.iter().any(is_deleted) { vec![None; count] } else { lines_before(&files, count) })
    }

    fn text_in(&self, commit: &str, path: &str) -> Result<String> {
        self.checkout.git(&["show", &format!("{commit}:{path}")])
    }

    fn changes_now(&self, range: &Range) -> Result<Files> {
        let patches = self.patches(range, CONTEXT, &[])?;
        let mut all_counted = self.counted.lock().unwrap();
        let mut counted = all_counted.remove(&range.from).unwrap_or_default();

        let now: Vec<(String, Files)> = patches
            .into_iter()
            .map(|patch| {
                let files = counted
                    .remove(&patch)
                    .unwrap_or_else(|| changed_files(&patch).into_iter().map(Arc::new).collect());

                (patch, files)
            })
            .collect();

        let all = now.iter().flat_map(|(_, files)| files).cloned().collect();

        if all_counted.len() >= BASES {
            all_counted.clear();
        }

        all_counted.insert(range.from.clone(), now.into_iter().collect());
        Ok(all)
    }

    fn opened(&self, range: &Range) -> Result<Arc<Opened>> {
        let open = || {
            let text = self.whole_patches(range)?.concat();
            let version = version_of(range).unwrap_or_else(|| text_version(&text));
            Ok(Arc::new(Opened { version, files: opened_files(&text) }))
        };

        if range.to.is_some() { self.opened.get(range, open) } else { open() }
    }

    fn whole_patches(&self, range: &Range) -> Result<Vec<String>> {
        self.patches(range, WHOLE, &self.names_of(range)?)
    }

    /// Git sees a rename only when it is asked about both names.
    fn names_of(&self, range: &Range) -> Result<Vec<String>> {
        let Some(path) = &range.path else {
            return Ok(Vec::new());
        };

        let changed = self.files(range)?.into_iter().find(|file| file.path == *path);
        let from = changed.map(|file| file.from.clone()).filter(|from| from != path);
        Ok(from.into_iter().chain([path.clone()]).collect())
    }

    /// A patch for each changed file.
    fn patches(&self, range: &Range, context: usize, paths: &[String]) -> Result<Vec<String>> {
        let untracked = || if range.to.is_some() { Ok(Vec::new()) } else { self.untracked(paths) };
        let (known, made) = rayon::join(|| self.patch(range, context, paths), untracked);

        Ok(files_of(&known?).into_iter().chain(made?).collect())
    }

    fn patch(&self, Range { from, to, .. }: &Range, context: usize, paths: &[String]) -> Result<String> {
        let context = format!("--unified={context}");
        let paths = literal(paths);

        let args: Vec<&str> = ["diff", &context]
            .into_iter()
            .chain(PATCH)
            .chain([from.as_str()])
            .chain(to.as_deref())
            .chain(["--"])
            .chain(paths.iter().map(String::as_str))
            .collect();

        self.checkout.git(&args)
    }

    /// Patches that make files git doesn't know yet.
    fn untracked(&self, paths: &[String]) -> Result<Vec<String>> {
        let paths = literal(paths);

        let args: Vec<&str> = ["ls-files", "--others", "--exclude-standard", "--"]
            .into_iter()
            .chain(paths.iter().map(String::as_str))
            .collect();

        let found = self.checkout.git(&args)?;
        let found: Vec<_> = found.lines().filter(|path| is_shown(path)).collect();

        let made = found.par_iter().filter_map(|path| {
            let text = self.checkout.find(path).transpose()?;
            Some(text.map(|text| (!text.is_empty()).then(|| new_file_patch(path, &text))))
        });

        Ok(made.collect::<Result<Vec<_>>>()?.into_iter().flatten().collect())
    }
}

/// Paths without the signs git reads in them.
fn literal(paths: &[String]) -> Vec<String> {
    paths.iter().map(|path| format!(":(literal){path}")).collect()
}

/// None for the folder on disk: there the text of the diff names it.
fn version_of(Range { from, to, path }: &Range) -> Option<String> {
    let to = to.as_ref()?;
    Some(format!("{from}-{to}:{}", path.as_deref().unwrap_or_default()))
}

fn files_of(patch: &str) -> Vec<String> {
    let mut files: Vec<String> = Vec::new();

    for line in patch.split_inclusive('\n') {
        match files.last_mut() {
            Some(file) if !line.starts_with("diff --git ") => file.push_str(line),
            _ => files.push(line.to_owned()),
        }
    }

    files
}

fn new_file_patch(path: &str, text: &str) -> String {
    let lines: Vec<_> = text.strip_suffix('\n').unwrap_or(text).split('\n').collect();
    let added: String = lines.iter().flat_map(|line| ["+", line, "\n"]).collect();
    let end = if text.ends_with('\n') { "" } else { "\\ No newline at end of file\n" };

    format!(
        "diff --git a/{path} b/{path}\nnew file mode 100644\n--- /dev/null\n+++ b/{path}\n@@ -0,0 +1,{} @@\n{added}{end}",
        lines.len(),
    )
}

/// For each of the lines after a patch, its line before it; none for an added one.
fn lines_before(files: &[FileDiff], count: usize) -> Vec<Option<usize>> {
    let mut lines: Vec<Option<usize>> = Vec::new();
    let mut before = 1;

    for hunk in files.iter().flat_map(|file| &file.hunks) {
        let between = hunk.after.start.saturating_sub(lines.len());
        lines.extend((before..before + between).map(Some));
        before += between;

        for part in &hunk.parts {
            lines.extend((before..before + part.same).map(Some));
            lines.resize(lines.len() + part.added, None);
            before += part.same + part.deleted;
        }
    }

    let rest = count.saturating_sub(lines.len());
    lines.extend((before..before + rest).map(Some));
    lines
}
