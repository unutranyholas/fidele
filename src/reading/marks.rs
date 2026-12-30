//! Prints of everything read in any checkout, one per line of a file that is only ever added to: a forgotten one is a
//! line too, with a mark before it.

use super::prints::{Known, Print};
use anyhow::{Context as _, Result};
use std::collections::{HashSet, VecDeque};
use std::fs::{File, OpenOptions};
use std::io::{ErrorKind, Seek as _, SeekFrom, Write as _};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

/// Before a print that is forgotten; prints have no such character.
const FORGOTTEN: char = '!';

/// How many `mark_all` can be taken back, one after another, until the window closes.
const UNDOABLE: usize = 20;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mark {
    Read,
    Unread,
}

struct Change {
    prints: Vec<Print>,
    mark: Mark,
}

/// Other programs add to the file too: what they wrote is taken in before every answer.
pub struct ReadMarks {
    file: PathBuf,
    /// Held while the file is written: one change at a time.
    marks: Mutex<Marks>,
}

#[derive(Default)]
struct Marks {
    known: Arc<Known>,
    /// Bytes of the file that `known` has.
    taken: u64,
    history: VecDeque<Change>,
}

impl ReadMarks {
    pub fn in_file(file: PathBuf) -> Self {
        Self { file, marks: Mutex::default() }
    }

    pub fn known(&self) -> Result<Arc<Known>> {
        let mut marks = self.marks.lock().unwrap();
        self.take_in(&mut marks)?;
        Ok(marks.known.clone())
    }

    /// Whether any print was new.
    pub fn add(&self, prints: Vec<Print>) -> Result<bool> {
        let changed = self.write(&mut self.marks.lock().unwrap(), prints, Mark::Read)?;
        Ok(!changed.is_empty())
    }

    /// Marks all of something at once, which `undo` takes back; whether that changed anything.
    pub fn mark_all(&self, prints: Vec<Print>, mark: Mark) -> Result<bool> {
        let mut marks = self.marks.lock().unwrap();
        let prints = self.write(&mut marks, prints, mark)?;

        if prints.is_empty() {
            return Ok(false);
        }

        marks.history.push_back(Change { prints, mark });

        if marks.history.len() > UNDOABLE {
            marks.history.pop_front();
        }

        Ok(true)
    }

    /// Takes back the last `mark_all`: only what it changed, so what was read before it stays read.
    pub fn undo(&self) -> Result<bool> {
        let mut marks = self.marks.lock().unwrap();

        let Some(last) = marks.history.back() else {
            return Ok(false);
        };

        let back = match last.mark {
            Mark::Read => Mark::Unread,
            Mark::Unread => Mark::Read,
        };

        let prints = last.prints.clone();
        self.write(&mut marks, prints, back)?;
        marks.history.pop_back();
        Ok(true)
    }

    /// Gives only the prints it changed.
    fn write(&self, marks: &mut Marks, prints: Vec<Print>, mark: Mark) -> Result<Vec<Print>> {
        self.take_in(marks)?;
        let mut seen = HashSet::new();

        let changed: Vec<_> = prints
            .into_iter()
            .filter(|print| marks.known.contains(print) != (mark == Mark::Read) && seen.insert(*print))
            .collect();

        if changed.is_empty() {
            return Ok(changed);
        }

        let lines: String = changed
            .iter()
            .map(|print| match mark {
                Mark::Read => format!("{print}\n"),
                Mark::Unread => format!("{FORGOTTEN}{print}\n"),
            })
            .collect();

        if let Some(folder) = self.file.parent() {
            std::fs::create_dir_all(folder)?;
        }

        // In one piece, so that another program's lines don't come between.
        OpenOptions::new().append(true).create(true).open(&self.file)?.write_all(lines.as_bytes())?;
        self.take_in(marks)?;
        Ok(changed)
    }

    fn take_in(&self, marks: &mut Marks) -> Result<()> {
        let added = self.added_after(marks.taken).with_context(|| format!("{}", self.file.display()))?;

        // Another program may be in the middle of its last line.
        let Some(end) = added.iter().rposition(|byte| *byte == b'\n') else {
            return Ok(());
        };

        let known = Arc::make_mut(&mut marks.known);

        for line in String::from_utf8_lossy(&added[..end]).lines() {
            if let Some(print) = line.strip_prefix(FORGOTTEN).and_then(Print::parse) {
                known.remove(&print);
            } else if let Some(print) = Print::parse(line) {
                known.insert(print);
            }
        }

        marks.taken += end as u64 + 1;
        Ok(())
    }

    fn added_after(&self, taken: u64) -> std::io::Result<Vec<u8>> {
        let mut added = Vec::new();

        match File::open(&self.file) {
            Ok(mut file) => {
                file.seek(SeekFrom::Start(taken))?;
                std::io::copy(&mut file, &mut added)?;
            }
            Err(error) if error.kind() == ErrorKind::NotFound => {}
            Err(error) => return Err(error),
        }

        Ok(added)
    }
}

#[cfg(test)]
mod tests {
    use super::{Mark, ReadMarks};
    use crate::reading::prints::Print;
    use std::io::Write as _;

    #[test]
    fn what_another_program_adds_is_taken_in_once_its_line_is_whole() -> anyhow::Result<()> {
        let folder = tempfile::tempdir()?;
        let path = folder.path().join("deep/read");
        let marks = ReadMarks::in_file(path.clone());
        let prints = ["3u5sF-HiaLXx", "gTiH8wcDLz1f"].map(|text| Print::parse(text).expect("it is a print"));
        let is_known = || marks.known().map(|known| prints.map(|print| known.contains(&print)));

        marks.add(vec![prints[0]])?;
        let mut other = std::fs::OpenOptions::new().append(true).open(&path)?;
        other.write_all(b"gTiH8wc")?;
        assert_eq!(is_known()?, [true, false]);
        other.write_all(b"DLz1f\n!3u5sF-HiaLXx\n")?;
        assert_eq!(is_known()?, [false, true]);

        assert!(!marks.mark_all(vec![prints[1]], Mark::Read)?);
        assert_eq!(std::fs::read_to_string(path)?, "3u5sF-HiaLXx\ngTiH8wcDLz1f\n!3u5sF-HiaLXx\n");
        Ok(())
    }
}
