//! The changed files of a patch as prints of their lines, to count and mark them.

use super::patch::{FileDiff, Hunk, Kind, parse};
use crate::api::{Change, DiffLines, Edits};
use crate::reading::prints::{Known, LinePrints, Print, Prints, Side, Stretch};
use std::collections::HashMap;

/// Context wide enough that a changed line has its two neighbours with text on both sides, blank lines aside.
pub const CONTEXT: usize = 8;

/// Lines of context that make a diff of whole files: the window can show any line around the changes.
pub const WHOLE: usize = 10_000_000;

pub struct ChangedFile {
    /// After the change, or before it for a deleted file.
    pub path: String,
    pub from: String,
    pub change: Change,
    pub edits: Edits,
    /// Added and deleted lines with text.
    pub changed: Vec<LinePrints>,
}

/// With all lines that a diff of it can show.
pub struct OpenedFile {
    path: String,
    after: Vec<Prints>,
    before: Vec<Prints>,
}

/// What a hunk shows of the new text or of the old one.
pub struct HunkSide<'a> {
    pub stretch: Stretch<'a>,
    /// Numbers of the lines that are only on this side.
    pub changed: Vec<usize>,
}

pub fn changed_files(patch: &str) -> Vec<ChangedFile> {
    let files = parse(patch).into_iter().filter(|file| !file.hunks.is_empty());

    files
        .map(|file| ChangedFile {
            change: change_of(file.kind),
            edits: file.edits(),
            changed: file
                .hunks
                .iter()
                .flat_map(|hunk| {
                    let [after, before] = sides_of(&file, hunk, false);
                    [changed_in(&after, Side::Present), changed_in(&before, Side::Removed)].concat()
                })
                .collect(),
            path: file.path,
            from: file.old_path,
        })
        .collect()
}

fn changed_in(HunkSide { stretch, changed }: &HunkSide<'_>, side: Side) -> Vec<LinePrints> {
    let prints = Prints::of(stretch, side);
    let lines = prints.lines().filter(|(number, _)| changed.binary_search(number).is_ok());
    lines.map(|(_, line)| line.to_vec()).collect()
}

/// From a patch with all of each file as context.
pub fn opened_files(patch: &str) -> Vec<OpenedFile> {
    let files = parse(patch).into_iter().filter(|file| !file.hunks.is_empty());

    files
        .map(|file| {
            let sides = file.hunks.iter().map(|hunk| {
                let [after, before] = sides_of(&file, hunk, true);
                (Prints::of(&after.stretch, Side::Present), Prints::of(&before.stretch, Side::Removed))
            });

            let (after, before) = sides.unzip();
            OpenedFile { path: file.path, after, before }
        })
        .collect()
}

pub fn lines_read(files: &[OpenedFile], known: &Known) -> HashMap<String, DiffLines> {
    let read = |all: &[Prints]| all.iter().flat_map(|prints| prints.read_lines(known)).collect();

    files
        .iter()
        .map(|file| (file.path.clone(), DiffLines { after: read(&file.after), before: read(&file.before) }))
        .collect()
}

/// Prints that become known when these lines are read.
pub fn learned_from(files: &[OpenedFile], known: &Known, shown: &HashMap<String, DiffLines>) -> Vec<Print> {
    let learned = |all: &[Prints], lines: &[usize]| -> Vec<Print> {
        all.iter().flat_map(|prints| prints.learned(known, lines)).collect()
    };

    let shown = files.iter().filter_map(|file| Some((file, shown.get(&file.path)?)));

    shown
        .flat_map(|(file, lines)| {
            [learned(&file.after, &lines.after), learned(&file.before, &lines.before)].concat()
        })
        .collect()
}

/// The new text and the old one. `is_whole` says the patch was made with all of each file as context.
pub fn sides_of<'a>(file: &'a FileDiff, hunk: &Hunk, is_whole: bool) -> [HunkSide<'a>; 2] {
    let stretch = |text: &'a [String], lines: &std::ops::Range<usize>, is_alone| Stretch {
        lines: text.get(lines.clone()).unwrap_or_default().iter().map(String::as_str).collect(),
        from: lines.start + 1,
        starts_file: lines.start == 0,
        ends_file: is_whole || is_alone,
    };

    [
        HunkSide {
            stretch: stretch(&file.after, &hunk.after, file.kind == Kind::New),
            changed: hunk.added().collect(),
        },
        HunkSide {
            stretch: stretch(&file.before, &hunk.before, file.kind == Kind::Deleted),
            changed: hunk.deleted().collect(),
        },
    ]
}

fn change_of(kind: Kind) -> Change {
    match kind {
        Kind::New => Change::Added,
        Kind::Deleted => Change::Deleted,
        Kind::Changed | Kind::Renamed | Kind::RenamedChanged => Change::Modified,
    }
}
