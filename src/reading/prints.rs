//! Lines of code as prints of every three neighbouring ones, blank lines and indentation aside. Three, because one line,
//! like `}`, is the same everywhere; three say which code it is, in whatever file it stands.

use crate::api::Progress;
use base64::Engine as _;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use sha1_smol::Sha1;
use std::collections::HashSet;
use std::fmt;
use std::ops::Range;

/// The file of read marks holds these: a change here, or to what is hashed, makes everything unread.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Print([u8; 9]);

pub type Known = HashSet<Print>;

/// The prints a line with text is in. It is read when one of them is known.
pub type LinePrints = Vec<Print>;

/// Consecutive lines of a text: a whole file, or what one hunk of a diff shows of one side of it.
#[derive(Clone, Debug)]
pub struct Stretch<'a> {
    pub lines: Vec<&'a str>,
    /// Number of the first line.
    pub from: usize,
    pub starts_file: bool,
    pub ends_file: bool,
}

/// Code that is in the text, and code seen being taken out: reading a function doesn't mean its deletion was noticed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Side {
    Present,
    Removed,
}

#[derive(Clone, Debug)]
pub struct Prints {
    /// Of all lines, blank ones too.
    numbers: Range<usize>,
    /// Numbers of the lines with text; the file's start and end stand among them without one.
    row: Vec<Option<usize>>,
    /// Each of three neighbours in the row, beginning with the one at the same place.
    windows: Vec<Print>,
}

impl<'a> Stretch<'a> {
    pub fn whole_file(text: &'a str) -> Self {
        Self { lines: text.split('\n').collect(), from: 1, starts_file: true, ends_file: true }
    }
}

impl Print {
    fn of(side: Side, three: &[&str]) -> Self {
        let mut hash = Sha1::new();

        hash.update(match side {
            Side::Present => b"present",
            Side::Removed => b"removed",
        });

        for line in three {
            hash.update(b"\n");
            hash.update(line.as_bytes());
        }

        Self(*hash.digest().bytes().first_chunk().expect("a SHA-1 is longer than a print"))
    }

    /// From its line in the file of read marks.
    pub fn parse(line: &str) -> Option<Self> {
        URL_SAFE_NO_PAD.decode(line).ok()?.try_into().ok().map(Self)
    }
}

impl fmt::Display for Print {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&URL_SAFE_NO_PAD.encode(self.0))
    }
}

impl Prints {
    pub fn of(stretch: &Stretch<'_>, side: Side) -> Self {
        let numbers = stretch.from..stretch.from + stretch.lines.len();
        let filled = numbers.clone().zip(&stretch.lines).map(|(number, line)| (Some(number), trimmed(line)));

        let row = stretch
            .starts_file
            .then_some((None, "\0start"))
            .into_iter()
            .chain(filled.filter(|(_, text)| !text.is_empty()))
            .chain(stretch.ends_file.then_some((None, "\0end")));

        let (row, texts): (Vec<_>, Vec<_>) = row.unzip();
        let windows = texts.windows(3).map(|three| Print::of(side, three)).collect();

        Self { numbers, row, windows }
    }

    /// Lines with text, by their number.
    pub fn lines(&self) -> impl Iterator<Item = (usize, &[Print])> {
        self.row.iter().enumerate().filter_map(|(at, number)| {
            let windows = at.saturating_sub(2)..self.windows.len().min(at + 1);
            Some(((*number)?, self.windows.get(windows)?))
        })
    }

    /// Lines that are read; a blank line goes with the line above it.
    pub fn read_lines(&self, known: &Known) -> Vec<usize> {
        let mut with_text = self.lines().peekable();
        let mut is_read = with_text.peek().is_some_and(|(_, line)| is_known(line, known));

        let read = self.numbers.clone().filter(|number| {
            if let Some((_, line)) = with_text.next_if(|(next, _)| next == number) {
                is_read = is_known(line, known);
            }

            is_read
        });

        read.collect()
    }

    /// Prints that become known when these lines are read on top of what already was.
    pub fn learned(&self, known: &Known, lines: &[usize]) -> Vec<Print> {
        let read: HashSet<_> = self.read_lines(known).into_iter().chain(lines.iter().copied()).collect();
        let is_learned = |three: &[Option<usize>]| three.iter().flatten().all(|number| read.contains(number));

        let learned = self.windows.iter().zip(self.row.windows(3));

        learned
            .filter(|(print, three)| !known.contains(print) && is_learned(three))
            .map(|(print, _)| *print)
            .collect()
    }
}

fn is_known(line: &[Print], known: &Known) -> bool {
    line.iter().any(|print| known.contains(print))
}

pub fn progress_of<'a>(lines: impl IntoIterator<Item = &'a [Print]>, known: &Known) -> Progress {
    lines.into_iter().fold(Progress::default(), |Progress { seen, total }, line| Progress {
        seen: seen + usize::from(is_known(line, known)),
        total: total + 1,
    })
}

/// As JavaScript trims, which made the prints that are there: it takes off a byte order mark and leaves U+0085.
fn trimmed(line: &str) -> &str {
    line.trim_matches(|letter: char| letter == '\u{feff}' || (letter.is_whitespace() && letter != '\u{85}'))
}

#[cfg(test)]
mod tests {
    use super::{Known, Print, Prints, Side, Stretch};
    use crate::diffs::changed::sides_of;
    use crate::diffs::patch::{Kind, parse};

    fn file(text: &str) -> Prints {
        Prints::of(&Stretch::whole_file(text), Side::Present)
    }

    /// Words are lines: `_` stands for indentation, `~` for a blank line.
    fn present(words: &str) -> Prints {
        file(&words.replace(' ', "\n").replace('_', "  ").replace('~', ""))
    }

