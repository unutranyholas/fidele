//! What is wrong with a doc.

use super::ReadDoc;
use super::markdown::FoundTag;
use crate::api::BrokenLink;
use crate::docs::doc::{Anchor, Fact};
use std::fmt;

const KNOWN: [&str; 5] = ["Code", "Lines", "Upward", "Columns", "Column"];

/// Why nothing of a doc can be shown.
#[derive(Debug)]
pub struct Unreadable {
    pub line: usize,
    pub problem: String,
}

impl fmt::Display for Unreadable {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.problem)
    }
}

impl std::error::Error for Unreadable {}

/// Of a doc that can't be read.
pub fn broken_doc(name: &str, error: &anyhow::Error) -> BrokenLink {
    let line = error.downcast_ref::<Unreadable>().map_or(1, |unreadable| unreadable.line);
    BrokenLink { doc: name.to_owned(), line, problem: format!("{error:#}") }
}

impl ReadDoc {
    pub fn problems(&self) -> Vec<BrokenLink> {
        let broken = |line, problem| BrokenLink { doc: self.entry.name.clone(), line, problem };

        let diagrams = self.diagram_links.values().filter_map(|(line, link)| {
            let problem = problem_of(&link.path, &link.anchor)?;
            Some(broken(*line, format!("diagram: {problem}")))
        });

        let tags =
            self.tags.iter().filter_map(|found| Some(broken(found.start.line, self.problem_with(found)?)));

        diagrams.chain(tags).collect()
    }

    fn problem_with(&self, FoundTag { tag, start }: &FoundTag) -> Option<String> {
        let path = tag.attribute("path").unwrap_or_default();
        let anchor = self.doc.anchors.get(&start.offset);

        if let Some(problem) = anchor.and_then(|anchor| problem_of(path, anchor)) {
            return Some(problem);
        }

        if let Some(Fact::Error { message }) = self.doc.facts.get(&start.offset) {
            return Some(message.clone());
        }

        if self.doc.stale.contains_key(&start.offset) {
            let find = tag.attribute("find").unwrap_or_default();
            return Some(format!("{path}: the code under \"{find}\" changed since the doc was saved"));
        }

        let name = tag.name.as_deref().unwrap_or_default();
        (!KNOWN.contains(&name)).then(|| format!("unknown tag <{name}>"))
    }
}

fn problem_of(path: &str, anchor: &Anchor) -> Option<String> {
    match anchor {
        Anchor::Found { .. } => None,
        Anchor::NoFile => Some(format!("{path}: file is gone")),
        Anchor::NoMatch { text } => Some(format!("{path}: \"{text}\" not found")),
    }
}
