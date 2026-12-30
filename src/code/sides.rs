//! Where the rows of files are on screen. Each column of a diff has only its own rows, and the two are kept beside each
//! other: they are at the same place at the anchor, and where a change is shorter on one side, that side stands still
//! while the other goes by. The heading of the file at the top stays there, and no side starts lower than under it.
//!
//! Heights on screen count from the top of the window. How far the window is scrolled counts from the first file.

use super::rows::{Row, Side};
use std::cmp::Ordering;
use std::ops::Range;
use std::rc::Rc;

/// Of the window's height, from its top: as in the diffs of `IntelliJ`.
const ANCHOR: f32 = 1. / 3.;
/// Scrolling to a place is as exact as this part of a pixel.
const EXACT: f32 = 1. / 64.;

/// Which rows each column of a file has.
///
/// A height within a file is counted from its top, either in full, with the rows of both columns, or in one column.
#[derive(Debug, Default)]
pub struct Columns {
    head: f32,
    foot: f32,
    row_height: f32,
    rows: usize,
    /// How many rows each of two columns has before a row, and in the end. A single column has them all.
    before: Option<[Vec<usize>; 2]>,
    /// Rows that changed together.
    changes: Vec<Range<usize>>,
}

impl Columns {
    /// `ends` are the heights of what is over the first row and under the last one.
    pub fn new([head, foot]: [f32; 2], row_height: f32, rows: &[Row], sides: &[Side]) -> Self {
        let before = if let [left, right] = sides {
            Some([left, right].map(|side| counts(rows, *side)))
        } else {
            None
        };

        Self { head, foot, row_height, rows: rows.len(), before, changes: changes(rows) }
    }

    fn full_height(&self) -> f32 {
        self.full_top(self.rows) + self.foot
    }

    fn full_top(&self, row: usize) -> f32 {
        self.head + row as f32 * self.row_height
    }

    fn height(&self, column: usize) -> f32 {
        self.in_column(column, self.full_height())
    }

    /// Of the taller column.
    pub fn most(&self) -> f32 {
        self.height(0).max(self.height(1))
    }

    fn in_column(&self, column: usize, full: f32) -> f32 {
        let rows = (full - self.head) / self.row_height;

        let Some(before) = self.before.as_ref().filter(|_| rows > 0.) else {
            return full;
        };

        let (before, row) = (&before[column], (rows as usize).min(self.rows));
        // What is under the last row is in both columns.
        let is_there = before.get(row + 1).is_none_or(|next| *next > before[row]);
        let part = if is_there { rows - row as f32 } else { 0. };

        self.head + (before[row] as f32 + part) * self.row_height
    }

    /// The other way; of the rows at one height, the one this column has.
    fn in_full(&self, column: usize, height: f32) -> f32 {
        let rows = (height - self.head) / self.row_height;

        if self.before.is_none() || rows <= 0. {
            return height;
        }

        let own = (rows as usize).min(self.count(column));

        self.head + (self.row(column, own) as f32 + rows - own as f32) * self.row_height
    }

    /// How many rows a column has.
    fn count(&self, column: usize) -> usize {
        self.before.as_ref().map_or(self.rows, |before| before[column][self.rows])
    }

    /// The row that is this one in a column; the end after the last.
    fn row(&self, column: usize, own: usize) -> usize {
        self.before.as_ref().map_or(own, |before| before[column].partition_point(|count| *count <= own) - 1)
    }
}

impl Columns {
    fn count_of_columns(&self) -> usize {
        self.before.as_ref().map_or(1, |_| 2)
    }

    /// From the first of these rows that a column has to the last one, if it has any.
    fn own(&self, column: usize, rows: &Range<usize>) -> Option<Range<usize>> {
        let Some(before) = &self.before else {
            return Some(rows.clone());
        };

        let (first, end) = (before[column][rows.start], before[column][rows.end]);
        (first < end).then(|| self.row(column, first)..self.row(column, end - 1) + 1)
    }
}

fn counts(rows: &[Row], side: Side) -> Vec<usize> {
    let mut counts = Vec::with_capacity(rows.len() + 1);
    let mut count = 0;
    counts.push(count);

    for row in rows {
        count += usize::from(row.is_on(side));
        counts.push(count);
    }

    counts
}

