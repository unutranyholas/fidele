//! Which lines of the checkout's files were read.

use super::prints::{Known, LinePrints, Print, Prints, Side, Stretch, progress_of};
use super::text_version;
use crate::api::{Progress, SeenLines};
use crate::checkout::Checkout;
use anyhow::Result;
use rayon::prelude::*;
use std::collections::HashMap;
use std::sync::{Arc, Mutex};

pub struct Files {
    checkout: Checkout,
    /// As they were last read, by path.
    printed: Mutex<HashMap<String, Arc<PrintedFile>>>,
}

struct PrintedFile {
    text: String,
    prints: Prints,
}

impl Files {
    pub fn of(checkout: Checkout) -> Self {
        Self { checkout, printed: Mutex::default() }
    }

    /// The lines of one file that were read, numbered as in the text of `version`.
    pub fn seen(&self, path: &str, known: &Known) -> Result<SeenLines> {
        Ok(match self.at(path)? {
            Some(file) => {
                SeenLines { version: text_version(&file.text), lines: file.prints.read_lines(known) }
            }
            None => SeenLines { version: text_version(""), lines: Vec::new() },
        })
    }

    /// Prints that become known when lines of a file are read. Nothing when the file changed since the window showed it:
    /// the line numbers belong to the old text.
    pub fn learned(&self, path: &str, seen: &SeenLines, known: &Known) -> Result<Vec<Print>> {
        let file = self.at(path)?.filter(|file| text_version(&file.text) == seen.version);
        Ok(file.map(|file| file.prints.learned(known, &seen.lines)).unwrap_or_default())
    }

    /// By path; files that are gone are left out.
    pub fn progress(&self, paths: &[String], known: &Known) -> Result<HashMap<String, Progress>> {
        let count = |path: &String| {
            let file = self.at(path)?;
            Ok(file.map(|file| (path.clone(), progress_of(file.prints.lines().map(|(_, line)| line), known))))
        };

        paths.par_iter().filter_map(|path| count(path).transpose()).collect()
    }

    /// All lines with text of these files.
    pub fn printed(&self, paths: &[String]) -> Result<Vec<LinePrints>> {
        let files: Vec<_> = paths.par_iter().map(|path| self.at(path)).collect::<Result<_>>()?;
        let lines = files.iter().flatten().flat_map(|file| file.prints.lines());

        Ok(lines.map(|(_, line)| line.to_vec()).collect())
    }

    fn at(&self, path: &str) -> Result<Option<Arc<PrintedFile>>> {
        let Some(text) = self.checkout.find(path)? else {
            return Ok(None);
        };

        let before = self.printed.lock().unwrap().get(path).cloned();

        if let Some(before) = before.filter(|before| before.text == text) {
            return Ok(Some(before));
        }

        let prints = Prints::of(&Stretch::whole_file(&text), Side::Present);
        let now = Arc::new(PrintedFile { text, prints });
        self.printed.lock().unwrap().insert(path.to_owned(), now.clone());
        Ok(Some(now))
    }
}
