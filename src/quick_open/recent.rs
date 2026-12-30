//! Files that were in the front window, the last one first, kept between runs.

use crate::state::Kept;

const KEPT: &str = "recent-files";
const MOST: usize = 20;

pub struct Recent {
    paths: Vec<String>,
    kept: Kept,
}

impl Recent {
    pub fn new(kept: Kept) -> Self {
        Self { paths: kept.get(KEPT).unwrap_or_default(), kept }
    }

    pub fn paths(&self) -> &[String] {
        &self.paths
    }

    pub fn add(&mut self, path: &str) {
        self.paths.retain(|each| each != path);
        self.paths.insert(0, path.to_owned());
        self.paths.truncate(MOST);
        self.kept.set(KEPT, &self.paths);
    }
}
