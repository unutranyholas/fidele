//! Where a text is found in the files of a window.

use super::item::{Item, Place};
use super::rows::Side;
use std::collections::HashMap;
use std::ops::Range;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Match {
    /// Its row counts hidden lines too.
    pub place: Place,
    pub side: Side,
    pub line: usize,
    /// In bytes of the painted line.
    pub span: Range<usize>,
}

/// In the order of the rows; a line that stayed counts twice in a diff, once in each column.
#[derive(Default)]
pub struct Matches {
    pub all: Vec<Match>,
    /// By item, side and line.
    lines: HashMap<(usize, Side, usize), Range<usize>>,
}

impl Matches {
    pub fn of(items: &[Item], query: &str) -> Self {
        let mut found = Self::default();
        let query: Vec<char> = query.chars().map(folded).collect();

        if query.is_empty() {
            return found;
        }

        for (at, item) in items.iter().enumerate() {
            for (row, content) in item.all_rows().iter().enumerate() {
                for side in item.sides {
                    let Some(line) = content.line(*side) else {
                        continue;
                    };

                    let Some(text) = item.lines(*side).get(line - 1) else {
                        continue;
                    };

                    let first = found.all.len();
                    let place = Place { item: at, row };
                    let spans = spans(&text.painted, &query).into_iter();
                    found.all.extend(spans.map(|span| Match { place, side: *side, line, span }));

                    if found.all.len() > first {
                        found.lines.insert((at, *side, line), first..found.all.len());
                    }
                }
            }
        }

        found
    }

    /// Those on a line, each with its number among all.
    pub fn on(&self, item: usize, side: Side, line: usize) -> impl Iterator<Item = (usize, &Match)> {
        let range = self.lines.get(&(item, side, line)).cloned().unwrap_or_default();
        range.clone().zip(&self.all[range])
    }

    /// The first one from a place on, or the first of all after the last.
    pub fn from(&self, place: Place) -> Option<usize> {
        let at = self.all.partition_point(|found| found.place < place);

        if at < self.all.len() { Some(at) } else { (!self.all.is_empty()).then_some(0) }
    }
}

fn folded(char: char) -> char {
    char.to_lowercase().next().unwrap_or(char)
}

fn spans(text: &str, query: &[char]) -> Vec<Range<usize>> {
    let mut spans = Vec::new();
    let mut rest = text;

    while !rest.is_empty() {
        let start = text.len() - rest.len();
        let mut chars = rest.chars();

        if query.iter().all(|wanted| chars.next().is_some_and(|char| folded(char) == *wanted)) {
            rest = chars.as_str();
            spans.push(start..text.len() - rest.len());
        } else {
            let mut chars = rest.chars();
            chars.next();
            rest = chars.as_str();
        }
    }

    spans
}

#[cfg(test)]
mod tests {
    use super::{Item, Matches, Place, Side, folded, spans};
    use crate::api::DiffOf;
    use crate::diffs::patch::parse;

    #[test]
    fn letters_of_any_case_are_found_and_matches_do_not_overlap() {
        let query: Vec<char> = "аА".chars().map(folded).collect();

        assert_eq!(spans("Ааа x ААА", &query), [0..4, 9..13]);
    }

    #[test]
    fn a_line_that_stayed_counts_once_in_each_column() {
        let patch = "diff --git a/b b/b\n--- a/b\n+++ b/b\n@@ -1,3 +1,3 @@\n one\n-two one\n+three\n one\n";

        let items: Vec<Item> =
            parse(patch).into_iter().map(|file| Item::diff(file, &DiffOf::Uncommitted)).collect();

        let found = Matches::of(&items, "ONE");
        let read: Vec<_> = found.all.iter().map(|found| (found.side, found.line, found.span.start)).collect();

        assert_eq!(
            read,
            [
                (Side::Before, 1, 0),
                (Side::After, 1, 0),
                (Side::Before, 2, 4),
                (Side::Before, 3, 0),
                (Side::After, 3, 0)
            ]
        );
        assert_eq!(found.on(0, Side::Before, 3).map(|(at, _)| at).collect::<Vec<_>>(), [3]);
        assert_eq!(found.from(Place { item: 0, row: 1 }), Some(2));
        assert_eq!(found.from(Place { item: 1, row: 0 }), Some(0));
        assert_eq!(Matches::of(&items, "four").from(Place { item: 0, row: 0 }), None);
    }
}
