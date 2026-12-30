//! The rows of a file in a window: its lines, and between the hunks of a diff what is left out.

use crate::diffs::patch::{FileDiff, Hunk};
use std::collections::HashMap;

/// How many lines an arrow shows.
const MORE: usize = 20;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Side {
    Before,
    After,
}

/// Lines count from 1.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Row {
    /// A line that stayed is on both sides.
    Line {
        before: Option<usize>,
        after: Option<usize>,
        is_changed: bool,
    },
    Gap(Gap),
    /// Under a last line without a line break.
    Cut {
        before: bool,
        after: bool,
    },
}

impl Row {
    pub fn line(&self, side: Side) -> Option<usize> {
        match (self, side) {
            (Self::Line { before, .. }, Side::Before) => *before,
            (Self::Line { after, .. }, Side::After) => *after,
            (Self::Gap(_) | Self::Cut { .. }, _) => None,
        }
    }

    /// Whether a side of a diff has it.
    pub fn is_on(&self, side: Side) -> bool {
        match (self, side) {
            (Self::Line { .. }, _) => self.line(side).is_some(),
            (Self::Gap(_), _) => true,
            (Self::Cut { before, .. }, Side::Before) => *before,
            (Self::Cut { after, .. }, Side::After) => *after,
        }
    }
}

/// Lines left out before a hunk, or after the last one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Gap {
    /// The hunk it is before; one past the last for the end of the file.
    pub hunk: usize,
    /// Not known at the end of a file that isn't loaded whole.
    pub hidden: Option<usize>,
    is_first: bool,
    is_last: bool,
}

impl Gap {
    /// Shows more of it at each end that has a hunk.
    pub fn open(&self, opened: Opened) -> Opened {
        let add = |shown: usize, has_hunk: bool| shown.saturating_add(if has_hunk { MORE } else { 0 });

        Opened {
            from_start: add(opened.from_start, !self.is_first),
            from_end: add(opened.from_end, !self.is_last),
        }
    }
}

/// How many lines of a gap are shown from each of its ends.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Opened {
    from_start: usize,
    from_end: usize,
}

/// By the hunk a gap is before.
pub type OpenedGaps = HashMap<usize, Opened>;

impl Opened {
    pub const ALL: Self = Self { from_start: usize::MAX, from_end: 0 };

    /// Enough to show a hidden line and some around it, from the nearest end.
    fn up_to(self, line: usize, size: usize) -> Option<Self> {
        let from_start = line + 1;
        let from_end = size - line;

        if from_start <= self.from_start || from_end <= self.from_end {
            None
        } else if from_start - self.from_start <= from_end - self.from_end {
            Some(Self { from_start: from_start + MORE, ..self })
        } else {
            Some(Self { from_end: from_end + MORE, ..self })
        }
    }
}

/// How many lines the texts before and after have, once they are known whole.
pub type Whole = Option<(usize, usize)>;

/// A file that didn't change, or isn't compared.
pub fn code(lines: usize) -> Vec<Row> {
    (1..=lines).map(|line| Row::Line { before: None, after: Some(line), is_changed: false }).collect()
}

pub fn diff(file: &FileDiff, whole: Whole, opened: &OpenedGaps) -> Vec<Row> {
    let mut rows = Vec::new();

    for gap in gaps(file, whole) {
        put_gap(&mut rows, &gap, whole.is_some(), opened.get(&gap.hunk).copied().unwrap_or_default());

        if let Some(hunk) = file.hunks.get(gap.hunk) {
            put_hunk(&mut rows, hunk);
        }
    }

    rows
}

/// What has to be opened for a line to be seen, if it is hidden: a gap, and how far.
pub fn reveal(
    file: &FileDiff,
    whole: Whole,
    opened: &OpenedGaps,
    side: Side,
    line: usize,
) -> Option<(usize, Opened)> {
    let line = line.checked_sub(1)?;

    let gap = gaps(file, whole).into_iter().find(|gap| {
        let start = gap.start(side);
        (start..start + gap.size.unwrap_or_default()).contains(&line)
    })?;

    let now = opened.get(&gap.hunk).copied().unwrap_or_default();
    let more = now.up_to(line - gap.start(side), gap.size?)?;

    Some((gap.hunk, more))
}

struct Between {
    hunk: usize,
    hunks: usize,
    /// How many lines are before it on each side.
    before: usize,
    after: usize,
    size: Option<usize>,
}

impl Between {
    fn start(&self, side: Side) -> usize {
        match side {
            Side::Before => self.before,
            Side::After => self.after,
        }
    }
}

/// One before each hunk, some of them empty, and one after the last.
fn gaps(file: &FileDiff, whole: Whole) -> Vec<Between> {
    let hunks = file.hunks.len();
    let (mut before, mut after) = (0, 0);
    let mut gaps = Vec::new();

    for (at, hunk) in file.hunks.iter().enumerate() {
        let size = Some(hunk.after.start.saturating_sub(after));
        gaps.push(Between { hunk: at, hunks, before, after, size });
        (before, after) = (hunk.before.end, hunk.after.end);
    }

    if hunks > 0 && file.is_part() {
        let size = whole.map(|(all_before, all_after)| {
            all_before.saturating_sub(before).min(all_after.saturating_sub(after))
        });

        gaps.push(Between { hunk: hunks, hunks, before, after, size });
    }

    gaps
}