fn changes(rows: &[Row]) -> Vec<Range<usize>> {
    let mut changes: Vec<Range<usize>> = Vec::new();

    for (at, row) in rows.iter().enumerate() {
        let goes_on = changes.last_mut().filter(|change| change.end == at);

        match (row, goes_on) {
            (Row::Line { is_changed: true, .. } | Row::Cut { .. }, Some(change)) => change.end += 1,
            (Row::Line { is_changed: true, .. }, None) => changes.push(at..at + 1),
            _ => {}
        }
    }

    changes
}

/// All the files of a window, one under another.
#[derive(Default)]
pub struct Stack {
    files: Vec<File>,
    /// Of the window.
    height: f32,
    anchor: f32,
    end: f32,
}

/// A file goes by in two parts: the column that is ahead at the anchor alone, then both.
struct File {
    columns: Rc<Columns>,
    /// How far the window is scrolled when it comes to the top.
    start: f32,
    /// Under the top of the first file, while that is whole on screen.
    top: f32,
    ahead: usize,
    alone: f32,
    /// In full, what is at the anchor when both columns start to go.
    joined: f32,
}

impl File {
    fn new(columns: Rc<Columns>, anchor: f32) -> Self {
        let [left, right] = [0, 1].map(|column| columns.in_full(column, anchor));
        let ahead = usize::from(right < left);
        let joined = left.max(right);

        Self { ahead, alone: columns.in_column(ahead, joined) - anchor, joined, columns, start: 0., top: 0. }
    }

    /// For how long it is at the top.
    fn scrolls(&self, anchor: f32) -> f32 {
        if self.columns.before.is_none() {
            return self.columns.full_height();
        }

        self.alone + self.columns.full_height() + anchor - self.joined
    }

    /// How much of each column is above the window.
    fn gone(&self, scrolled: f32, anchor: f32) -> [f32; 2] {
        if self.columns.before.is_none() || scrolled <= 0. {
            return [scrolled; 2];
        }

        if scrolled <= self.alone {
            let mut gone = [0.; 2];
            gone[self.ahead] = scrolled;
            return gone;
        }

        let at_anchor = self.joined + scrolled - self.alone;
        [0, 1].map(|column| self.columns.in_column(column, at_anchor) - anchor)
    }
}

/// A row in one of the columns, and how high on screen it is.
#[derive(Clone, Copy, Debug)]
pub struct Spot {
    pub file: usize,
    pub column: usize,
    pub row: usize,
    pub y: f32,
}

/// Rows of one column that changed together.
pub struct Change {
    pub file: usize,
    pub column: usize,
    /// In the whole height, as the scrollbar shows it.
    pub place: Range<f32>,
}

impl Stack {
    pub fn new(files: impl IntoIterator<Item = Rc<Columns>>, height: f32) -> Self {
        let anchor = (height * ANCHOR).floor();
        let (mut start, mut top) = (0., 0.);

        let files = files.into_iter().map(|columns| {
            let file = File { start, top, ..File::new(columns, anchor) };
            start += file.scrolls(anchor);
            top += file.columns.most();
            file
        });

        let mut stack = Self { files: files.collect(), height, anchor, end: start };

        if let Some(last) = stack.files.len().checked_sub(1) {
            stack.end = stack.least(|shown| shown.bottom(last) <= height);
        }

        stack
    }

    pub fn height(&self) -> f32 {
        self.height
    }

    /// How far the window can be scrolled: the last file ends at the bottom then.
    pub fn end(&self) -> f32 {
        self.end
    }

    /// The height of everything there is to scroll, with the window.
    pub fn whole(&self) -> f32 {
        self.end.max(0.) + self.height
    }

    /// How high a row is in the whole height. Columns go by at times of their own, so what counts is when the row is at
    /// the anchor, or where it stays in the end.
    fn along(&self, spot: Spot) -> f32 {
        let file = &self.files[spot.file];
        let (columns, end) = (&file.columns, self.end);

        if end <= 0. {
            return self.at(0.).top_of(spot);
        }

        let full = columns.full_top(spot.row);

        let scrolled = if full >= file.joined {
            file.start + file.alone + full - file.joined
        } else {
            self.scroll_to(Spot { y: self.anchor, ..spot })
        };

        if scrolled < end { scrolled + self.anchor } else { end + self.at(end).top_of(spot) }
    }

    /// Where rows are in the whole height; nowhere if the column has none of them.
    fn place(&self, file: usize, column: usize, rows: &Range<usize>) -> Option<Range<f32>> {
        let own = self.files[file].columns.own(column, rows)?;
        let along = |row: usize| self.along(Spot { file, column, row, y: 0. });

        Some(along(own.start)..along(own.end))
    }

