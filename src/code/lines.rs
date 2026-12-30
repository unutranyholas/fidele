//! Lines of code as they are drawn: with colours, and with tabs made of spaces.

use super::words;
use crate::diffs::patch::FileDiff;
use gpui_kit::component::Rope;
use gpui_kit::component::diff::DiffFile;
use gpui_kit::component::highlighter::{HighlightTheme, LanguageRegistry, SyntaxHighlighter};
use gpui_kit::{HighlightStyle, SharedString};
use std::ops::Range;
use std::sync::Arc;

const TAB: usize = 2;

pub type Lines = Arc<[Line]>;

#[derive(Clone, Debug, Default)]
pub struct Line {
    pub text: SharedString,
    /// Spaces stand for tabs here. What follows is in its bytes.
    pub painted: SharedString,
    pub styles: Vec<(Range<usize>, HighlightStyle)>,
    /// Words that the line on the other side of a diff doesn't have.
    pub changed: Vec<Range<usize>>,
}

impl Line {
    fn new(text: &str) -> Self {
        let text = SharedString::from(text.trim_end_matches('\r').to_owned());
        let painted = if text.contains('\t') { with_spaces(&text).into() } else { text.clone() };

        Self { text, painted, ..Self::default() }
    }

    /// Where a byte of the text is painted.
    pub fn painted_at(&self, byte: usize) -> usize {
        let Some(before) = self.text.get(..byte).filter(|before| before.contains('\t')) else {
            return byte.min(self.painted.len());
        };

        with_spaces(before).len()
    }

    /// The text of a painted stretch, with its tabs.
    pub fn text_in(&self, painted: Range<usize>) -> &str {
        let byte = |painted: usize| {
            let mut bytes = self.text.char_indices().map(|(at, _)| at);
            bytes.find(|at| self.painted_at(*at) >= painted).unwrap_or(self.text.len())
        };

        self.text.get(byte(painted.start)..byte(painted.end)).unwrap_or_default()
    }

    /// A stretch the server counted in UTF-16 units, as it is painted.
    pub fn columns(&self, columns: Range<usize>) -> Range<usize> {
        self.painted_at(bytes_before(&self.text, columns.start))
            ..self.painted_at(bytes_before(&self.text, columns.end))
    }

    pub fn width(&self) -> usize {
        self.painted.chars().count()
    }
}

fn with_spaces(text: &str) -> String {
    let mut column = 0;
    let mut painted = String::new();

    for char in text.chars() {
        let width = if char == '\t' { TAB - column % TAB } else { 1 };
        column += width;

        if char == '\t' {
            painted.extend(std::iter::repeat_n(' ', width));
        } else {
            painted.push(char);
        }
    }

    painted
}

fn bytes_before(line: &str, units: usize) -> usize {
    let mut left = units;

    line.char_indices()
        .find(|(_, char)| {
            let is_here = left == 0;
            left = left.saturating_sub(char.len_utf16());
            is_here
        })
        .map_or(line.len(), |(at, _)| at)
}

pub fn plain(text: &str) -> Lines {
    text.lines().map(Line::new).collect()
}

pub fn plain_lines(lines: &[String]) -> Lines {
    lines.iter().map(|line| Line::new(line)).collect()
}

/// Teaches the highlighter to tell more apart in TypeScript.
pub fn register_languages() {
    let registry = LanguageRegistry::singleton();

    let typescript = include_str!("typescript.scm");
    let tsx = concat!(include_str!("typescript.scm"), include_str!("tsx.scm"));

    for (name, ours) in [("typescript", typescript), ("tsx", tsx)] {
        if let Some(mut language) = registry.language(name) {
            // The first of two patterns for the same node wins, and theirs come first.
            let theirs = language.highlights.replace("(predefined_type) @type.builtin", "");
            language.highlights = format!("{theirs}\n{ours}").into();
            registry.register(name, &language);
        }
    }
}

/// Longer lines stay without colours.
const LONGEST_COLOURED: usize = 1000;