fn put_gap(rows: &mut Vec<Row>, gap: &Between, is_whole: bool, opened: Opened) {
    let row = |hidden| {
        Row::Gap(Gap { hunk: gap.hunk, hidden, is_first: gap.hunk == 0, is_last: gap.hunk == gap.hunks })
    };

    let same = |at: usize| Row::Line {
        before: Some(gap.before + at + 1),
        after: Some(gap.after + at + 1),
        is_changed: false,
    };

    let Some(size) = gap.size else {
        return rows.push(row(None));
    };

    // A row that says one line is hidden takes no less room than the line.
    if is_whole && (size <= 1 || opened.from_start.saturating_add(opened.from_end) >= size) {
        return rows.extend((0..size).map(same));
    }

    let (from_start, from_end) = if is_whole { (opened.from_start, opened.from_end) } else { (0, 0) };

    if size > 0 {
        rows.extend((0..from_start).map(same));
        rows.push(row(Some(size - from_start - from_end)));
        rows.extend((size - from_end..size).map(same));
    }
}

fn put_hunk(rows: &mut Vec<Row>, hunk: &Hunk) {
    let (mut before, mut after) = (hunk.before.start, hunk.after.start);

    for part in &hunk.parts {
        for _ in 0..part.same {
            before += 1;
            after += 1;
            rows.push(Row::Line { before: Some(before), after: Some(after), is_changed: false });
        }

        for at in 1..=part.deleted.max(part.added) {
            rows.push(Row::Line {
                before: (at <= part.deleted).then_some(before + at),
                after: (at <= part.added).then_some(after + at),
                is_changed: true,
            });
        }

        before += part.deleted;
        after += part.added;
    }

    if hunk.before_is_cut || hunk.after_is_cut {
        rows.push(Row::Cut { before: hunk.before_is_cut, after: hunk.after_is_cut });
    }
}

#[cfg(test)]
mod tests {
    use super::{FileDiff, Gap, Opened, OpenedGaps, Row, Side, Whole, diff, reveal};
    use crate::diffs::patch::parse;

    /// Lines 1–40 stay, 41 is replaced by two, 42–100 stay.
    fn file() -> FileDiff {
        let patch = "diff --git a/a b/a\n--- a/a\n+++ b/a\n@@ -40,3 +40,4 @@\n a\n-b\n+c\n+d\n e\n";
        parse(patch).remove(0)
    }

    const WHOLE: Whole = Some((100, 101));

    /// Lines as `before:after`, gaps as what they hide.
    fn read(rows: &[Row]) -> String {
        let number = |line: Option<usize>| line.map_or_else(String::new, |line| line.to_string());

        let read = |row: &Row| match row {
            Row::Line { before, after, .. } => format!("{}:{}", number(*before), number(*after)),
            Row::Gap(gap) => gap.hidden.map_or_else(|| "?".into(), |hidden| format!("[{hidden}]")),
            Row::Cut { .. } => "cut".into(),
        };

        rows.iter().map(read).collect::<Vec<_>>().join(" ")
    }

    #[test]
    fn what_a_patch_leaves_out_is_one_row() {
        assert_eq!(read(&diff(&file(), None, &OpenedGaps::new())), "[39] 40:40 41:41 :42 42:43 ?");
        assert_eq!(read(&diff(&file(), WHOLE, &OpenedGaps::new())), "[39] 40:40 41:41 :42 42:43 [58]");
        // One line would take the same room as the row that tells of it.
        assert_eq!(
            read(&diff(&file(), Some((43, 44)), &OpenedGaps::new())),
            "[39] 40:40 41:41 :42 42:43 43:44"
        );
    }

    fn gaps_of(rows: &[Row]) -> Vec<Gap> {
        let gap = |row: &Row| match row {
            Row::Gap(gap) => Some(*gap),
            Row::Line { .. } | Row::Cut { .. } => None,
        };

        rows.iter().filter_map(gap).collect()
    }

    #[test]
    fn a_gap_shows_twenty_lines_more_and_the_last_of_them_all() {
        let mut opened = OpenedGaps::new();

        let mut open_first = || {
            let gap = gaps_of(&diff(&file(), WHOLE, &opened))[0];
            opened.insert(0, gap.open(opened.get(&0).copied().unwrap_or_default()));
            read(&diff(&file(), WHOLE, &opened))
        };

        assert!(open_first().starts_with("[19] 20:20 21:21"));
        assert!(open_first().starts_with("1:1 2:2"));
        opened.insert(1, Opened::ALL);
        assert!(read(&diff(&file(), WHOLE, &opened)).ends_with("99:100 100:101"));
    }

    #[test]
    fn a_gap_opens_at_the_hunks_it_is_between() {
        let mut two = file();
        let mut next = two.hunks[0].clone();
        next.before = 90..93;
        next.after = 91..95;
        two.hunks.push(next);

        let opened: Vec<_> = gaps_of(&diff(&two, None, &OpenedGaps::new()))
            .iter()
            .map(|gap| gap.open(Opened::default()))
            .map(|opened| (opened.from_start, opened.from_end))
            .collect();

        assert_eq!(opened, [(0, 20), (20, 20), (20, 0)]);
    }

    #[test]
    fn a_hidden_line_is_shown_from_the_nearest_end() {
        let shown = |side, line| {
            let (gap, opened) = reveal(&file(), WHOLE, &OpenedGaps::new(), side, line)?;
            Some(read(&diff(&file(), WHOLE, &OpenedGaps::from([(gap, opened)]))))
        };

        // 24 lines from the start of the first gap; line 98 is before the change, 99 after it.
        assert!(shown(Side::After, 4).is_some_and(|rows| rows.contains(" 24:24 [15] 40:40")));
        assert!(shown(Side::Before, 98).is_some_and(|rows| rows.contains("[35] 78:79")));
        assert_eq!(shown(Side::After, 41), None);
    }
}
