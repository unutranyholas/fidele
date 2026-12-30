//! What a doc says of itself at its top, between two lines of dashes.

use super::layers::Layer;
use super::problems::Unreadable;
use indexmap::IndexMap;
use serde::Deserialize;

#[derive(Debug, Default, Deserialize)]
pub struct Front {
    pub title: Option<String>,
    /// Stands before every path in `layers`.
    pub base: Option<String>,
    /// Folders and files of each layer, the top one first.
    layers: Option<IndexMap<String, Paths>>,
}

#[derive(Debug, Deserialize)]
#[serde(untagged)]
enum Paths {
    Spaced(String),
    Listed(Vec<String>),
}

impl Front {
    pub fn read(yaml: &str) -> Result<Self, Unreadable> {
        // Otherwise a path `y` in a list is a boolean.
        let options = serde_saphyr::options! { strict_booleans: true };

        match serde_saphyr::from_str_with_options::<Option<Self>>(yaml, options) {
            Ok(front) => Ok(front.unwrap_or_default()),
            Err(error) => Err(unreadable(error.without_snippet())),
        }
    }

    pub fn base(&self) -> &str {
        self.base.as_deref().unwrap_or_default()
    }

    pub fn layers(&self) -> Vec<Layer> {
        let from_root = |path: &str| format!("{}{path}", self.base());

        let paths_of = |paths: &Paths| match paths {
            Paths::Spaced(paths) => paths.split_whitespace().map(from_root).collect(),
            Paths::Listed(paths) => paths.iter().map(|path| from_root(path)).collect(),
        };

        let layers = self.layers.iter().flatten();
        layers.map(|(name, paths)| Layer { name: name.clone(), paths: paths_of(paths) }).collect()
    }
}

fn unreadable(error: &serde_saphyr::Error) -> Unreadable {
    let problem = error.to_string();

    match error.location() {
        Some(location) => {
            let place = format!(" at line {}, column {}", location.line(), location.column());
            // The first line of the doc is the one of dashes.
            Unreadable { line: location.line() as usize + 1, problem: problem.replace(&place, "") }
        }
        None => Unreadable { line: 1, problem },
    }
}
