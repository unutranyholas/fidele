//! How the lines of a text a window shows and those of the file as it is now go together.

use crate::api::Lines;
use std::collections::HashMap;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum LinesNow {
    /// The server hasn't said yet.
    #[default]
    Unknown,
    Same,
    Moved {
        /// For each line of the file now, its line in the shown text; empty for a file that is gone.
        shown: Vec<Option<usize>>,
        /// The other way round.
        now: HashMap<usize, usize>,
    },
}

impl LinesNow {
    pub fn moved(shown: Vec<Option<usize>>) -> Self {
        let lines = shown.iter().enumerate();
        let now = lines.filter_map(|(at, line)| line.map(|line| (line, at + 1))).collect();

        Self::Moved { shown, now }
    }

    pub fn is_gone(&self) -> bool {
        matches!(self, Self::Moved { shown, .. } if shown.is_empty())
    }

    /// Where one shown line is in the file now.
    pub fn line_now(&self, line: usize) -> Option<usize> {
        match self {
            Self::Unknown => None,
            Self::Same => Some(line),
            Self::Moved { now, .. } => now.get(&line).copied(),
        }
    }

    /// Where shown lines are in the file now, as far as they are still there.
    pub fn now(&self, (from, to): Lines) -> Option<Lines> {
        match self {
            Self::Unknown => None,
            Self::Same => Some((from, to)),
            Self::Moved { shown, .. } => {
                let is_there = |line: &Option<usize>| line.is_some_and(|line| (from..=to).contains(&line));
                let first = shown.iter().position(is_there)?;
                let last = shown.iter().rposition(is_there)?;

                Some((first + 1, last + 1))
            }
        }
    }

    /// Where lines of the file now are in the shown text, as far as it has them.
    pub fn shown(&self, (from, to): Lines) -> Option<Lines> {
        match self {
            Self::Unknown => None,
            Self::Same => Some((from, to)),
            Self::Moved { shown, .. } => {
                let lines = shown.get(from.checked_sub(1)?..to.min(shown.len()))?;
                let mut there = lines.iter().flatten().copied();
                let first = there.next()?;

                Some((first, there.next_back().unwrap_or(first)))
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::LinesNow;

    #[test]
    fn lines_are_found_both_ways_as_far_as_they_are_still_there() {
        // The file got a new first line and lost the shown line 2.
        let moved = LinesNow::moved(vec![None, Some(1), Some(3), Some(4)]);

        assert_eq!(moved.now((1, 3)), Some((2, 3)));
        assert_eq!(moved.now((2, 2)), None);
        assert_eq!((moved.line_now(3), moved.line_now(2)), (Some(3), None));
        assert_eq!(moved.shown((1, 4)), Some((1, 4)));
        assert_eq!(moved.shown((4, 9)), Some((4, 4)));
        assert_eq!(moved.shown((1, 1)), None);
        assert_eq!(moved.shown((9, 9)), None);
        assert_eq!(LinesNow::moved(Vec::new()).now((1, 1)), None);
    }
}
