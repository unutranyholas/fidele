//! A file in a window of code: its text, its rows and what is known of its lines.

use super::held::Held;
use super::lines::{self, Lines};
use super::lines_now::LinesNow;
use super::rows::{self, Gap, Opened, OpenedGaps, Row, Side, Whole};
use super::sides::{Columns, Spot};
use crate::api::{self, DiffLines, DiffOf, Progress, Status, Thread};
use crate::diffs::patch::{self, FileDiff, Hunk, Kind};
use crate::look::design;
use gpui_kit::SharedString;
use std::cell::Cell;
use std::collections::{HashMap, HashSet};
use std::ops::Range;
use std::rc::Rc;

pub struct Item {
    pub path: SharedString,
    pub diff: Option<Compared>,
    /// Not in a window whose title names the file already.
    pub has_heading: bool,
    /// To its heading.
    pub is_collapsed: bool,
    pub rows: Vec<Row>,
    /// Which of the rows each column has.
    pub columns: Rc<Columns>,
    /// Over and under them, as the columns were counted with.
    apart: [f32; 2],
    row_height: f32,
    pub before: Lines,
    pub after: Lines,
    /// The columns it has.
    pub sides: &'static [Side],
    /// Of the largest line number.
    pub digits: usize,
    /// Letters in the longest line.
    pub widest: usize,
    /// How far it is scrolled sideways, in pixels. Its scrollbar changes it too.
    pub across: Rc<Cell<f32>>,
    pub now: LinesNow,
    /// Of the file as it is now, by the line in the shown text.
    pub links: HashMap<usize, Vec<ShownLink>>,
    /// None until the server says.
    pub seen: Option<Seen>,
    held: Held<SeenLine>,
    /// Lines of the new text that have an open thread.
    pub commented: HashSet<usize>,
}

pub struct Compared {
    pub file: FileDiff,
    whole: Whole,
    opened: OpenedGaps,
}

pub struct ShownLink {
    /// In bytes of the painted line.
    pub span: Range<usize>,
    pub link: api::Link,
}

pub struct Seen {
    before: HashSet<usize>,
    after: HashSet<usize>,
    /// Of an older text: its numbers may be those of other lines.
    is_old: bool,
}

/// A line by the text it is read with.
type SeenLine = (Side, usize);

impl Seen {
    pub fn new(lines: &DiffLines) -> Self {
        Self {
            before: lines.before.iter().copied().collect(),
            after: lines.after.iter().copied().collect(),
            is_old: false,
        }
    }

    pub fn of_file(lines: Vec<usize>) -> Self {
        Self::new(&DiffLines { after: lines, before: Vec::new() })
    }

    fn has(&self, (side, line): SeenLine) -> bool {
        match side {
            Side::Before => self.before.contains(&line),
            Side::After => self.after.contains(&line),
        }
    }
}

/// A line that stayed is read with the new text.
fn seen_line(row: &Row, side: Side) -> Option<SeenLine> {
    match row {
        Row::Line { before: Some(before), is_changed: true, .. } if side == Side::Before => {
            Some((Side::Before, *before))
        }
        Row::Line { after: Some(after), .. } => Some((Side::After, *after)),
        Row::Line { .. } | Row::Gap(_) | Row::Cut { .. } => None,
    }
}

/// The texts of a file, coloured.
pub struct Prepared {
    pub before: Lines,
    pub after: Lines,
    pub is_whole: bool,
}

impl Item {
    pub fn code(path: SharedString, text: &str) -> Self {
        let after = lines::plain(text);
        let rows = rows::code(after.len());

        Self {
            digits: digits(after.len()),
            now: LinesNow::Same,
            ..Self::new(path, None, Lines::default(), after, &[Side::After], rows)
        }
    }

    pub fn diff(file: FileDiff, of: &DiffOf) -> Self {
        let (before, after) = (lines::plain_lines(&file.before), lines::plain_lines(&file.after));
        let last = file.hunks.last().map_or(0, |hunk| hunk.before.end.max(hunk.after.end));

        let (sides, has_heading) = (sides_of(file.kind), has_heading(&file, of));
        let rows = rows::diff(&file, None, &OpenedGaps::new());
        let path = file.path.clone().into();
        let diff = Compared { file, whole: None, opened: OpenedGaps::new() };

        let mut item = Self {
            digits: digits(last),
            has_heading,
            ..Self::new(path, Some(diff), before, after, sides, rows)
        };

        item.set_columns();
        item
    }

