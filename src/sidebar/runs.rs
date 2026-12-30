//! Which commits are chosen when a run of them is extended.

use crate::api::Run;

/// The chosen rows, and where the next range begins.
#[derive(Default)]
pub struct Chosen {
    rows: Vec<String>,
    from: Option<Start>,
    /// What was asked for last: its window opens a moment later.
    asked: Vec<String>,
}

struct Start {
    commit: String,
    /// Chosen before the range began, and stay.
    before: Vec<String>,
}

impl Chosen {
    pub fn rows(&self) -> &[String] {
        &self.rows
    }

    /// What is chosen now. Any but those asked for begin another range.
    pub fn show(&mut self, rows: Vec<String>) {
        if rows == self.rows {
            return;
        }

        if rows != self.asked || rows.is_empty() {
            self.from = None;
        }

        self.rows = rows;
    }

    /// The run from where the range began to `to`: every commit of the list from end to end. `at` is the row the
    /// reader was on, a commit or not. None if it is on screen already.
    pub fn extend(&mut self, all: &[String], at: Option<&str>, to: &str) -> Option<Run> {
        let place = |commit: &str| all.iter().position(|each| each == commit);
        let is_listed = |start: &Start| place(&start.commit).is_some();

        let start = self.from.take().filter(is_listed).unwrap_or_else(|| {
            let commit = at.filter(|at| place(at).is_some()).unwrap_or(to).to_owned();
            Start { commit, before: self.rows.clone() }
        });

        let (from, to) = (place(&start.commit)?, place(to)?);
        let before = start.before.iter().filter_map(|commit| place(commit));
        let ends = before.chain([from, to]);
        let (newest, oldest) = ends.fold((from, to), |(newest, oldest), at| (newest.min(at), oldest.max(at)));

        self.from = Some(start);
        self.asked = all[newest..=oldest].to_vec();

        (self.asked != self.rows).then(|| Run { first: all[oldest].clone(), last: all[newest].clone() })
    }
}

/// The commits of a run, of a list with the newest first.
pub fn commits_in<'a>(run: &Run, all: &'a [String]) -> &'a [String] {
    let place = |commit: &String| all.iter().position(|each| each == commit);

    match (place(&run.last), place(&run.first)) {
        (Some(newest), Some(oldest)) if newest <= oldest => &all[newest..=oldest],
        _ => &[],
    }
}

#[cfg(test)]
mod tests {
    use super::{Chosen, commits_in};
    use crate::api::Run;

    fn all() -> Vec<String> {
        ["e", "d", "c", "b", "a"].map(str::to_owned).to_vec()
    }

    fn run(first: &str, last: &str) -> Run {
        Run { first: first.to_owned(), last: last.to_owned() }
    }

    fn showing(run: &Run) -> Chosen {
        let mut chosen = Chosen::default();
        chosen.show(commits_in(run, &all()).to_vec());
        chosen
    }

    /// Goes to each of these commits with Shift, from the first one on, and shows what comes of it.
    fn extended(front: &Run, at: &str, to: &[&str]) -> Vec<Option<Run>> {
        let mut chosen = showing(front);

        let extend = |to: &&str| {
            let run = chosen.extend(&all(), Some(at), to);

            if let Some(run) = &run {
                chosen.show(commits_in(run, &all()).to_vec());
            }

            run
        };

        to.iter().map(extend).collect()
    }

    #[test]
    fn a_range_grows_and_shrinks_from_where_it_began() {
        let runs = extended(&run("d", "d"), "d", &["c", "a", "c", "e"]);
        assert_eq!(
            runs,
            [Some(run("c", "d")), Some(run("a", "d")), Some(run("c", "d")), Some(run("d", "e"))]
        );
    }

    #[test]
    fn a_run_has_no_gaps() {
        assert_eq!(extended(&run("e", "e"), "c", &["b"]), [Some(run("b", "e"))]);
    }

    #[test]
    fn a_range_begins_at_the_first_commit_when_the_reader_was_on_none() {
        assert_eq!(
            extended(&run("c", "d"), "uncommitted", &["e", "b"]),
            [Some(run("c", "e")), Some(run("b", "e"))]
        );
    }

    #[test]
    fn the_same_commits_are_not_shown_again() {
        assert_eq!(extended(&run("d", "d"), "d", &["d"]), [None]);
    }

    #[test]
    fn another_front_window_begins_another_range() {
        let mut chosen = showing(&run("e", "e"));
        chosen.extend(&all(), Some("e"), "d");
        chosen.show(vec!["b".to_owned()]);

        assert_eq!(chosen.extend(&all(), Some("b"), "a"), Some(run("a", "b")));
    }

    #[test]
    fn a_run_out_of_the_list_has_no_commits_in_it() {
        assert!(commits_in(&run("x", "d"), &all()).is_empty());
        assert_eq!(commits_in(&run("c", "d"), &all()), ["d", "c"]);
    }
}
