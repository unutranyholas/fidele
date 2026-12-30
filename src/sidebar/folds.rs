//! Folders the reader folded or opened, kept between runs; the others are as the tree has them at first.

use crate::state::Kept;
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

pub struct Folds {
    all: All,
    name: String,
    kept: Kept,
}

#[derive(Default, Serialize, Deserialize)]
struct All {
    folded: BTreeSet<String>,
    opened: BTreeSet<String>,
}

impl Folds {
    /// Each tree has its own, by its name.
    pub fn of(tree: &str, kept: Kept) -> Self {
        let name = format!("folds-{tree}");
        Self { all: kept.get(&name).unwrap_or_default(), name, kept }
    }

    pub fn is_open(&self, folder: &str, at_first: bool) -> bool {
        self.all.opened.contains(folder) || (at_first && !self.all.folded.contains(folder))
    }

    pub fn set(&mut self, folders: impl IntoIterator<Item = String>, open: bool) {
        let All { folded, opened } = &mut self.all;
        let (from, to) = if open { (folded, opened) } else { (opened, folded) };

        for folder in folders {
            from.remove(&folder);
            to.insert(folder);
        }

        self.kept.set(&self.name, &self.all);
    }
}
