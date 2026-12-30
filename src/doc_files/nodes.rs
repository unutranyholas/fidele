//! Turns the parser's nodes into the window's, and puts right where the parser differs from the npm packages of
//! remark.

use crate::docs::doc::{Kind, Node, Point, Position, Tag};
use markdown::mdast::{self, AttributeContent, AttributeValue};
use markdown::unist;
use regex::Regex;
use std::borrow::Cow;
use std::ops::Range;
use std::sync::LazyLock;

/// Stands in the parsed source for some of its `&`: as long as it, so that all places stay.
pub const AMPERSAND: char = '\u{1a}';

static LINE_END: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"[ \t]*(\r?\n)[ \t]*").expect("the end of a line is a valid pattern"));

/// Such as follow a list, in a quote too.
static EMPTY_LINES: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?:\r?\n[ \t>]*)+$").expect("empty lines at the end are a valid pattern"));

pub struct Nodes {
    source: String,
    /// Where each byte of the source is, and its end.
    points: Vec<Point>,
}

impl Nodes {
    pub fn of(source: &str) -> Self {
        let mut points = Vec::with_capacity(source.len() + 1);
        let mut point = Point { line: 1, offset: 0 };

        for letter in source.chars() {
            points.extend(std::iter::repeat_n(point, letter.len_utf8()));
            point.offset += letter.len_utf16();
            point.line += usize::from(letter == '\n');
        }

        points.push(point);
        Self { source: source.to_owned(), points }
    }

    pub fn node(&self, node: &mdast::Node) -> Node {
        Node { position: self.range_of(node).map(|range| self.position(range)), kind: self.kind_of(node) }
    }

    pub fn start_of(&self, node: &mdast::Node) -> Point {
        self.points[self.range_of(node).map_or(0, |range| range.start)]
    }

    fn text_at(&self, range: Range<usize>) -> &str {
        self.source.get(range).unwrap_or_default()
    }

    fn position(&self, range: Range<usize>) -> Position {
        Position { start: self.points[range.start], end: self.points[range.end] }
    }

    fn range_of(&self, node: &mdast::Node) -> Option<Range<usize>> {
        let unist::Position { start, end } = node.position()?;
        let range = start.offset..end.offset;
        let source = self.source.get(range.clone())?;

        // The parser takes in the spaces before a block and the blank lines after a list.
        let start = if is_indented_block(node) {
            range.end - source.trim_start_matches([' ', '\t']).len()
        } else {
            range.start
        };

        let end = if matches!(node, mdast::Node::List(_) | mdast::Node::ListItem(_)) {
            range.end - EMPTY_LINES.find(source).map_or(0, |lines| lines.len())
        } else {
            range.end
        };

        Some(start..end)
    }

    #[expect(clippy::wildcard_enum_match_arm, reason = "the window shows nothing for the others")]
    fn kind_of(&self, node: &mdast::Node) -> Kind {
        let children = || self.children_of(node);

        match node {
            mdast::Node::Root(_) => Kind::Root { children: children() },
            mdast::Node::Heading(heading) => Kind::Heading { depth: heading.depth, children: children() },
            mdast::Node::Paragraph(_) => Kind::Paragraph { children: children() },
            mdast::Node::Text(text) => Kind::Text { value: self.text_of(text) },
            mdast::Node::Emphasis(_) => Kind::Emphasis { children: children() },
            mdast::Node::Strong(_) => Kind::Strong { children: children() },
            mdast::Node::Delete(_) => Kind::Delete { children: children() },
            mdast::Node::InlineCode(code) => Kind::InlineCode { value: text_in(&code.value).into_owned() },
            mdast::Node::Code(code) => {
                Kind::Code { lang: code.lang.clone(), value: text_in(&code.value).into_owned() }
            }
            mdast::Node::Link(link) => {
                Kind::Link { url: text_in(&link.url).into_owned(), children: without_links(children()) }
            }
            mdast::Node::List(list) => Kind::List { ordered: Some(list.ordered), children: children() },
            mdast::Node::ListItem(_) => Kind::ListItem { children: children() },
            mdast::Node::Blockquote(_) => Kind::Blockquote { children: children() },
            mdast::Node::ThematicBreak(_) => Kind::ThematicBreak,
            mdast::Node::Break(_) => Kind::Break,
            mdast::Node::Table(_) => Kind::Table { children: children() },
            mdast::Node::TableRow(_) => Kind::TableRow { children: children() },
            mdast::Node::TableCell(_) => Kind::TableCell { children: children() },
            mdast::Node::MdxJsxFlowElement(_) => tag_with(node, children()),
            mdast::Node::MdxJsxTextElement(_) => tag_with(node, self.children_with_line_ends(node)),
            _ => Kind::Unknown,
        }
    }

    fn children_of(&self, node: &mdast::Node) -> Vec<Node> {
        node.children().into_iter().flatten().map(|child| self.node(child)).collect()
    }

