//! A doc as `doc_files/` reads it.

use crate::api::Lines;
use serde::de::IgnoredAny;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

/// What the server knows of a tag is by where the tag starts in the source.
pub type Offset = usize;

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Doc {
    /// The doc's file from the checkout's root, which its comments are on.
    pub path: String,
    /// Markdown's tree.
    pub tree: Node,
    /// Links to code that reads differently than when the doc was last saved: the old text.
    pub stale: HashMap<Offset, String>,
    pub anchors: HashMap<Offset, Anchor>,
    pub facts: HashMap<Offset, Fact>,
    /// Where nodes of diagrams lead, by their `code:path#text`.
    pub links: HashMap<String, DiagramLink>,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(tag = "kind", rename_all = "kebab-case")]
pub enum Anchor {
    Found { lines: Lines },
    NoFile,
    NoMatch { text: String },
}

/// Counted from the code.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum Fact {
    Value { text: String, detail: Vec<String> },
    Error { message: String },
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct DiagramLink {
    pub path: String,
    pub anchor: Anchor,
}

/// Widths of letters are shares of the font's size: regular, bold and in the code font.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DiagramAsked {
    pub text: String,
    pub font_size: f32,
    pub max_width: f32,
    pub letters: HashMap<char, [f32; 3]>,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum Diagram {
    Drawn { svg: String, width: f32, height: f32 },
    Failed { problem: String },
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Node {
    pub position: Option<Position>,
    #[serde(flatten)]
    pub kind: Kind,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
pub struct Position {
    pub start: Point,
    pub end: Point,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
pub struct Point {
    pub line: usize,
    pub offset: Offset,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum Kind {
    Root {
        children: Vec<Node>,
    },
    Heading {
        depth: u8,
        children: Vec<Node>,
    },
    Paragraph {
        children: Vec<Node>,
    },
    Text {
        value: String,
    },
    Emphasis {
        children: Vec<Node>,
    },
    Strong {
        children: Vec<Node>,
    },
    Delete {
        children: Vec<Node>,
    },
    InlineCode {
        value: String,
    },
    Code {
        lang: Option<String>,
        value: String,
    },
    Link {
        url: String,
        children: Vec<Node>,
    },
    List {
        ordered: Option<bool>,
        children: Vec<Node>,
    },
    ListItem {
        children: Vec<Node>,
    },
    Blockquote {
        children: Vec<Node>,
    },
    ThematicBreak,
    Break,
    Table {
        children: Vec<Node>,
    },
    TableRow {
        children: Vec<Node>,
    },
    TableCell {
        children: Vec<Node>,
    },
    #[serde(alias = "mdxJsxFlowElement", alias = "mdxJsxTextElement")]
    Tag(Tag),
    /// The page shows nothing for it either.
    #[serde(other)]
    Unknown,
}

/// A tag such as `<Code>`, on lines of its own or inside a text.
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Tag {
    pub name: Option<String>,
    attributes: Vec<Attribute>,
    pub children: Vec<Node>,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
struct Attribute {
    name: Option<String>,
    value: Option<AttributeValue>,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(untagged)]
enum AttributeValue {
    Text(String),
    /// An expression in braces, which nobody reads.
    Expression(IgnoredAny),
}

impl Attribute {
    fn text(&self) -> Option<&str> {
        match self.value.as_ref()? {
            AttributeValue::Text(text) => Some(text),
            AttributeValue::Expression(_) => None,
        }
    }
}

impl Tag {
    /// With nothing inside. Of the attributes only those written as texts are asked for.
    pub fn of(name: Option<String>, texts: Vec<(String, String)>) -> Self {
        let attribute =
            |(name, text)| Attribute { name: Some(name), value: Some(AttributeValue::Text(text)) };

        Self { name, attributes: texts.into_iter().map(attribute).collect(), children: Vec::new() }
    }

    pub fn attribute(&self, name: &str) -> Option<&str> {
        let named = |each: &&Attribute| each.name.as_deref() == Some(name);
        self.attributes.iter().filter(named).find_map(|each| each.text())
    }

    pub fn is(&self, name: &str) -> bool {
        self.name.as_deref() == Some(name)
    }
}

impl Node {
    pub fn children(&self) -> &[Self] {
        match &self.kind {
            Kind::Root { children }
            | Kind::Heading { children, .. }
            | Kind::Paragraph { children }
            | Kind::Emphasis { children }
            | Kind::Strong { children }
            | Kind::Delete { children }
            | Kind::Link { children, .. }
            | Kind::List { children, .. }
            | Kind::ListItem { children }
            | Kind::Blockquote { children }
            | Kind::Table { children }
            | Kind::TableRow { children }
            | Kind::TableCell { children }
            | Kind::Tag(Tag { children, .. }) => children,
            Kind::Text { .. }
            | Kind::InlineCode { .. }
            | Kind::Code { .. }
            | Kind::ThematicBreak
            | Kind::Break
            | Kind::Unknown => &[],
        }
    }

    pub fn start(&self) -> Offset {
        self.position.map_or(0, |position| position.start.offset)
    }

    pub fn end(&self) -> Offset {
        self.position.map_or(0, |position| position.end.offset)
    }

    pub fn tag(&self) -> Option<&Tag> {
        if let Kind::Tag(tag) = &self.kind { Some(tag) } else { None }
    }
}

/// From the first line of the first node to the last of the last.
pub fn lines_of(nodes: &[&Node]) -> Lines {
    let position = |node: Option<&&Node>| {
        let node = node?;
        node.position
    };

    (
        position(nodes.first()).map_or(0, |position| position.start.line),
        position(nodes.last()).map_or(0, |position| position.end.line),
    )
}
