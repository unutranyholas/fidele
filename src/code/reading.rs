//! Which lines were read: those that stayed fully on screen for a second.

use std::collections::{HashMap, HashSet};
use std::hash::Hash;
use std::time::{Duration, Instant};

const DWELL: Duration = Duration::from_millis(1000);

/// What is on screen is looked at this often.
pub const LOOK: Duration = Duration::from_millis(250);
pub const LOOKS_IN_REPORT: usize = 4;

pub struct Reading<Line> {
    since: HashMap<Line, Instant>,
    read: HashSet<Line>,
    /// Marked unread while on screen: they count again only after they leave it.
    unmarked: HashSet<Line>,
    sent: usize,
}

impl<Line> Default for Reading<Line> {
    fn default() -> Self {
        Self { since: HashMap::new(), read: HashSet::new(), unmarked: HashSet::new(), sent: 0 }
    }
}

impl<Line: Copy + Eq + Hash> Reading<Line> {
    pub fn look(&mut self, on_screen: &HashSet<Line>, now: Instant) {
        self.unmarked.retain(|line| on_screen.contains(line));
        self.since.retain(|line, _| on_screen.contains(line));

        for line in on_screen.difference(&self.unmarked) {
            let since = *self.since.entry(*line).or_insert(now);

            if now - since >= DWELL {
                self.read.insert(*line);
            }
        }
    }

    /// The window isn't seen: nothing on it is being read.
    pub fn look_away(&mut self) {
        self.since.clear();
    }

    /// All that were read if there are new ones: the server knows code by three neighbouring lines, which may come on
    /// screen apart.
    pub fn report(&mut self) -> Option<Vec<Line>> {
        if self.read.len() == self.sent {
            return None;
        }

        self.sent = self.read.len();
        Some(self.read.iter().copied().collect())
    }

    /// The report didn't get there.
    pub fn report_again(&mut self) {
        self.sent = 0;
    }

    pub fn forget(&mut self, on_screen: HashSet<Line>) {
        *self = Self { unmarked: on_screen, ..Self::default() };
    }
}

#[cfg(test)]
mod tests {
    use super::{Duration, HashSet, Instant, Reading};

    fn lines(lines: &[usize]) -> HashSet<usize> {
        lines.iter().copied().collect()
    }

    fn report(reading: &mut Reading<usize>) -> Vec<usize> {
        let mut lines = reading.report().unwrap_or_default();
        lines.sort_unstable();
        lines
    }

    #[test]
    fn a_line_is_read_after_a_whole_second_on_screen() {
        let mut reading = Reading::default();
        let start = Instant::now();
        let at = |ms| start + Duration::from_millis(ms);

        reading.look(&lines(&[1, 2]), at(0));
        reading.look(&lines(&[2, 3]), at(750));
        reading.look(&lines(&[1, 2, 3]), at(1000));
        assert_eq!(report(&mut reading), [2]);
        assert_eq!(reading.report(), None);

        reading.look(&lines(&[1, 3]), at(1750));
        assert_eq!(report(&mut reading), [2, 3]);
        reading.look_away();
        reading.look(&lines(&[1]), at(2500));
        assert_eq!(reading.report(), None);
    }

    #[test]
    fn a_line_marked_unread_counts_again_after_it_leaves() {
        let mut reading = Reading::default();
        let start = Instant::now();
        let at = |seconds| start + Duration::from_secs(seconds);

        reading.look(&lines(&[1, 2]), at(0));
        reading.forget(lines(&[1, 2]));
        reading.look(&lines(&[1, 2]), at(1));
        reading.look(&lines(&[1]), at(2));
        reading.look(&lines(&[1, 2]), at(3));
        reading.look(&lines(&[1, 2]), at(4));
        assert_eq!(report(&mut reading), [2]);
    }

    #[test]
    fn a_report_that_failed_is_made_again() {
        let mut reading = Reading::default();
        let start = Instant::now();

        reading.look(&lines(&[1]), start);
        reading.look(&lines(&[1]), start + Duration::from_secs(1));
        assert_eq!(report(&mut reading), [1]);
        reading.report_again();
        assert_eq!(report(&mut reading), [1]);
    }
}
