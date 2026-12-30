//! The folder with the code, and git in it.

pub mod address;
#[cfg(test)]
pub mod fixture;
mod git;
mod worktrees;

use anyhow::{Context as _, Result, bail};
use std::io::ErrorKind;
use std::path::{MAIN_SEPARATOR, Path, PathBuf};
use std::sync::Arc;

/// Fidele's own folder in a checkout: comments, docs and what belongs to them.
const NOTES: &str = ".reading/";

const SHOWN_ENDINGS: &[&str] = &[
    "ts", "tsx", "js", "jsx", "mts", "mjs", "cts", "cjs", "json", "jsonc", "json5", "css", "sass", "scss",
    "less", "md", "mdx", "yml", "yaml", "toml", "htm", "html", "xml", "svelte", "vue", "astro", "graphql",
    "gql", "proto", "sql", "sh", "bash", "zsh", "fish", "py", "rb", "go", "rs", "java", "kt", "kts", "swift",
    "m", "mm", "c", "h", "cc", "cpp", "hpp", "cs", "fs", "php", "scala", "clj", "ex", "exs", "erl", "hs",
    "ml", "dart", "zig", "lua", "r", "jl", "nix", "tf", "gradle",
];

const SHOWN_NAMES: &[&str] = &["Dockerfile", "Makefile"];

#[derive(Clone, Debug)]
pub struct Checkout {
    root: Arc<Path>,
}

impl Checkout {
    pub fn at(root: impl AsRef<Path>) -> Self {
        Self { root: root.as_ref().into() }
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    pub fn notes(&self) -> PathBuf {
        self.root.join(NOTES)
    }

    /// The text of a file, or none when the checkout has no such file.
    pub fn find(&self, path: &str) -> Result<Option<String>> {
        let Ok(tidy) = inside(path) else {
            return Ok(None);
        };

        match std::fs::read(self.root.join(tidy)) {
            Ok(bytes) => Ok(Some(text_of(bytes))),
            Err(error) if error.kind() == ErrorKind::NotFound => Ok(None),
            Err(error) => Err(error).with_context(|| format!("{path} can't be read")),
        }
    }
}

/// Of the types Fidele shows, and not its own.
pub fn is_shown(path: &str) -> bool {
    let name = path.rsplit('/').next().unwrap_or(path);
    let ending = name.rsplit_once('.').map(|(_, ending)| ending);

    !path.starts_with(NOTES)
        && (SHOWN_NAMES.contains(&name) || ending.is_some_and(|ending| SHOWN_ENDINGS.contains(&ending)))
}

/// With the slashes that git and TypeScript have on every system.
pub fn slashed(path: &Path) -> Option<String> {
    Some(path.to_str()?.replace(MAIN_SEPARATOR, "/"))
}

/// A path from the checkout's root, tidied; one that leads outside is refused.
pub fn inside(path: &str) -> Result<String> {
    let mut tidy = Vec::new();

    for part in path.split('/') {
        match part {
            "" | "." => {}
            ".." if tidy.pop().is_none() => bail!("{path} is outside the checkout"),
            ".." => {}
            part => tidy.push(part),
        }
    }

    if path.starts_with('/') {
        bail!("{path} is outside the checkout");
    }

    Ok(tidy.join("/"))
}

/// As JavaScript decodes bytes: snapshots of docs were made from such texts.
fn text_of(bytes: Vec<u8>) -> String {
    let text = String::from_utf8(bytes)
        .unwrap_or_else(|error| String::from_utf8_lossy(error.as_bytes()).into_owned());

    match text.strip_prefix('\u{feff}') {
        Some(rest) => rest.to_owned(),
        None => text,
    }
}
