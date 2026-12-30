//! Reads markdown into the tree the window draws, as the npm packages of remark do.

use super::nodes::{AMPERSAND, Nodes, tag_in, text_in};
use super::problems::Unreadable;
use crate::docs::doc::{Node, Point, Tag};
use markdown::mdast;
use markdown::message::{Message, Place};
use markdown::{Constructs, ParseOptions, to_mdast};
use regex::Regex;
use std::sync::LazyLock;

pub struct Markdown {
    root: mdast::Node,
    nodes: Nodes,
}

#[derive(Clone, Debug)]
pub struct FoundTag {
    pub tag: Tag,
    pub start: Point,
}

/// A mermaid block, and the line it starts on.
#[derive(Clone, Debug)]
pub struct FoundDiagram {
    pub text: String,
    pub line: usize,
}

/// `click … "code:path#text"` in a mermaid block that starts on the line.
#[derive(Clone, Debug)]
pub struct DiagramTarget {
    pub href: String,
    pub path: String,
    pub find: Option<String>,
    pub line: usize,
}

static CLICK: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"(?m)^\s*click\s+\S+\s+(?:href\s+)?"(code:[^"]+)""#).expect("a click is a valid pattern")
});

/// The parser panics on an attribute that ends in one, such as `find="fn of(text: &str"`. Anywhere else a `&` with no
/// `;` before a quote is only a `&` too.
static UNFINISHED_REFERENCE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#"&(#?\w*["'])"#).expect("a reference without its end is a valid pattern"));

impl Markdown {
    pub fn parse(source: &str) -> Result<Self, Unreadable> {
        let safe = UNFINISHED_REFERENCE.replace_all(source, format!("{AMPERSAND}$1")).into_owned();

        // The parser still panics on some lists and titles: a doc must not take the window with it.
        let root = std::thread::spawn(move || to_mdast(&safe, &options()))
            .join()
            .map_err(|_panic| Unreadable { line: 1, problem: "the markdown parser broke on it".to_owned() })?
            .map_err(|message| Unreadable { line: line_of(&message), problem: message.reason })?;

        Ok(Self { root, nodes: Nodes::of(source) })
    }

    /// What is between the lines of dashes at the top.
    pub fn front(&self) -> &str {
        match self.root.children().and_then(|nodes| nodes.first()) {
            Some(mdast::Node::Yaml(yaml)) => &yaml.value,
            _ => "",
        }
    }

    pub fn tree(&self) -> Node {
        self.nodes.node(&self.root)
    }

    /// All of them, each before those inside it.
    pub fn tags(&self) -> Vec<FoundTag> {
        let mut tags = Vec::new();
        self.collect_tags(&self.root, &mut tags);
        tags
    }

    fn collect_tags(&self, node: &mdast::Node, tags: &mut Vec<FoundTag>) {
        if let Some(tag) = tag_in(node) {
            tags.push(FoundTag { tag, start: self.nodes.start_of(node) });
        }

        for child in node.children().into_iter().flatten() {
            self.collect_tags(child, tags);
        }
    }

    pub fn diagrams(&self) -> Vec<FoundDiagram> {
        let mut diagrams = Vec::new();
        self.collect_diagrams(&self.root, &mut diagrams);
        diagrams
    }

    fn collect_diagrams(&self, node: &mdast::Node, diagrams: &mut Vec<FoundDiagram>) {
        if let mdast::Node::Code(code) = node
            && code.lang.as_deref() == Some("mermaid")
        {
            let line = self.nodes.start_of(node).line;
            diagrams.push(FoundDiagram { text: text_in(&code.value).into_owned(), line });
        }

        for child in node.children().into_iter().flatten() {
            self.collect_diagrams(child, diagrams);
        }
    }
}

impl FoundDiagram {
    pub fn targets(&self) -> Vec<DiagramTarget> {
        let targets = CLICK.captures_iter(&self.text).map(|found| {
            let (_, [href]) = found.extract();
            let target = href.strip_prefix("code:").unwrap_or(href);

            let (path, find) = match target.split_once('#') {
                Some((path, find)) => (path, Some(find.to_owned())),
                None => (target, None),
            };

            DiagramTarget { href: href.to_owned(), path: path.to_owned(), find, line: self.line }
        });

        targets.collect()
    }
}

fn line_of(message: &Message) -> usize {
    match message.place.as_deref() {
        Some(Place::Position(position)) => position.start.line,
        Some(Place::Point(point)) => point.line,
        None => 1,
    }
}

/// Markdown as GitHub reads it, with tags in place of HTML.
fn options() -> ParseOptions {
    ParseOptions {
        constructs: Constructs {
            frontmatter: true,
            mdx_jsx_flow: true,
            mdx_jsx_text: true,
            autolink: false,
            html_flow: false,
            html_text: false,
            ..Constructs::gfm()
        },
        ..ParseOptions::gfm()
    }
}
