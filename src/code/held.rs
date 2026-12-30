//! Keeps lines that are being read as they look: one that came on screen unread looks so until it leaves.

use std::collections::HashSet;
use std::hash::Hash;

pub struct Held<Line> {
    /// Those on screen of which it was known, when they came, whether they are read.
    on_screen: HashSet<Line>,
    /// Of them, those that weren't.
    unread: HashSet<Line>,
}

impl<Line> Default for Held<Line> {
    fn default() -> Self {
        Self { on_screen: HashSet::new(), unread: HashSet::new() }
    }
}

impl<Line: Copy + Eq + Hash> Held<Line> {
    pub fn has(&self, line: &Line) -> bool {
        self.unread.contains(line)
    }

    /// Takes the lines on screen now. Whether some that left it look read from now on.
    pub fn look(&mut self, on_screen: &[Line], is_read: impl Fn(&Line) -> Option<bool>) -> bool {
        let now: HashSet<Line> = on_screen.iter().copied().collect();
        self.on_screen.retain(|line| now.contains(line));
        let left: Vec<_> = self.unread.extract_if(|line| !now.contains(line)).collect();

        for line in on_screen {
            if let Some(is_read) = is_read(line)
                && self.on_screen.insert(*line)
                && !is_read
            {
                self.unread.insert(*line);
            }
        }

        left.iter().any(|line| is_read(line) == Some(true))
    }

    /// Lines on screen look as they are.
    pub fn let_go(&mut self) {
        self.unread.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::Held;

    #[test]
    fn a_line_read_on_screen_looks_unread_until_it_leaves() {
        let mut held = Held::default();
        assert!(!held.look(&[1, 2], |line| Some(*line == 1)));
        assert_eq!([1, 2].map(|line| held.has(&line)), [false, true]);

        assert!(!held.look(&[2, 3], |_| Some(true)));
        assert_eq!([2, 3].map(|line| held.has(&line)), [true, false]);

        assert!(held.look(&[3], |_| Some(true)));
        assert!(!held.look(&[2, 3], |_| Some(true)));
        assert!(!held.has(&2));
    }

    #[test]
    fn a_line_is_held_only_once_it_is_known_whether_it_is_read() {
        let mut held = Held::default();
        held.look(&[1, 2], |_| None);
        held.look(&[1, 2], |line| Some(*line == 1));
        assert_eq!([1, 2].map(|line| held.has(&line)), [false, true]);
    }

    #[test]
    fn what_was_let_go_is_not_held_again_before_it_leaves() {
        let mut held = Held::default();
        held.look(&[1], |_| Some(false));
        held.let_go();
        held.look(&[1], |_| Some(false));
        assert!(!held.has(&1));
        held.look(&[], |_| Some(false));
        held.look(&[1], |_| Some(false));
        assert!(held.has(&1));
    }
}