    /// From the first place of these rows in any column to the last.
    pub fn place_in_all(&self, file: usize, rows: &Range<usize>) -> Option<Range<f32>> {
        (0..self.files[file].columns.count_of_columns())
            .filter_map(|column| self.place(file, column, rows))
            .reduce(|all, place| all.start.min(place.start)..all.end.max(place.end))
    }

    pub fn changes(&self) -> Vec<Change> {
        let mut changes = Vec::new();

        for (file, File { columns, .. }) in self.files.iter().enumerate() {
            for rows in &columns.changes {
                changes.extend((0..columns.count_of_columns()).filter_map(|column| {
                    Some(Change { file, column, place: self.place(file, column, rows)? })
                }));
            }
        }

        changes
    }

    pub fn at(&self, scrolled: f32) -> Shown<'_> {
        let first = self.files.partition_point(|file| file.start <= scrolled).saturating_sub(1);

        let gone =
            self.files.get(first).map_or([0.; 2], |file| file.gone(scrolled - file.start, self.anchor));

        Shown { stack: self, first, gone }
    }

    /// How far to scroll at least for something to be so; it stays so further on.
    fn least(&self, is_so: impl Fn(&Shown<'_>) -> bool) -> f32 {
        let (mut before, mut after) = (-self.height, self.end);

        loop {
            let middle = before + (after - before) / 2.;

            if middle <= before || middle >= after {
                return (after / EXACT).round() * EXACT;
            }

            if is_so(&self.at(middle)) {
                after = middle;
            } else {
                before = middle;
            }
        }
    }

    /// How far to scroll for a row to be where the spot says.
    pub fn scroll_to(&self, spot: Spot) -> f32 {
        self.least(|shown| shown.top_of(spot) <= spot.y)
    }

    /// How far to scroll for the heading of a file to be at the top.
    pub fn scroll_to_file(&self, file: usize) -> f32 {
        self.least(|shown| shown.top(file) <= 0.)
    }

    /// How far to scroll for both spots to be where they were: the first one for sure, the other as near as it gets.
    pub fn hold(&self, scrolled: f32, first: Spot, other: Option<Spot>) -> f32 {
        let now = self.at(scrolled);
        let is_there = |spot: Spot| (now.top_of(spot) - spot.y).abs() < f32::EPSILON;

        if is_there(first) && other.is_none_or(is_there) {
            return scrolled;
        }

        let from = self.scroll_to(first);
        // The first one may stand still while the other goes by.
        let to = self.least(|shown| shown.top_of(first) < first.y).max(from);

        other.map_or(from, |other| self.scroll_to(other).clamp(from, to))
    }
}

/// The files as they are on screen.
#[derive(Clone, Copy)]
pub struct Shown<'a> {
    stack: &'a Stack,
    /// The file at the top.
    first: usize,
    gone: [f32; 2],
}

impl<'a> Shown<'a> {
    /// Where the columns of a file start.
    fn starts(&self, file: usize) -> [f32; 2] {
        let (this, first) = (&self.stack.files[file], &self.stack.files[self.first]);

        match file.cmp(&self.first) {
            Ordering::Equal => self.gone.map(|gone| -gone),
            Ordering::Greater => [self.bottom(self.first) + this.top - first.top - first.columns.most(); 2],
            Ordering::Less => {
                let bottom = self.top(self.first) + this.top + this.columns.most() - first.top;
                [0, 1].map(|column| bottom - this.columns.height(column))
            }
        }
    }

    /// Where the heading of a file is: it waits at the top of the window until the end of the file takes it along.
    pub fn heading(&self, file: usize) -> f32 {
        let head = self.stack.files[file].columns.head;
        self.top(file).max(0.).min(self.bottom(file) - head)
    }

    /// Where a file starts.
    pub fn top(&self, file: usize) -> f32 {
        let [left, right] = self.starts(file);
        left.min(right)
    }

    pub fn bottom(&self, file: usize) -> f32 {
        let columns = &self.stack.files[file].columns;
        let [left, right] = self.starts(file);

        (left + columns.height(0)).max(right + columns.height(1))
    }

    fn row_top(&self, file: usize, column: usize, row: usize) -> f32 {
        let columns = &self.stack.files[file].columns;
        self.starts(file)[column] + columns.in_column(column, columns.full_top(row))
    }

    pub fn top_of(&self, spot: Spot) -> f32 {
        self.row_top(spot.file, spot.column, spot.row)
    }

