//! Git's patch as files, with the lines that changed in them.

use crate::api::Edits;
use std::ops::Range;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    New,
    Deleted,
    Changed,
    Renamed,
    RenamedChanged,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FileDiff {
    /// After the change, or before it for a deleted file.
    pub path: String,
    /// Another one only for a renamed file.
    pub old_path: String,
    pub kind: Kind,
    pub hunks: Vec<Hunk>,
    /// The old text up to the last line the patch has; lines it leaves out are empty.
    pub before: Vec<String>,
    pub after: Vec<String>,
}

/// Lines count from 0 here.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Hunk {
    pub before: Range<usize>,
    pub after: Range<usize>,
    pub parts: Vec<Part>,
    /// Whether the text ends with this hunk, and without a line break.
    pub before_is_cut: bool,
    pub after_is_cut: bool,
}

/// Lines that stayed, then deleted ones, then added ones.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Part {
    pub same: usize,
    pub deleted: usize,
    pub added: usize,
}

impl Hunk {
    /// Lines of the old text, counted from 1.
    pub fn deleted(&self) -> impl Iterator<Item = usize> {
        changed(self.before.start, self.parts.iter().map(|part| (part.same, part.deleted)))
    }

    /// Lines of the new text, counted from 1.
    pub fn added(&self) -> impl Iterator<Item = usize> {
        changed(self.after.start, self.parts.iter().map(|part| (part.same, part.added)))
    }
}

/// Each part has lines that stayed, then others that didn't.
fn changed(start: usize, parts: impl Iterator<Item = (usize, usize)>) -> impl Iterator<Item = usize> {
    let mut next = start + 1;

    parts.flat_map(move |(same, changed)| {
        let from = next + same;
        next = from + changed;
        from..next
    })
}

impl FileDiff {
    /// Whether the patch leaves out lines of the file.
    pub fn is_part(&self) -> bool {
        matches!(self.kind, Kind::Changed | Kind::RenamedChanged) && !self.hunks.is_empty()
    }

    pub fn edits(&self) -> Edits {
        let parts = self.hunks.iter().flat_map(|hunk| &hunk.parts);

        parts.fold(Edits::default(), |Edits { deleted, added }, part| Edits {
            deleted: deleted + part.deleted,
            added: added + part.added,
        })
    }
}

pub fn parse(patch: &str) -> Vec<FileDiff> {
    let mut files: Vec<FileDiff> = Vec::new();
    let mut lines = patch.split('\n').peekable();

    while let Some(line) = lines.next() {
        if let Some(paths) = line.strip_prefix("diff --git ") {
            files.push(FileDiff::named(paths));
        }

        let Some(file) = files.last_mut() else {
            continue;
        };

        if let Some(mut hunk) = Hunk::from_header(line) {
            let (mut before, mut after) = (hunk.before.start, hunk.after.start);
            let mut last = ' ';

            // A deleted line of dashes reads like a file's name, so the header's counts say where a hunk ends.
            while before < hunk.before.end || after < hunk.after.end || is_cut(lines.peek()) {
                let Some(line) = lines.next() else {
                    break;
                };

                let (sign, text) = line.split_at_checked(1).unwrap_or((" ", ""));

                match sign {
                    "\\" => {
                        hunk.before_is_cut |= last != '+';
                        hunk.after_is_cut |= last != '-';
                        continue;
                    }
                    "-" => {
                        put(&mut file.before, &mut before, text);
                        hunk.part(|part| part.added == 0).deleted += 1;
                    }
                    "+" => {
                        put(&mut file.after, &mut after, text);
                        hunk.part(|_| true).added += 1;
                    }
                    _ => {
                        put(&mut file.before, &mut before, text);
                        put(&mut file.after, &mut after, text);
                        hunk.part(|part| part.deleted == 0 && part.added == 0).same += 1;
                    }
                }

                last = sign.chars().next().unwrap_or(' ');
            }

            file.hunks.push(hunk);
        } else {
            file.read_header(line);
        }
    }

    files
}

fn is_cut(line: Option<&&str>) -> bool {
    line.is_some_and(|line| line.starts_with('\\'))
}

fn put(text: &mut Vec<String>, at: &mut usize, line: &str) {
    text.resize(*at, String::new());
    text.push(line.to_owned());
    *at += 1;
}

impl FileDiff {
    /// From `a/path b/path`: enough for a file that has no other names in the patch, like a binary one.
    fn named(paths: &str) -> Self {
        let path = paths.get(2..paths.len() / 2).unwrap_or(paths).to_owned();

        Self {
            old_path: path.clone(),
            path,
            kind: Kind::Changed,
            hunks: Vec::new(),
            before: Vec::new(),
            after: Vec::new(),
        }
    }

