//! Docs that agents write: markdown files with tags that lead to the code and count it. Tags are never run, only their
//! literal attributes are read.

mod diagrams;
mod facts;
pub mod find_lines;
mod front;
mod layers;
mod markdown;
mod nodes;
mod problems;
mod snapshots;

use crate::api::{BrokenLink, DocEntry};
use crate::checkout::Checkout;
use crate::docs::doc::{Anchor, Diagram, DiagramAsked, DiagramLink, Doc, Offset};
use anyhow::{Context as _, Result};
use diagrams::Diagrams;
use facts::facts_in;
use find_lines::find_lines;
use front::Front;
use indexmap::IndexMap;
pub use markdown::FoundDiagram;
use markdown::{DiagramTarget, FoundTag, Markdown};
use problems::broken_doc;
use rayon::prelude::*;
use snapshots::Snapshots;
use std::collections::HashMap;
use std::io::ErrorKind;

/// In the checkout.
const FOLDER: &str = ".reading/docs";

pub struct Docs {
    checkout: Checkout,
    snapshots: Snapshots,
    diagrams: Diagrams,
}

/// A doc with what is kept of it here only, to tell what is wrong with it.
struct ReadDoc {
    entry: DocEntry,
    doc: Doc,
    tags: Vec<FoundTag>,
    diagrams: Vec<FoundDiagram>,
    /// By where they lead, with the line their diagram starts on.
    diagram_links: IndexMap<String, (usize, DiagramLink)>,
}

/// The diagrams of a doc, and where their links lead.
pub struct Drawable {
    pub diagrams: Vec<FoundDiagram>,
    pub links: HashMap<String, DiagramLink>,
}

/// A `<Code>` that leads to code, or should.
struct Link {
    offset: Offset,
    /// What tells it from others in its doc, wherever it stands.
    key: String,
    /// None for a whole file that is there.
    anchor: Option<Anchor>,
    /// The lines it leads to.
    text: Option<String>,
}

impl Docs {
    pub fn of(checkout: Checkout) -> Self {
        Self { snapshots: Snapshots::of(&checkout), checkout, diagrams: Diagrams::default() }
    }

    pub fn make_folder(&self) -> std::io::Result<()> {
        std::fs::create_dir_all(self.checkout.root().join(FOLDER))
    }

    /// Reads every doc in full, which records the code under the links of those that were saved. One that can't be read
    /// is named after its file.
    pub fn list(&self) -> Result<Vec<DocEntry>> {
        let entry = |name: String| match self.doc(&name) {
            Ok(read) => read.entry,
            Err(_) => DocEntry { title: without_number(&name).to_owned(), name },
        };

        Ok(self.names()?.into_iter().map(entry).collect())
    }

    pub fn read(&self, name: &str) -> Result<Doc, BrokenLink> {
        self.doc(name).map(|read| read.doc)
    }

    /// Docs that can't be read, diagrams that can't be drawn, links whose file or text is gone, and facts that can't be
    /// counted, for the agent to fix.
    pub fn broken(&self) -> Result<Vec<BrokenLink>> {
        let mut broken = Vec::new();

        for name in self.names()? {
            match self.doc(&name) {
                Ok(read) => {
                    broken.extend(self.undrawn(&read)?);
                    broken.extend(read.problems());
                }
                Err(problem) => broken.push(problem),
            }
        }

        Ok(broken)
    }

    fn undrawn(&self, ReadDoc { entry, diagrams, .. }: &ReadDoc) -> Result<Vec<BrokenLink>> {
        let mut undrawn = Vec::new();

        for FoundDiagram { text, line } in diagrams {
            // Whether it can be drawn doesn't depend on letters or room.
            let asked = DiagramAsked {
                text: text.clone(),
                font_size: 16.,
                max_width: f32::MAX,
                letters: HashMap::new(),
            };

            if let Diagram::Failed { problem } = self.draw(&asked)? {
                let words: Vec<_> = problem.split_whitespace().collect();
                let problem = format!("diagram: {}", words.join(" "));
                undrawn.push(BrokenLink { doc: entry.name.clone(), line: *line, problem });
            }
        }

        Ok(undrawn)
    }

    pub fn drawable(&self, name: &str) -> Result<Drawable> {
        let ReadDoc { doc, diagrams, .. } = self.parsed(name)?;
        Ok(Drawable { diagrams, links: doc.links })
    }

    pub fn draw(&self, asked: &DiagramAsked) -> Result<Diagram> {
        self.diagrams.draw(asked)
    }

