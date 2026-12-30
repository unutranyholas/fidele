use std::collections::BTreeSet;
use std::time::{Duration, Instant};

/// What comes until it is quiet for a while, each once.
pub struct Burst<T> {
    quiet: Duration,
    seen: BTreeSet<T>,
    last: Option<Instant>,
}

impl<T: Ord> Burst<T> {
    pub fn ending_after(quiet: Duration) -> Self {
        Self { quiet, seen: BTreeSet::new(), last: None }
    }

    pub fn add(&mut self, what: T, now: Instant) {
        self.seen.insert(what);
        self.last = Some(now);
    }

    /// When it is over, unless more comes.
    pub fn end(&self) -> Option<Instant> {
        Some(self.last? + self.quiet)
    }

    /// All of it, once it is over.
    pub fn take(&mut self, now: Instant) -> Option<BTreeSet<T>> {
        let is_over = self.end().is_some_and(|end| end <= now);

        is_over.then(|| {
            self.last = None;
            std::mem::take(&mut self.seen)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::Burst;
    use std::time::{Duration, Instant};

    #[test]
    fn paths_that_change_in_a_burst_are_told_once_together_when_it_is_quiet() {
        let start = Instant::now();
        let at = |milliseconds| start + Duration::from_millis(milliseconds);
        let mut paths = Burst::ending_after(Duration::from_millis(150));

        for (path, time) in [("a", 0), ("b", 100), ("a", 200)] {
            assert_eq!(paths.take(at(time)), None);
            paths.add(path, at(time));
        }

        assert_eq!(paths.take(at(349)), None);
        assert_eq!(paths.take(at(350)), Some(["a", "b"].into()));
        assert_eq!(paths.end(), None);

        paths.add("c", at(400));
        assert_eq!(paths.take(at(550)), Some(["c"].into()));
    }
}