/// Takes milliseconds for a long file: call it on a background thread.
pub fn colour(lines: &mut [Line], path: &str, theme: &HighlightTheme) {
    let language = DiffFile::unchanged(path.to_owned(), "").language();
    let text = lines.iter().flat_map(|line| [line.painted.as_str(), "\n"]).collect::<String>();
    let mut highlighter = SyntaxHighlighter::new(&language);
    highlighter.update(None, &Rope::from_str(&text), None);

    let mut start = 0;
    let mut styles = highlighter.styles(&(0..text.len()), theme).into_iter().peekable();

    for line in lines {
        let end = start + line.painted.len();
        line.styles.clear();

        while let Some((range, style)) = styles.peek() {
            let is_here = range.start.max(start) < range.end.min(end);

            if is_here && line.text.len() <= LONGEST_COLOURED && *style != HighlightStyle::default() {
                let part = range.start.max(start) - start..range.end.min(end) - start;
                line.styles.push((part, *style));
            }

            // One that goes on, like a comment, is of the next line too.
            if range.end > end {
                break;
            }

            styles.next();
        }

        start = end + 1;
    }
}

/// Marks the words that differ between a deleted line and the added one across from it.
pub fn compare(file: &FileDiff, before: &mut [Line], after: &mut [Line]) {
    for hunk in &file.hunks {
        let (mut old, mut new) = (hunk.before.start, hunk.after.start);

        for part in &hunk.parts {
            old += part.same;
            new += part.same;

            for at in 0..part.deleted.min(part.added) {
                let (Some(old), Some(new)) = (before.get_mut(old + at), after.get_mut(new + at)) else {
                    continue;
                };

                let (gone, come) = words::changed(&old.text, &new.text);

                let painted = |line: &Line, words: Vec<Range<usize>>| {
                    let painted = |word: Range<usize>| line.painted_at(word.start)..line.painted_at(word.end);
                    words.into_iter().map(painted).collect()
                };

                old.changed = painted(old, gone);
                new.changed = painted(new, come);
            }

            old += part.deleted;
            new += part.added;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{HighlightTheme, Line, colour, plain, register_languages};

    #[test]
    fn columns_are_found_in_the_painted_line() {
        // «é» takes two bytes and one unit, «😀» four bytes and two units.
        let line = Line::new("é😀 name");

        assert_eq!(line.painted.get(line.columns(4..8)), Some("name"));
        assert_eq!(line.columns(0..1), 0..2);

        let tabs = Line::new("\ta\tb");
        assert_eq!(tabs.painted, "  a b");
        assert_eq!(tabs.columns(3..4), 4..5);
        assert_eq!(tabs.text_in(0..5), "\ta\tb");
        assert_eq!(tabs.text_in(4..5), "b");
    }

    #[test]
    fn typescript_has_the_colours_of_the_page() {
        register_languages();
        let mut lines = plain("const f = (a: string) => <Show>{new Map<A, B>()}</Show>;").to_vec();
        let theme = HighlightTheme::default_light();
        colour(&mut lines, "a.tsx", &theme);

        let color = |text: &str| {
            let at = lines[0].text.find(text).unwrap_or_default();
            let style = lines[0].styles.iter().find(|(range, _)| range.contains(&at));
            let (_, style) = style?;
            style.color
        };

        let named = |name| {
            let style = theme.style(name)?;
            style.color
        };

        assert_eq!(color("a:"), named("label"));
        assert_eq!(color("string"), named("constant"));
        assert_eq!(color("f ="), named("function"));
        assert_eq!(color("Show"), named("constant"));
        assert_eq!(color("Map"), named("type"));
    }

    #[test]
    fn a_comment_of_several_lines_is_coloured_on_each() {
        let mut lines = plain("const a = 1;\n/* one\n\n two */ let b;\n").to_vec();
        colour(&mut lines, "a.ts", &HighlightTheme::default_light());
        let starts = |line: &Line| line.styles.iter().map(|(range, _)| range.clone()).collect::<Vec<_>>();

        assert_eq!(starts(&lines[1]).first(), Some(&(0..6)));
        assert!(starts(&lines[2]).is_empty());
        assert_eq!(starts(&lines[3])[0], 0..7);
        assert!(starts(&lines[3]).contains(&(8..11)));
    }

    #[test]
    fn a_very_long_line_has_no_colours() {
        let long = format!("const a = \"{}\";", "x".repeat(1000));
        let mut lines = [Line::new(&long), Line::new("const b = 1;")];
        colour(&mut lines, "a.ts", &HighlightTheme::default_light());

        assert!(lines[0].styles.is_empty());
        assert!(!lines[1].styles.is_empty());
    }
}