    fn reading(lines: &str, numbers: &[usize]) -> impl Fn(&str) -> Vec<usize> {
        let known: Known = present(lines).learned(&Known::new(), numbers).into_iter().collect();

        move |other| present(other).read_lines(&known)
    }

    #[test]
    fn an_edit_makes_only_its_own_line_unread_with_its_neighbours_kept_by_the_lines_on_their_other_side() {
        let read = reading("a b c d e f g", &[1, 2, 3, 4, 5, 6, 7]);
        assert_eq!(read("a b c D e f g"), [1, 2, 3, 5, 6, 7]);
        assert_eq!(read("a b c new d e f g"), [1, 2, 3, 5, 6, 7, 8]);
    }

    #[test]
    fn code_stays_read_in_another_file_at_another_depth_and_with_other_blank_lines() {
        let read = reading("x f1 f2 f3 f4 y", &[2, 3, 4, 5]);
        assert_eq!(read("q r _f1 ~ _f2 _f3 _f4 s"), [3, 4, 5, 6, 7]);
    }

    #[test]
    fn a_line_that_is_everywhere_isnt_read_because_it_was_read_once() {
        assert!(reading("f a }", &[1, 2, 3])("g b } h c }").is_empty());
    }

    #[test]
    fn lines_read_one_screen_after_another_join_up_and_short_files_can_be_read() {
        let file = present("a b c d e f");
        let mut known: Known = file.learned(&Known::new(), &[1, 2, 3]).into_iter().collect();
        assert_eq!(file.read_lines(&known), [1, 2, 3]);
        known.extend(file.learned(&known, &[4]));
        assert_eq!(file.read_lines(&known), [1, 2, 3, 4]);
        assert_eq!(reading("a", &[1])("a"), [1]);
    }

    const PATCH: &str = "\
diff --git a/src/a.ts b/src/b.ts
similarity index 80%
rename from src/a.ts
rename to src/b.ts
--- a/src/a.ts
+++ b/src/b.ts
@@ -10,5 +10,5 @@ function f() {
 one
 two
--- old
+++ new
 three
 four
@@ -40 +40,2 @@
 end
+more
\\ No newline at end of file
diff --git a/gone.ts b/gone.ts
deleted file mode 100644
--- a/gone.ts
+++ /dev/null
@@ -1,2 +0,0 @@
-x
-y
diff --git a/logo.png b/logo.png
Binary files a/logo.png and b/logo.png differ
";

    #[test]
    fn a_patch_gives_each_sides_lines_with_their_numbers_also_when_they_look_like_file_headers() {
        let files = parse(PATCH);

        let [renamed, gone, picture] = &*files else {
            panic!("{files:?}");
        };

        assert!(picture.hunks.is_empty());
        assert_eq!(renamed.path, "src/b.ts");

        let [first, second] = &*renamed.hunks else {
            panic!("{renamed:?}");
        };

        let [after, before] = sides_of(renamed, first, false);
        assert_eq!((after.changed, before.changed), (vec![12], vec![12]));
        assert_eq!(after.stretch.from, 10);
        assert_eq!(after.stretch.lines, ["one", "two", "++ new", "three", "four"]);
        assert_eq!(before.stretch.lines, ["one", "two", "-- old", "three", "four"]);

        let [after, before] = sides_of(renamed, second, false);
        assert_eq!((after.changed, before.changed), (vec![41], vec![]));
        assert_eq!((after.stretch.from, after.stretch.ends_file), (40, false));
        assert_eq!(after.stretch.lines, ["end", "more"]);

        assert_eq!((gone.path.as_str(), gone.kind), ("gone.ts", Kind::Deleted));
        let [_, before] = sides_of(gone, &gone.hunks[0], false);
        assert_eq!(before.changed, [1, 2]);
        assert!(before.stretch.starts_file && before.stretch.ends_file);
    }

    #[test]
    fn reading_a_hunk_makes_those_lines_read_in_the_file_but_a_deletion_is_read_only_as_a_deletion() {
        let files = parse(PATCH);
        let [after, before] = sides_of(&files[0], &files[0].hunks[0], false);

        let learned =
            |stretch, side, known: &Known, lines: &[usize]| Prints::of(stretch, side).learned(known, lines);

        let nothing = Known::new();
        let all = [10, 11, 12, 13, 14];

        let known: Known = learned(&after.stretch, Side::Present, &nothing, &all)
            .into_iter()
            .chain(learned(&before.stretch, Side::Present, &nothing, &all))
            .collect();

        assert_eq!(file("zero\none\ntwo\n++ new\nthree\nfour\nfive").read_lines(&known), [2, 3, 4, 5, 6]);
        let removed = Prints::of(&before.stretch, Side::Removed);
        assert!(removed.read_lines(&known).is_empty());
        let known: Known = removed.learned(&known, &[11, 12, 13]).into_iter().collect();
        assert_eq!(removed.read_lines(&known), [11, 12, 13]);
    }

    /// Another print here would make everything unread that Ihar has read.
    #[test]
    fn prints_are_those_of_the_typescript_server() {
        let text = "\u{feff}\tconst größe = 1;\u{85}\r\n\n\u{a0}}\n";

        let written = |side| {
            let prints = Prints::of(&Stretch::whole_file(text), side);
            prints.windows.iter().map(ToString::to_string).collect::<Vec<_>>()
        };

        assert_eq!(written(Side::Present), ["3u5sF-HiaLXx", "gTiH8wcDLz1f"]);
        assert_eq!(written(Side::Removed), ["DFUrAlB9arQ6", "JrgR-CynJA1M"]);
        assert_eq!(
            Print::parse("3u5sF-HiaLXx").map(|print| print.to_string()).as_deref(),
            Some("3u5sF-HiaLXx")
        );
    }
}
