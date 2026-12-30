//! Which words of a changed line are new.

use similar::{Algorithm, DiffOp, capture_diff_slices};
use std::ops::Range;

/// Comparing longer lines takes too long and shows little.
const LONGEST: usize = 1000;

/// Bytes of the old line and of the new one that the other doesn't have. A single sign between two such words goes
/// with them.
pub fn changed(old: &str, new: &str) -> (Vec<Range<usize>>, Vec<Range<usize>>) {
    if old.len() > LONGEST || new.len() > LONGEST {
        return Default::default();
    }

    let (old, new) = (tokens(old), tokens(new));
    let ops = capture_diff_slices(Algorithm::Myers, &old, &new);

    let runs = |tokens: &[&str], range: fn(&DiffOp) -> Range<usize>| {
        ops.iter()
            .map(|op| Run {
                is_same: matches!(op, DiffOp::Equal { .. }),
                length: tokens[range(op)].iter().map(|token| token.len()).sum(),
                is_sign: tokens[range(op)].concat().chars().count() == 1,
            })
            .collect::<Vec<_>>()
    };

    (joined(&runs(&old, DiffOp::old_range)), joined(&runs(&new, DiffOp::new_range)))
}

/// Words, runs of spaces and single signs.
fn tokens(line: &str) -> Vec<&str> {
    let kind = |char: char| match char {
        _ if char.is_alphanumeric() || char == '_' => 0,
        _ if char.is_whitespace() => 1,
        _ => 2,
    };

    let mut tokens = Vec::new();
    let mut start = 0;
    let mut chars = line.char_indices().peekable();

    while let Some((_, char)) = chars.next() {
        let goes_on = |next: char| kind(next) == kind(char) && kind(char) != 2;
        let end = chars.peek().map_or(line.len(), |(at, _)| *at);

        if !chars.peek().is_some_and(|(_, next)| goes_on(*next)) {
            tokens.extend(line.get(start..end));
            start = end;
        }
    }

    tokens
}

/// Tokens of one line that go together: the other line has all of them or none.
struct Run {
    is_same: bool,
    length: usize,
    is_sign: bool,
}

fn joined(runs: &[Run]) -> Vec<Range<usize>> {
    let mut changed: Vec<Range<usize>> = Vec::new();
    let mut at = 0;
    let mut is_joining = false;

    for (index, run) in runs.iter().enumerate().filter(|(_, run)| run.length > 0) {
        let range = at..at + run.length;
        let is_last = index + 1 == runs.len();
        at = range.end;

        match changed.last_mut() {
            Some(last) if is_joining && !is_last && (!run.is_same || run.is_sign) => last.end = range.end,
            _ if !run.is_same => {
                changed.push(range);
                is_joining = true;
            }
            _ => is_joining = false,
        }
    }

    changed
}

#[cfg(test)]
mod tests {
    use super::{changed, tokens};

    fn parts(old: &str, new: &str) -> (Vec<String>, Vec<String>) {
        let (before, after) = changed(old, new);

        let cut = |text: &str, ranges: Vec<std::ops::Range<usize>>| {
            ranges.into_iter().filter_map(|range| text.get(range)).map(str::to_owned).collect()
        };

        (cut(old, before), cut(new, after))
    }

    #[test]
    fn a_line_is_cut_into_words_spaces_and_signs() {
        assert_eq!(tokens("let a_1 =  «é»;"), ["let", " ", "a_1", " ", "=", "  ", "«", "é", "»", ";"]);
    }

    #[test]
    fn words_that_differ_are_marked_with_the_sign_between_them() {
        assert_eq!(parts("let shows = 0;", "let shows = 1;"), (vec!["0".into()], vec!["1".into()]));
        assert_eq!(parts("open(a b)", "open(c d)"), (vec!["a b".into()], vec!["c d".into()]));
        assert_eq!(parts("same", "same"), (vec![], vec![]));
        assert_eq!(parts("closed = true;", "closed = true; // now"), (vec![], vec![" // now".into()]));
        // The sign that ends the line isn't between two words.
        assert_eq!(parts("a(b);", "a(c);").1, ["c"]);
    }
}