    fn new(
        path: SharedString,
        diff: Option<Compared>,
        before: Lines,
        after: Lines,
        sides: &'static [Side],
        rows: Vec<Row>,
    ) -> Self {
        let mut item = Self {
            path,
            diff,
            has_heading: false,
            is_collapsed: false,
            rows: Vec::new(),
            columns: Rc::default(),
            apart: [0., 0.],
            row_height: 0.,
            before,
            after,
            sides,
            digits: 1,
            widest: 0,
            across: Rc::default(),
            now: LinesNow::Unknown,
            links: HashMap::new(),
            seen: None,
            held: Held::default(),
            commented: HashSet::new(),
        };

        item.measure();
        item.set_rows(rows);
        item
    }

    /// Takes the place of an older text of the same file.
    pub fn follow(&mut self, old: &mut Self) {
        self.across = old.across.clone();
        self.seen = old.seen.take().map(|seen| Seen { is_old: true, ..seen });
        self.collapse(old.is_collapsed);
    }

    fn measure(&mut self) {
        let lines = self.before.iter().chain(self.after.iter());
        self.widest = lines.map(|line| line.width()).max().unwrap_or_default();
    }

    pub fn take(&mut self, prepared: Prepared) {
        self.before = prepared.before;
        self.after = prepared.after;

        if let Some(diff) = self.diff.as_mut().filter(|_| prepared.is_whole) {
            diff.whole = Some((self.before.len(), self.after.len()));
            self.digits = digits(self.before.len().max(self.after.len()));
        }

        self.measure();
        self.lay_out();
    }

    fn set_rows(&mut self, rows: Vec<Row>) {
        self.rows = rows;
        self.set_columns();
    }

    fn set_columns(&mut self) {
        self.apart = self.ends();
        self.columns = Rc::new(Columns::new(self.apart, self.row_height, &self.rows, self.sides));
    }

    /// The window that shows it says how high its rows are.
    pub fn set_row_height(&mut self, height: f32) {
        let [head, foot] = self.ends();
        let sizes = [(self.row_height, height), (self.apart[0], head), (self.apart[1], foot)];

        if sizes.iter().any(|(then, now)| (then - now).abs() > f32::EPSILON) {
            self.row_height = height;
            self.set_columns();
        }
    }

    fn lay_out(&mut self) {
        if let Some(diff) = &self.diff {
            self.set_rows(if self.is_collapsed {
                Vec::new()
            } else {
                rows::diff(&diff.file, diff.whole, &diff.opened)
            });
        }
    }

    pub fn collapse(&mut self, is_collapsed: bool) {
        if self.is_collapsed != is_collapsed {
            self.is_collapsed = is_collapsed;
            self.lay_out();
        }
    }

    pub fn open_gap(&mut self, gap: Gap, is_all: bool) {
        if let Some(diff) = &mut self.diff {
            let opened = diff.opened.entry(gap.hunk).or_default();
            *opened = if is_all { Opened::ALL } else { gap.open(*opened) };
            self.lay_out();
        }
    }

    /// Opens the file and the gap that hide a line.
    pub fn reveal(&mut self, side: Side, line: usize) {
        self.collapse(false);

        if let Some(diff) = &mut self.diff
            && let Some((hunk, opened)) = rows::reveal(&diff.file, diff.whole, &diff.opened, side, line)
        {
            diff.opened.insert(hunk, opened);
            self.lay_out();
        }
    }

    /// The rows there would be with nothing left out: hidden lines too, once the texts are known whole.
    pub fn all_rows(&self) -> Vec<Row> {
        let Some(Compared { file, whole, .. }) = &self.diff else {
            return self.rows.clone();
        };

        let all = (0..=file.hunks.len()).map(|hunk| (hunk, Opened::ALL)).collect();

        rows::diff(file, *whole, &all)
    }

    pub fn lines(&self, side: Side) -> &Lines {
        match side {
            Side::Before => &self.before,
            Side::After => &self.after,
        }
    }

    /// Of the lines with text that it changes. None until the server says.
    pub fn progress(&self) -> Option<Progress> {
        let (seen, FileDiff { hunks, before, after, .. }) = (self.seen.as_ref()?, &self.diff.as_ref()?.file);
        let deleted = hunks.iter().flat_map(Hunk::deleted).map(|line| (Side::Before, line, before));
        let added = hunks.iter().flat_map(Hunk::added).map(|line| (Side::After, line, after));
        let mut progress = Progress::default();

        for (side, line, text) in deleted.chain(added) {
            if text.get(line - 1).is_some_and(|text| !text.trim().is_empty()) {
                progress.total += 1;
                progress.seen += usize::from(seen.has((side, line)));
            }
        }

        Some(progress)
    }