    /// Those of which something is on screen.
    pub fn files(self) -> impl Iterator<Item = usize> {
        (self.first..self.stack.files.len()).take_while(move |file| self.top(*file) < self.stack.height)
    }

    /// The rows of a column that are on screen, whole or not.
    pub fn rows(self, file: usize, column: usize) -> impl Iterator<Item = Spot> + use<'a> {
        let columns: &'a Columns = &self.stack.files[file].columns;
        let start = self.starts(file)[column] + columns.head;
        let rows = |y: f32| ((y - start) / columns.row_height).max(0.);
        let end = (rows(self.stack.height).ceil() as usize).min(columns.count(column));

        (rows(0.) as usize..end).map(move |own| Spot {
            file,
            column,
            row: columns.row(column, own),
            y: start + own as f32 * columns.row_height,
        })
    }

    pub fn file_at(self, y: f32) -> Option<usize> {
        self.files().find(|file| (self.top(*file)..self.bottom(*file)).contains(&y))
    }

    pub fn row_at(self, file: usize, column: usize, y: f32) -> Option<Spot> {
        self.rows(file, column)
            .find(|spot| (spot.y..spot.y + self.stack.files[file].columns.row_height).contains(&y))
    }

    /// Where rows that follow each other start and end in each column; at one height if a column has none of them.
    pub fn extents(&self, file: usize, rows: &Range<usize>) -> [Range<f32>; 2] {
        [0, 1].map(|column| self.row_top(file, column, rows.start)..self.row_top(file, column, rows.end))
    }

    /// The changes of a file that are on screen in either column.
    pub fn changes(self, file: usize) -> impl Iterator<Item = &'a Range<usize>> {
        let columns: &'a Columns = &self.stack.files[file].columns;
        let starts = self.starts(file);

        let row = |y: f32| {
            [0, 1].map(|column| {
                (columns.in_full(column, y - starts[column]) - columns.head) / columns.row_height
            })
        };

        let ([left, right], [left_end, right_end]) = (row(0.), row(self.stack.height));
        let (from, to) = (left.min(right).max(0.) as usize, left_end.max(right_end).max(0.) as usize);
        let first = columns.changes.partition_point(|change| change.end < from);

        columns.changes[first..].iter().take_while(move |change| change.start <= to)
    }
}

#[cfg(test)]
mod tests {
    use super::{Change, Columns, Shown, Spot, Stack};
    use crate::code::rows::{Row, Side};
    use std::rc::Rc;

    const HEAD: f32 = 44.;
    const ROW: f32 = 20.;
    const HEIGHT: f32 = 300.;
    const ANCHOR: f32 = 100.;
    const BOTH: &[Side] = &[Side::Before, Side::After];

    /// `=` stayed, `-` was deleted, `+` added and `*` replaced.
    fn rows(signs: &str) -> Vec<Row> {
        let (mut before, mut after) = (0, 0);

        let next = |line: &mut usize, is_there: bool| {
            *line += usize::from(is_there);
            is_there.then_some(*line)
        };

        let row = |sign: char| Row::Line {
            before: next(&mut before, sign != '+'),
            after: next(&mut after, sign != '-'),
            is_changed: sign != '=',
        };

        signs.chars().map(row).collect()
    }

    fn stack(files: &[&str]) -> Stack {
        let columns = |signs: &&str| Rc::new(Columns::new([HEAD, 8.], ROW, &rows(signs), BOTH));
        Stack::new(files.iter().map(columns), HEIGHT)
    }

    fn many(sign: &str, count: usize) -> String {
        sign.repeat(count)
    }

    /// Changes of all kinds in long files and in short ones, at their edges too.
    fn varied() -> Vec<String> {
        vec![
            format!("{}{}{}{}", many("+", 30), many("=", 9), many("-", 40), many("=", 30)),
            format!("={}={}={}", many("-", 4), many("+", 6), many("*", 3)),
            many("-", 25),
            many("=", 2),
            format!("{}{}{}", many("-", 3), many("+", 50), many("-", 45)),
            format!("{}{}{}", many("=", 40), many("+", 7), many("-", 20)),
        ]
    }

    fn varied_stack() -> Stack {
        let files = varied();
        stack(&files.iter().map(String::as_str).collect::<Vec<_>>())
    }

    fn steps(stack: &Stack) -> impl Iterator<Item = f32> {
        (0..=stack.end() as usize).map(|step| step as f32)
    }

    fn row_at(shown: Shown<'_>, column: usize, y: f32) -> usize {
        shown.row_at(0, column, y).expect("a row is there").row
    }