    /// The parser leaves out the ends of lines inside a tag in a text.
    fn children_with_line_ends(&self, node: &mdast::Node) -> Vec<Node> {
        let Some(Range { start: mut read, end }) = self.range_of(node) else {
            return self.children_of(node);
        };

        let mut children = Vec::new();

        for child in node.children().into_iter().flatten() {
            if let Some(range) = self.range_of(child) {
                let spaces = self.text_at(read..range.start).trim_end().len();
                children.extend(self.line_end_in(read + spaces..range.start));
                read = range.end;
            }

            children.push(self.node(child));
        }

        let spaces = self.text_at(read..end);
        children.extend(self.line_end_in(read..end - spaces.trim_start().len()));
        joined(children)
    }

    fn line_end_in(&self, spaces: Range<usize>) -> Option<Node> {
        let found = LINE_END.captures(self.text_at(spaces.clone()))?.get(1)?;
        let range = spaces.start + found.start()..spaces.start + found.end();
        let kind = Kind::Text { value: found.as_str().to_owned() };
        Some(Node { position: Some(self.position(range)), kind })
    }

    fn text_of(&self, text: &mdast::Text) -> String {
        let value = text_in(&text.value);

        let source = text
            .position
            .as_ref()
            .and_then(|position| self.source.get(position.start.offset..position.end.offset))
            .unwrap_or_default();

        // In a tag, the same as in `children_with_line_ends`. With an escaped letter in the text too, it stays as it is.
        let value = if LINE_END.replace_all(source, "") == value { source } else { &value };
        LINE_END.replace_all(value, "$1").into_owned()
    }
}

/// The tag without what is inside it, if the node is one.
#[expect(clippy::wildcard_enum_match_arm, reason = "only two kinds of nodes are tags")]
pub fn tag_in(node: &mdast::Node) -> Option<Tag> {
    let (name, attributes) = match node {
        mdast::Node::MdxJsxFlowElement(tag) => (&tag.name, &tag.attributes),
        mdast::Node::MdxJsxTextElement(tag) => (&tag.name, &tag.attributes),
        _ => return None,
    };

    let texts = attributes.iter().filter_map(|attribute| match attribute {
        AttributeContent::Property(mdast::MdxJsxAttribute {
            name,
            value: Some(AttributeValue::Literal(text)),
        }) => Some((name.clone(), text_in(text).into_owned())),
        AttributeContent::Property(_) | AttributeContent::Expression(_) => None,
    });

    Some(Tag::of(name.clone(), texts.collect()))
}

/// A value the parser read, as it is in the source.
pub fn text_in(value: &str) -> Cow<'_, str> {
    if value.contains(AMPERSAND) { value.replace(AMPERSAND, "&").into() } else { value.into() }
}

fn tag_with(node: &mdast::Node, children: Vec<Node>) -> Kind {
    tag_in(node).map_or(Kind::Unknown, |mut tag| {
        tag.children = children;
        Kind::Tag(tag)
    })
}

fn is_indented_block(node: &mdast::Node) -> bool {
    matches!(
        node,
        mdast::Node::Paragraph(_)
            | mdast::Node::Heading(_)
            | mdast::Node::Blockquote(_)
            | mdast::Node::List(_)
            | mdast::Node::ListItem(_)
            | mdast::Node::Table(_)
            | mdast::Node::TableRow(_)
            | mdast::Node::TableCell(_)
    )
}

/// A link's own text may look like an address, which the parser takes for a link in the link.
#[expect(clippy::wildcard_enum_match_arm, reason = "other nodes in a link have no links in them")]
fn without_links(nodes: Vec<Node>) -> Vec<Node> {
    let unlinked = |Node { position, kind }: Node| match kind {
        Kind::Link { children, .. } => without_links(children),
        Kind::Strong { children } => {
            vec![Node { position, kind: Kind::Strong { children: without_links(children) } }]
        }
        Kind::Emphasis { children } => {
            vec![Node { position, kind: Kind::Emphasis { children: without_links(children) } }]
        }
        Kind::Delete { children } => {
            vec![Node { position, kind: Kind::Delete { children: without_links(children) } }]
        }
        kind => vec![Node { position, kind }],
    };

    joined(nodes.into_iter().flat_map(unlinked).collect())
}

/// Neighbouring texts as one.
fn joined(nodes: Vec<Node>) -> Vec<Node> {
    let mut joined: Vec<Node> = Vec::new();

    for node in nodes {
        if let Kind::Text { value: next } = &node.kind
            && let Some(Node { position, kind: Kind::Text { value } }) = joined.last_mut()
        {
            value.push_str(next);

            *position = position
                .zip(node.position)
                .map(|(first, last)| Position { start: first.start, end: last.end });
        } else {
            joined.push(node);
        }
    }

    joined
}
