use crate::checkout::Checkout;
use anyhow::Result;
use std::collections::HashSet;

/// The checkout's files when they were last asked for.
pub struct Listed {
    pub files: HashSet<String>,
    /// Folders git ignores, each with a slash at its end: builds write there all the time.
    ignored: HashSet<String>,
}

impl Listed {
    pub fn of(checkout: &Checkout) -> Result<Self> {
        let (files, ignored) = rayon::join(|| checkout.files(), || checkout.ignored_folders());
        Ok(Self { files: files?.into_iter().collect(), ignored: ignored?.into_iter().collect() })
    }

    pub fn ignores(&self, path: &str) -> bool {
        let slashes = path.match_indices('/');
        slashes.filter_map(|(at, _)| path.get(..=at)).any(|folder| self.ignored.contains(folder))
    }

    /// Files that are in only one of the two lists.
    pub fn differing<'a>(&'a self, other: &'a Self) -> impl Iterator<Item = &'a String> {
        self.files.symmetric_difference(&other.files)
    }
}