    #[test]
    fn a_shorter_side_stands_still_at_the_anchor_while_the_longer_one_goes_by() {
        let stack = stack(&[&format!("{}{}{}", many("=", 20), many("+", 30), many("=", 40))]);
        // The first added line is at the anchor.
        let scrolled = HEAD + 20. * 20. - ANCHOR;
        let tops = |by: f32| stack.at(scrolled + by).extents(0, &(20..50));

        assert_eq!(tops(0.), [100. ..100., 100. ..700.]);
        assert_eq!(tops(300.), [100. ..100., -200. ..400.]);
        assert_eq!(tops(600.), [100. ..100., -500. ..100.]);
        assert_eq!(tops(620.), [80. ..80., -520. ..80.]);
    }

    #[test]
    fn both_sides_have_the_same_line_at_the_anchor_once_the_longer_one_went_by() {
        let file = format!("{}{}{}{}", many("+", 9), many("=", 30), many("-", 40), many("=", 60));
        let stack = stack(&[&file]);

        for scrolled in steps(&stack).skip(HEAD as usize + 9 * 20) {
            let shown = stack.at(scrolled);
            let [left, right] = [0, 1].map(|column| row_at(shown, column, ANCHOR));

            assert!(left == right || (39..=79).contains(&left), "{left} and {right} at {scrolled}");
        }
    }

    #[test]
    fn a_heading_waits_at_the_top_until_its_file_ends() {
        let stack = varied_stack();

        for scrolled in steps(&stack) {
            let shown = stack.at(scrolled);

            for file in shown.files() {
                let (heading, bottom) = (shown.heading(file), shown.bottom(file));
                let is_waiting = shown.top(file) < 0. && bottom > HEAD;

                assert!(!is_waiting || heading.abs() < 0.01, "file {file} is at {heading} at {scrolled}");
                assert!(heading + HEAD <= bottom + 0.01, "file {file} is left at {scrolled}");
            }
        }
    }

    #[test]
    fn the_first_rows_stand_still_under_the_heading_and_not_behind_it() {
        let stack = varied_stack();

        for scrolled in steps(&stack) {
            let shown = stack.at(scrolled);
            let first = &stack.files[shown.first];
            let [left, right] = shown.extents(shown.first, &(0..0)).map(|rows| rows.start);
            let last = left.max(right);

            assert!(last <= HEAD, "{last} at {scrolled}");
            assert!(scrolled - first.start > first.alone || last >= HEAD, "{last} at {scrolled}");
        }
    }

    #[test]
    fn the_scrollbar_shows_a_change_where_it_is_scrolled_to() {
        let stack = varied_stack();
        let changes = stack.changes();
        let files = varied();

        for scrolled in steps(&stack) {
            let shown = stack.at(scrolled);

            for (file, column) in shown.files().flat_map(|file| [(file, 0), (file, 1)]) {
                let Some(spot) = shown.row_at(file, column, ANCHOR) else {
                    continue;
                };

                let is_changed = files[file].as_bytes()[spot.row] != b'=';

                let is_shown = changes
                    .iter()
                    .filter(|change| (change.file, change.column) == (file, column))
                    .any(|change| {
                        (change.place.start - 1.0..change.place.end + 1.).contains(&(scrolled + ANCHOR))
                    });

                let edge = (spot.y - ANCHOR).abs().min((spot.y + 20. - ANCHOR).abs());
                assert!(is_changed == is_shown || edge <= 2., "row {} at {scrolled}", spot.row);
            }
        }
    }

    #[test]
    fn the_scrollbar_shows_changes_in_their_order_to_the_last_one() {
        let stack = varied_stack();

        for column in [0, 1] {
            let changes = stack.changes().into_iter().filter(|change| change.column == column);
            let ends: Vec<_> = changes.flat_map(|change| [change.place.start, change.place.end]).collect();

            assert!(ends.is_sorted(), "{ends:?}");
            assert!(ends.iter().all(|end| (0. ..=stack.whole()).contains(end)), "{ends:?}");
        }
    }

    #[test]
    fn a_change_in_a_window_higher_than_its_files_is_marked_beside_it() {
        for signs in varied() {
            let columns = Rc::new(Columns::new([HEAD, 8.], ROW, &rows(&signs), BOTH));
            let stack = Stack::new([columns], 6000.);
            let shown = stack.at(0.);

            for Change { file, column, place } in stack.changes() {
                let is_beside = |y: f32| {
                    shown.row_at(file, column, y).is_some_and(|spot| signs.as_bytes()[spot.row] != b'=')
                };
                assert!(is_beside(place.start + 1.) && is_beside(place.end - 1.), "{signs} {place:?}");
            }
        }
    }

