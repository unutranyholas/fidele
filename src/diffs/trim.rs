//! Less context for a patch that was made with more.

use super::patch::Hunk;
use std::ops::Range;

/// Lines around each change, as git shows by default.
pub const AROUND: usize = 3;

const NO_LINE_BREAK: &str = "\\ No newline at end of file";

/// The patch of one file with three lines around each change, from one with more.
pub fn trimmed(patch: &str) -> String {
    let mut text = String::new();
    let mut hunk: Option<Shown<'_>> = None;

    for line in patch.split('\n') {
        let header = Hunk::from_header(line);

        if let Some(header) = header {
            end(hunk.take(), &mut text);
            hunk = Some(Shown::at(first_of(&header.before), first_of(&header.after)));
            continue;
        }

        let Some(hunk) = &mut hunk else {
            put(&mut text, line);
            continue;
        };

        let is_far_end = line == NO_LINE_BREAK && hunk.context.len() > AROUND;

        if line.starts_with(' ') {
            hunk.context.push(line);
        } else if !line.is_empty() && !is_far_end {
            if !hunk.lines.is_empty() && hunk.context.len() > 2 * AROUND {
                let next = hunk.after_gap();
                end(Some(std::mem::replace(hunk, next)), &mut text);
            }

            hunk.change(line);
        }
    }

    end(hunk, &mut text);
    text
}

struct Shown<'a> {
    /// Numbers of the first lines, in the old text and in the new one.
    before: usize,
    after: usize,
    lines: Vec<&'a str>,
    /// Unchanged lines that came after those.
    context: Vec<&'a str>,
}

impl<'a> Shown<'a> {
    fn at(before: usize, after: usize) -> Self {
        Self { before, after, lines: Vec::new(), context: Vec::new() }
    }

    fn change(&mut self, line: &'a str) {
        if self.lines.is_empty() {
            let far = self.context.len().saturating_sub(AROUND);
            self.context.drain(..far);
            self.before += far;
            self.after += far;
        }

        self.lines.append(&mut self.context);
        self.lines.push(line);
    }

    /// The hunk that begins after this one with the last lines of the context between them.
    fn after_gap(&self) -> Self {
        let (before, after) = self.counts();
        let gap = self.context.len() - AROUND;
        let context = self.context.iter().skip(gap).copied().collect();

        Self { context, ..Self::at(self.before + before + gap, self.after + after + gap) }
    }

    /// How many lines the hunk has of the old text and of the new one.
    fn counts(&self) -> (usize, usize) {
        let with = |signs: [char; 2]| self.lines.iter().filter(|line| line.starts_with(signs)).count();
        (with([' ', '-']), with([' ', '+']))
    }
}

fn end(hunk: Option<Shown<'_>>, text: &mut String) {
    let Some(mut hunk) = hunk.filter(|hunk| !hunk.lines.is_empty()) else {
        return;
    };

    hunk.context.truncate(AROUND);
    hunk.lines.append(&mut hunk.context);
    let (before, after) = hunk.counts();
    put(text, &format!("@@ -{} +{} @@", stretch(hunk.before, before), stretch(hunk.after, after)));
    hunk.lines.iter().for_each(|line| put(text, line));
}

fn put(text: &mut String, line: &str) {
    text.push_str(line);
    text.push('\n');
}

fn stretch(first: usize, count: usize) -> String {
    if count == 1 { first.to_string() } else { format!("{first},{count}") }
}

/// As a header has it: a stretch without lines is numbered by the line before it.
fn first_of(lines: &Range<usize>) -> usize {
    if lines.is_empty() { lines.start } else { lines.start + 1 }
}