    fn read_header(&mut self, line: &str) {
        // Git ends a name that has spaces with a tab.
        let name = |line: &str| unquoted(line.trim_end_matches('\t'));

        if line.starts_with("new file mode") {
            self.kind = Kind::New;
        } else if line.starts_with("deleted file mode") {
            self.kind = Kind::Deleted;
        } else if line == "similarity index 100%" {
            self.kind = Kind::Renamed;
        } else if line.starts_with("similarity index") {
            self.kind = Kind::RenamedChanged;
        } else if let Some(from) = line.strip_prefix("rename from ") {
            self.old_path = name(from);
        } else if let Some(to) = line.strip_prefix("rename to ") {
            self.path = name(to);
        } else if let Some(from) = line.strip_prefix("--- ").map(name)
            && let Some(from) = from.strip_prefix("a/")
        {
            from.clone_into(&mut self.old_path);

            if self.kind == Kind::Deleted {
                from.clone_into(&mut self.path);
            }
        } else if let Some(to) = line.strip_prefix("+++ ").map(name)
            && let Some(to) = to.strip_prefix("b/")
        {
            to.clone_into(&mut self.path);
        }
    }
}

/// Git puts a name with a quote, a backslash or a tab in quotes.
fn unquoted(name: &str) -> String {
    let Some(quoted) = name.strip_prefix('"').and_then(|name| name.strip_suffix('"')) else {
        return name.to_owned();
    };

    quoted.replace("\\t", "\t").replace("\\\"", "\"").replace("\\\\", "\\")
}

impl Hunk {
    /// From `@@ -1,8 +1,9 @@`.
    pub fn from_header(line: &str) -> Option<Self> {
        let (before, after) = line.strip_prefix("@@ -")?.split_once(" @@")?.0.split_once(" +")?;

        Some(Self { before: stretch(before)?, after: stretch(after)?, ..Self::default() })
    }

    /// The last part, or a new one if a line can't go on it.
    fn part(&mut self, goes_on: impl Fn(&Part) -> bool) -> &mut Part {
        if !self.parts.last().is_some_and(goes_on) {
            self.parts.push(Part::default());
        }

        let last = self.parts.len() - 1;
        &mut self.parts[last]
    }
}

fn stretch(numbers: &str) -> Option<Range<usize>> {
    let (first, count) = numbers.split_once(',').unwrap_or((numbers, "1"));
    let (first, count) = (first.parse::<usize>().ok()?, count.parse::<usize>().ok()?);
    // A stretch without lines is numbered by the line before it.
    let start = if count == 0 { first } else { first.checked_sub(1)? };

    Some(start..start + count)
}

#[cfg(test)]
mod tests {
    use super::{Kind, Part, parse};
    use crate::api::Edits;

    const PATCH: &str = "\
diff --git a/src/a.ts b/src/a.ts
index 1..2 100644
--- a/src/a.ts
+++ b/src/a.ts
@@ -3,4 +3,5 @@ function
 same
--- was a comment in SQL
+one
+two
 end
 last
\\ No newline at end of file
diff --git a/old name.ts b/new name.ts
similarity index 90%
rename from old name.ts
rename to new name.ts
--- a/old name.ts\t
+++ b/new name.ts\t
@@ -1 +1 @@
-a
\\ No newline at end of file
+b
diff --git a/gone.ts b/gone.ts
deleted file mode 100644
--- a/gone.ts
+++ /dev/null
@@ -1,2 +0,0 @@
-a
-b
diff --git a/pic.png b/pic.png
Binary files a/pic.png and b/pic.png differ
";

    #[test]
    fn a_patch_has_files_with_hunks_and_the_text_it_knows() {
        let files = parse(PATCH);

        let [changed, renamed, gone, picture] = &*files else {
            panic!("{files:?}");
        };

        assert_eq!((changed.path.as_str(), changed.kind), ("src/a.ts", Kind::Changed));
        assert_eq!(changed.before, ["", "", "same", "-- was a comment in SQL", "end", "last"]);
        assert_eq!(changed.after, ["", "", "same", "one", "two", "end", "last"]);
        assert_eq!(changed.edits(), Edits { deleted: 1, added: 2 });
        assert_eq!(
            changed.hunks[0].parts,
            [Part { same: 1, deleted: 1, added: 2 }, Part { same: 2, ..Part::default() }]
        );
        assert!(changed.hunks[0].before_is_cut && changed.hunks[0].after_is_cut);

        assert_eq!((renamed.old_path.as_str(), renamed.path.as_str()), ("old name.ts", "new name.ts"));
        assert_eq!(renamed.kind, Kind::RenamedChanged);
        assert!(renamed.hunks[0].before_is_cut && !renamed.hunks[0].after_is_cut);

        assert_eq!((gone.path.as_str(), gone.kind), ("gone.ts", Kind::Deleted));
        assert_eq!((gone.hunks[0].before.clone(), gone.hunks[0].after.clone()), (0..2, 0..0));
        assert_eq!((picture.path.as_str(), picture.hunks.len()), ("pic.png", 0));
    }
}