    #[test]
    fn nothing_jumps_or_stops_from_the_first_file_to_the_last() {
        let stack = varied_stack();
        let files = varied().len();

        let starts = |shown: Shown<'_>| (0..files).flat_map(|file| shown.starts(file)).collect::<Vec<_>>();
        let bottoms = |shown: Shown<'_>| (0..files).map(|file| shown.bottom(file)).collect::<Vec<_>>();

        for scrolled in steps(&stack).skip(1) {
            let (before, now) = (stack.at(scrolled - 1.), stack.at(scrolled));

            for (before, now) in [(starts(before), starts(now)), (bottoms(before), bottoms(now))] {
                for (before, now) in before.iter().zip(&now) {
                    assert!((-0.01..=1.01).contains(&(before - now)), "{before} to {now} at {scrolled}");
                }
            }

            let file = before.first;
            let [left, right] = [0, 1].map(|column| before.starts(file)[column] - now.starts(file)[column]);

            assert!(left.max(right) > 0.99, "stopped at {scrolled}");
        }
    }

    #[test]
    fn the_last_file_ends_at_the_bottom() {
        let stack = varied_stack();
        let last = varied().len() - 1;

        assert!((stack.at(stack.end()).bottom(last) - HEIGHT).abs() < 0.05);
        assert!((self::stack(&["=="]).end() - (92. - HEIGHT)).abs() < 0.05);
    }

    #[test]
    fn a_row_is_found_where_it_is_drawn() {
        let stack = varied_stack();

        for scrolled in steps(&stack).step_by(7) {
            let shown = stack.at(scrolled);

            for (file, column) in shown.files().flat_map(|file| [(file, 0), (file, 1)]) {
                let is_there = |spot: &Spot| {
                    spot.y + 20. > 0.
                        && spot.y < HEIGHT
                        && (shown.top_of(*spot) - spot.y).abs() < 0.01
                        && shown.row_at(file, column, spot.y + 10.).is_none_or(|found| found.row == spot.row)
                };

                assert!(shown.rows(file, column).all(|spot| is_there(&spot)), "file {file} at {scrolled}");
            }
        }
    }

    #[test]
    fn changes_are_drawn_while_either_side_is_on_screen() {
        let stack = varied_stack();

        for scrolled in steps(&stack) {
            let shown = stack.at(scrolled);

            for file in shown.files() {
                let drawn: Vec<_> = shown.changes(file).cloned().collect();
                let is_seen = |y: &std::ops::Range<f32>| y.start < HEIGHT && y.end > 0.;

                for change in &stack.files[file].columns.changes {
                    let is_seen = shown.extents(file, change).iter().any(is_seen);
                    assert!(!is_seen || drawn.contains(change), "{change:?} of file {file} at {scrolled}");
                }
            }
        }
    }

    #[test]
    fn a_file_of_one_column_has_all_its_rows() {
        let columns = Columns::new([8., 8.], ROW, &rows("==="), &[Side::After]);

        let stack =
            Stack::new([Rc::new(columns), Rc::new(Columns::new([HEAD, 8.], ROW, &rows("+-"), BOTH))], 50.);

        let shown = stack.at(28.);

        let on_screen: Vec<_> = shown.rows(0, 0).map(|spot| (spot.row, spot.y)).collect();
        assert_eq!(on_screen, [(1, 0.), (2, 20.)]);
        assert_eq!((shown.top(1), shown.bottom(1)), (48., 120.));
        assert_eq!(shown.files().collect::<Vec<_>>(), [0, 1]);
    }

    #[test]
    fn a_row_is_scrolled_to_a_height_and_held_there_on_both_sides() {
        let stack = varied_stack();

        for scrolled in steps(&stack).step_by(13) {
            let shown = stack.at(scrolled);
            let first = |column: usize| shown.files().find_map(|file| shown.rows(file, column).next());
            let (Some(left), Some(right)) = (first(0), first(1)) else { continue };

            // As far from where it is as an opened gap throws it.
            let held = stack.at(stack.hold(scrolled + 700., right, Some(left)));
            assert!((held.top_of(right) - right.y).abs() < 0.05, "{right:?} at {scrolled}");
            assert!((held.top_of(left) - left.y).abs() < 0.05, "{left:?} at {scrolled}");
        }
    }
}