    /// Whether a row looks read in one of the columns.
    pub fn is_read(&self, row: &Row, side: Side) -> Option<bool> {
        let seen = self.seen.as_ref()?;
        Some(seen_line(row, side).is_some_and(|line| seen.has(line) && !self.held.has(&line)))
    }

    /// Takes the rows on screen, each with its column. Whether some that left it look read from now on.
    pub fn look(&mut self, on_screen: impl Iterator<Item = (usize, Side)>) -> bool {
        let lines: Vec<_> =
            on_screen.filter_map(|(row, side)| seen_line(self.rows.get(row)?, side)).collect();

        let seen = self.seen.as_ref().filter(|seen| !seen.is_old);
        self.held.look(&lines, |line| Some(seen?.has(*line)))
    }

    /// Lines on screen look as they are.
    pub fn let_go(&mut self) {
        self.held.let_go();
    }

    /// Rows that follow each other with nothing read between them; what is left out doesn't count.
    pub fn unread_rows(&self) -> Vec<Range<usize>> {
        let mut runs: Vec<Range<usize>> = Vec::new();
        let mut goes_on = false;

        for (at, row) in self.rows.iter().enumerate().filter(|(_, row)| matches!(row, Row::Line { .. })) {
            let is_unread = self
                .sides
                .iter()
                .filter(|side| row.is_on(**side))
                .any(|side| self.is_read(row, *side) == Some(false));

            match runs.last_mut() {
                Some(run) if is_unread && goes_on => run.end = at + 1,
                _ if is_unread => runs.push(at..at + 1),
                _ => {}
            }

            goes_on = is_unread;
        }

        runs
    }

    pub fn column_of(&self, side: Side) -> Option<usize> {
        self.sides.iter().position(|each| *each == side)
    }

    pub fn mark_comments(&mut self, threads: &[Thread]) {
        let open = threads.iter().filter(|thread| {
            thread.path == self.path.as_ref() && !thread.lost && thread.status == Status::Open
        });

        self.commented =
            open.filter_map(|thread| self.now.shown(thread.lines)).flat_map(|(from, to)| from..=to).collect();
    }

    /// `links` count lines as they are in the file now.
    pub fn set_links(&mut self, links: Vec<api::Link>) {
        self.links.clear();

        for link in links {
            let (now, from, to) = match &link {
                api::Link::Definition { line, from, to, .. } | api::Link::Usages { line, from, to } => {
                    (*line, *from, *to)
                }
            };

            if let Some((line, _)) = self.now.shown((now, now))
                && let Some(text) = self.after.get(line.wrapping_sub(1))
            {
                let span = text.columns(from..to);
                self.links.entry(line).or_default().push(ShownLink { span, link });
            }
        }
    }

    pub fn row_of(&self, side: Side, line: usize) -> Option<usize> {
        self.rows.iter().position(|row| row.line(side) == Some(line))
    }

    /// How high it is over its first row and under its last one.
    pub fn ends(&self) -> [f32; 2] {
        let [head, foot] = ends(self.has_heading);
        [head, if self.is_collapsed { 0. } else { foot }]
    }
}

fn ends(has_heading: bool) -> [f32; 2] {
    let design = design();
    let code = &design.code;
    if has_heading { [code.file_heading, code.files_apart] } else { [code.padding, code.padding] }
}

/// The title of a window with one file names it, but not what it was called before.
fn has_heading(file: &FileDiff, of: &DiffOf) -> bool {
    !matches!(of, DiffOf::Change { .. }) || file.old_path != file.path
}

fn sides_of(kind: Kind) -> &'static [Side] {
    match kind {
        Kind::New => &[Side::After],
        Kind::Deleted => &[Side::Before],
        Kind::Changed | Kind::Renamed | Kind::RenamedChanged => &[Side::Before, Side::After],
    }
}

/// What the files of a diff need to be seen in full.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Room {
    /// Of the taller column of each file, with the row of what is left out after its last change.
    pub rows: f32,
    /// Over and under the rows of all files.
    pub apart: f32,
}

pub fn room(patch: &str, of: &DiffOf) -> Room {
    patch::parse(patch).iter().fold(Room::default(), |room, file| {
        let rows = rows::diff(file, None, &OpenedGaps::new());

        Room {
            rows: room.rows + Columns::new([0., 0.], 1., &rows, sides_of(file.kind)).most(),
            apart: room.apart + ends(has_heading(file, of)).iter().sum::<f32>(),
        }
    })
}

fn digits(number: usize) -> usize {
    number.to_string().len()
}

/// A row of an item.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Place {
    pub item: usize,
    pub row: usize,
}