    /// Files that docs link as a whole: such a link shows how much of the file was read. Docs that can't be read show no
    /// links.
    pub fn linked_files(&self) -> Result<Vec<String>> {
        let mut files = Vec::new();

        for name in self.names()? {
            let Ok(markdown) = Markdown::parse(&self.source(&name)?) else {
                continue;
            };

            let tags = markdown.tags();

            let whole =
                tags.iter().filter(|FoundTag { tag, .. }| tag.is("Code") && tag.attribute("find").is_none());

            files.extend(
                whole.filter_map(|FoundTag { tag, .. }| tag.attribute("path").map(ToOwned::to_owned)),
            );
        }

        Ok(files)
    }

    fn names(&self) -> Result<Vec<String>> {
        let mut names = Vec::new();

        let entries = match std::fs::read_dir(self.checkout.root().join(FOLDER)) {
            Err(error) if error.kind() == ErrorKind::NotFound => return Ok(names),
            entries => entries?,
        };

        for entry in entries {
            if let Some(name) = entry?.file_name().to_string_lossy().strip_suffix(".md") {
                names.push(name.to_owned());
            }
        }

        names.sort_unstable();
        Ok(names)
    }

    fn source(&self, name: &str) -> Result<String> {
        self.checkout.find(&path_of(name))?.with_context(|| format!("No doc {name}"))
    }

    fn doc(&self, name: &str) -> Result<ReadDoc, BrokenLink> {
        self.parsed(name).map_err(|error| broken_doc(name, &error))
    }

    fn parsed(&self, name: &str) -> Result<ReadDoc> {
        let source = self.source(name)?;
        let markdown = Markdown::parse(&source)?;
        let front = Front::read(markdown.front())?;
        let tags = markdown.tags();

        let links: Vec<_> =
            tags.par_iter().filter_map(|found| self.link(found).transpose()).collect::<Result<_>>()?;

        let diagrams = markdown.diagrams();
        let targets = diagrams.iter().flat_map(FoundDiagram::targets).collect();
        let diagram_links = self.diagram_links(targets)?;

        let doc = Doc {
            path: path_of(name),
            tree: markdown.tree(),
            stale: self.snapshots.stale(name, &source, &links)?,
            facts: facts_in(&tags, &front, &self.checkout)?,
            anchors: links.into_iter().filter_map(|link| Some((link.offset, link.anchor?))).collect(),
            links: diagram_links.iter().map(|(href, (_, link))| (href.clone(), link.clone())).collect(),
        };

        let entry = DocEntry {
            name: name.to_owned(),
            title: front.title.unwrap_or_else(|| without_number(name).to_owned()),
        };

        Ok(ReadDoc { entry, doc, tags, diagrams, diagram_links })
    }

    fn link(&self, FoundTag { tag, start }: &FoundTag) -> Result<Option<Link>> {
        let Some(path) = tag.attribute("path").filter(|_| tag.is("Code")) else {
            return Ok(None);
        };

        let (find, to) = (tag.attribute("find"), tag.attribute("to"));
        let key = [path, find.unwrap_or_default(), to.unwrap_or_default()].join("\n");
        let link = |anchor, text| Ok(Some(Link { offset: start.offset, key, anchor, text }));

        let Some(find) = find else {
            let exists = self.checkout.root().join(path.trim_start_matches('/')).exists();
            return link((!exists).then_some(Anchor::NoFile), None);
        };

        let Some(code) = self.checkout.find(path)? else {
            return link(Some(Anchor::NoFile), None);
        };

        let anchor = find_lines(&code, find, to);

        let text = if let Anchor::Found { lines: (first, last) } = anchor {
            let lines: Vec<_> = code.split('\n').skip(first - 1).take(last + 1 - first).collect();
            Some(lines.join("\n"))
        } else {
            None
        };

        link(Some(anchor), text)
    }

    fn diagram_links(&self, targets: Vec<DiagramTarget>) -> Result<IndexMap<String, (usize, DiagramLink)>> {
        let mut links = IndexMap::new();

        for DiagramTarget { href, path, find, line } in targets {
            let anchor = match (self.checkout.find(&path)?, find) {
                (None, _) => Anchor::NoFile,
                (Some(_), None) => Anchor::Found { lines: (1, 1) },
                (Some(code), Some(find)) => find_lines(&code, &find, None),
            };

            links.insert(href, (line, DiagramLink { path, anchor }));
        }

        Ok(links)
    }
}

pub fn path_of(name: &str) -> String {
    format!("{FOLDER}/{name}.md")
}

pub fn doc_name(path: &str) -> Option<&str> {
    let name = path.strip_prefix(FOLDER)?.strip_prefix('/')?.strip_suffix(".md")?;
    (!name.contains('/')).then_some(name)
}

/// Numbers at the start of names only order the tabs.
fn without_number(name: &str) -> &str {
    let rest = name.trim_start_matches(|letter: char| letter.is_ascii_digit());
    rest.strip_prefix('-').filter(|_| rest.len() < name.len()).unwrap_or(name)
}

#[cfg(test)]
mod tests;
