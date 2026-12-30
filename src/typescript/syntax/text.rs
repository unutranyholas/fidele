//! A file's text in TypeScript's terms: places are counted in UTF-16 units.

/// Where a line begins, counted in both ways.
struct Line {
    utf16: usize,
    byte: usize,
}

pub struct Text {
    source: String,
    /// Then both ways of counting are the same.
    is_ascii: bool,
    lines: Vec<Line>,
}

impl Text {
    pub fn of(source: String) -> Self {
        let mut lines = vec![Line { utf16: 0, byte: 0 }];
        let mut letters = source.char_indices().peekable();
        let mut utf16 = 0;

        while let Some((at, letter)) = letters.next() {
            utf16 += letter.len_utf16();

            if is_break(letter) && !(letter == '\r' && letters.peek().is_some_and(|(_, next)| *next == '\n'))
            {
                lines.push(Line { utf16, byte: at + letter.len_utf8() });
            }
        }

        Self { is_ascii: source.is_ascii(), source, lines }
    }

    /// The line, counted from 0, and the column in it.
    pub fn place_of(&self, position: usize) -> (usize, usize) {
        let line = self.lines.partition_point(|line| line.utf16 <= position) - 1;
        (line, position - self.lines[line].utf16)
    }

    /// Nothing when there is no such line.
    pub fn position_of(&self, line: usize, column: usize) -> Option<usize> {
        self.lines.get(line).map(|line| line.utf16 + column)
    }

    pub fn between(&self, from: usize, to: usize) -> &str {
        self.source.get(self.byte_at(from)..self.byte_at(to)).unwrap_or_default()
    }

    /// Past the spaces and comments that stand at a position.
    pub fn skip_trivia(&self, position: usize) -> usize {
        let from = self.byte_at(position);
        let to = trivia_end(&self.source, from);
        position + self.source.get(from..to).unwrap_or_default().encode_utf16().count()
    }

    fn byte_at(&self, position: usize) -> usize {
        if self.is_ascii {
            return position.min(self.source.len());
        }

        let (line, column) = self.place_of(position);
        let start = self.lines[line].byte;
        let mut left = column;

        for (at, letter) in self.source.get(start..).unwrap_or_default().char_indices() {
            if left == 0 {
                return start + at;
            }

            left = left.saturating_sub(letter.len_utf16());
        }

        self.source.len()
    }
}

fn is_break(letter: char) -> bool {
    matches!(letter, '\n' | '\r' | '\u{2028}' | '\u{2029}')
}

fn is_space(letter: char) -> bool {
    letter.is_whitespace() || matches!(letter, '\u{200b}' | '\u{feff}')
}

fn trivia_end(text: &str, from: usize) -> usize {
    let mut at = from;

    while let Some(rest) = text.get(at..) {
        let to_line_end = rest.find(is_break).unwrap_or(rest.len());

        let is_line_start =
            text.get(..at).is_some_and(|before| before.is_empty() || before.ends_with(is_break));

        let trivia = if rest.starts_with(is_space) {
            rest.find(|letter| !is_space(letter)).unwrap_or(rest.len())
        } else if rest.starts_with("//") || (at == 0 && rest.starts_with("#!")) {
            to_line_end
        } else if let Some(comment) = rest.strip_prefix("/*") {
            comment.find("*/").map_or(rest.len(), |end| end + "/**/".len())
        } else if is_line_start {
            conflict_len(rest, to_line_end)
        } else {
            0
        };

        if trivia == 0 {
            break;
        }

        at += trivia;
    }

    at
}

/// Git's marks of a conflict, for a file with one is still read: of the two sides, the second is left out.
fn conflict_len(rest: &str, to_line_end: usize) -> usize {
    if rest.starts_with("<<<<<<< ") || rest.starts_with(">>>>>>> ") {
        return to_line_end;
    }

    if !rest.starts_with("=======") && !rest.starts_with("|||||||") {
        return 0;
    }

    let next = rest.match_indices(is_break).map(|(at, line_break)| at + line_break.len()).find(|at| {
        rest.get(*at..).is_some_and(|line| line.starts_with("=======") || line.starts_with(">>>>>>> "))
    });

    next.unwrap_or(rest.len())
}

#[cfg(test)]
mod tests {
    use super::Text;

    #[test]
    fn places_are_counted_as_javascript_counts_them() {
        let text = Text::of("a\r\n«😀» b\nc".to_owned());

        assert_eq!(text.place_of(3), (1, 0));
        assert_eq!(text.place_of(8), (1, 5));
        assert_eq!(text.position_of(1, 5), Some(8));
        assert_eq!(text.position_of(3, 0), None);
        assert_eq!(text.between(8, 9), "b");
        assert_eq!(text.between(4, 6), "😀");
    }

    #[test]
    fn spaces_comments_and_marks_of_a_conflict_are_skipped() {
        let after = |text: &str| {
            let read = Text::of(text.to_owned());
            read.between(read.skip_trivia(0), text.encode_utf16().count()).to_owned()
        };

        assert_eq!(after("#!/bin/node\n// «»\n/* a\n */ b // c"), "b // c");
        assert_eq!(after("<<<<<<< ours\na"), "a");
        assert_eq!(after("=======\nb\n>>>>>>> theirs\nc"), "c");
        assert_eq!(after("a == b"), "a == b");
        assert_eq!(after("/* open"), "");
    }
}