impl Place {
    pub fn of(spot: Spot) -> Self {
        Self { item: spot.file, row: spot.row }
    }
}

#[cfg(test)]
mod tests {
    use super::{Item, Room, Seen, Side, ends, room};
    use crate::api::{DiffLines, DiffOf, Link, Progress};
    use crate::code::lines_now::LinesNow;
    use crate::diffs::patch::parse;

    fn items() -> Vec<Item> {
        let patch = "diff --git a/b b/b\n--- a/b\n+++ b/b\n@@ -1,2 +1,2 @@\n a\n-b\n+c\n";
        let mut items = vec![Item::code("a".into(), "1\n2\n3\n")];
        items.extend(parse(patch).into_iter().map(|file| Item::diff(file, &DiffOf::Uncommitted)));
        items
    }

    #[test]
    fn a_diff_needs_room_for_the_taller_side_of_each_file() {
        let [padding, heading] = [false, true].map(|has_heading| ends(has_heading).iter().sum::<f32>());
        let of = DiffOf::Change { path: "b".to_owned(), branch: None };
        let changed = "diff --git a/b b/b\n--- a/b\n+++ b/b\n@@ -1,3 +1,4 @@\n a\n-b\n-c\n+d\n+e\n+f\n";
        assert_eq!(room(changed, &of), Room { rows: 5., apart: padding });
        assert_eq!(room(&changed.repeat(2), &DiffOf::Uncommitted), Room { rows: 10., apart: 2. * heading });
        let renamed = "diff --git a/a b/b\nsimilarity index 100%\nrename from a\nrename to b\n";
        assert_eq!(room(renamed, &of), Room { rows: 0., apart: heading });
    }

    #[test]
    fn the_two_sides_of_a_replaced_line_are_read_apart() {
        let mut item = items().remove(1);
        item.seen = Some(Seen::new(&DiffLines { before: vec![2], after: vec![1] }));

        let is_read =
            |row: usize| [Side::Before, Side::After].map(|side| item.is_read(&item.rows[row], side));

        assert_eq!(is_read(0), [Some(true), Some(true)]);
        assert_eq!(is_read(1), [Some(true), Some(false)]);
    }

    #[test]
    fn changed_lines_with_text_are_counted_on_both_sides() {
        let patch = "diff --git a/b b/b\n--- a/b\n+++ b/b\n@@ -1,3 +1,4 @@\n a\n-b\n-\n+c\n+\n+d\n";
        let file = parse(patch).remove(0);
        let mut item = Item::diff(file, &DiffOf::Uncommitted);
        assert_eq!(item.progress(), None);
        item.seen = Some(Seen::new(&DiffLines { before: vec![2], after: vec![1, 4] }));
        assert_eq!(item.progress(), Some(Progress { seen: 2, total: 3 }));
    }

    #[test]
    fn a_run_of_unread_rows_ends_at_a_read_one_and_goes_on_over_left_out_lines() {
        let patch = "diff --git a/b b/b\n--- a/b\n+++ b/b\n@@ -1,3 +1,3 @@\n a\n-b\n+c\n d\n@@ -20,2 +20,2 @@\n e\n f\n";

        let mut item = parse(patch)
            .into_iter()
            .map(|file| Item::diff(file, &DiffOf::Uncommitted))
            .next()
            .expect("a file is there");

        let unknown = item.unread_rows();

        let mut read = |before: Vec<usize>, after: Vec<usize>| {
            item.seen = Some(Seen::new(&DiffLines { before, after }));

            let lines = |rows: std::ops::Range<usize>| {
                let line = |row: usize| item.rows[row].line(Side::After);
                (line(rows.start), line(rows.end - 1))
            };

            item.unread_rows().into_iter().map(lines).collect::<Vec<_>>()
        };

        assert!(unknown.is_empty());
        assert_eq!(read(vec![2], vec![1, 2]), [(Some(3), Some(21))]);
        assert_eq!(read(vec![], vec![1, 3, 20]), [(Some(2), Some(2)), (Some(21), Some(21))]);
    }

    #[test]
    fn links_go_where_their_lines_are_shown() {
        let mut items = items();
        let item = &mut items[1];
        item.now = LinesNow::moved(vec![None, Some(1), Some(2)]);

        item.set_links(vec![
            Link::Usages { line: 1, from: 0, to: 1 },
            Link::Usages { line: 3, from: 0, to: 1 },
        ]);

        assert_eq!(item.links.keys().copied().collect::<Vec<_>>(), [2]);
        assert_eq!(item.links[&2][0].span, 0..1);
        assert_eq!(item.row_of(Side::After, 2), Some(1));
    }
}
