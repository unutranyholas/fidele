//! A doc cut into blocks, with the distances between them that a browser would leave.

use super::doc::{Doc, Kind, Node, Offset, Tag, lines_of};
use super::inline::Inline;
use super::tags::TagView;
use crate::api::Lines;
use std::collections::HashMap;

/// Where a block starts, and the lines a comment on it is on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Place {
    pub key: Offset,
    pub lines: Lines,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Look {
    /// Of depth 1, 2 or 3; deeper ones look like the third.
    Heading(u8),
    Paragraph,
    /// A paragraph right in an item of a list.
    InItem,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Block {
    Text {
        place: Place,
        look: Look,
        text: Inline,
    },
    /// Links to code on lines of their own, one row of them.
    Links {
        place: Place,
        tags: Vec<Offset>,
    },
    Diagram {
        place: Place,
        text: String,
    },
    Code {
        key: Offset,
        text: String,
    },
    List {
        is_ordered: bool,
        items: Vec<Self>,
    },
    Item {
        place: Place,
        blocks: Vec<Self>,
    },
    Quote(Vec<Self>),
    Rule,
    Table {
        place: Place,
        rows: Vec<Vec<Inline>>,
    },
    Columns(Vec<Self>),
    Column {
        title: Option<String>,
        blocks: Vec<Self>,
    },
    /// A tag on a line of its own that is written like one in a text.
    Tag(Offset),
    /// What an unknown tag has inside.
    Unknown {
        key: Offset,
        blocks: Vec<Self>,
    },
}

/// What stands from one heading of depth 1 or 2 to the next.
#[derive(Clone, Debug, PartialEq)]
pub struct Section {
    pub key: Offset,
    /// Whether code under a link in it changed since the doc was saved.
    pub is_stale: bool,
    pub blocks: Vec<Block>,
}

/// Over and under a block.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Margins {
    pub top: f32,
    pub bottom: f32,
}

pub fn sections_of(doc: &Doc, tags: &HashMap<Offset, TagView>) -> Vec<Section> {
    let mut sections: Vec<Vec<&Node>> = Vec::new();

    for node in doc.tree.children() {
        match sections.last_mut() {
            Some(last) if !matches!(node.kind, Kind::Heading { depth: 1 | 2, .. }) => last.push(node),
            _ => sections.push(vec![node]),
        }
    }

    let section = |nodes: Vec<&Node>| {
        let (from, to) =
            (nodes.first().map_or(0, |node| node.start()), nodes.last().map_or(0, |node| node.end()));

        Section {
            key: from,
            is_stale: doc.stale.keys().any(|at| (from..to).contains(at)),
            blocks: blocks_of(nodes, Look::Paragraph, tags),
        }
    };

    sections.into_iter().map(section).collect()
}

fn blocks_of<'a>(
    nodes: impl IntoIterator<Item = &'a Node>,
    paragraph: Look,
    tags: &HashMap<Offset, TagView>,
) -> Vec<Block> {
    let mut blocks = Vec::new();
    let mut links: Vec<&Node> = Vec::new();

    for node in nodes {
        if node.tag().is_some_and(|tag| tag.is("Code")) {
            links.push(node);
            continue;
        }

        blocks.extend(row_of(&std::mem::take(&mut links)));
        blocks.extend(block_of(node, paragraph, tags));
    }

    blocks.extend(row_of(&links));
    blocks
}

fn row_of(links: &[&Node]) -> Option<Block> {
    let first = links.first()?;
    let place = Place { key: first.start(), lines: lines_of(links) };

    Some(Block::Links { place, tags: links.iter().map(|link| link.start()).collect() })
}

fn block_of(node: &Node, paragraph: Look, tags: &HashMap<Offset, TagView>) -> Option<Block> {
    let key = node.start();
    let place = Place { key, lines: lines_of(&[node]) };
    let inside = |look: Look| blocks_of(node.children(), look, tags);
    let text = |look: Look| Block::Text { place, look, text: Inline::of(node.children(), tags) };

    Some(match &node.kind {
        Kind::Heading { depth, .. } => text(Look::Heading(*depth.min(&3))),
        Kind::Paragraph { .. } => text(paragraph),
        Kind::Code { lang, value } if lang.as_deref() == Some("mermaid") => {
            Block::Diagram { place, text: value.clone() }
        }
        Kind::Code { value, .. } => Block::Code { key, text: value.clone() },
        Kind::List { ordered, .. } => {
            Block::List { is_ordered: *ordered == Some(true), items: inside(Look::Paragraph) }
        }
        Kind::ListItem { .. } => Block::Item { place, blocks: inside(Look::InItem) },
        Kind::Blockquote { .. } => Block::Quote(inside(Look::Paragraph)),
        Kind::ThematicBreak => Block::Rule,
        Kind::Table { children } => {
            let row =
                |row: &Node| row.children().iter().map(|cell| Inline::of(cell.children(), tags)).collect();

            Block::Table { place, rows: children.iter().map(row).collect() }
        }
        Kind::Tag(tag) => tag_block(tag, key, inside(Look::Paragraph), tags)?,
        Kind::Root { .. }
        | Kind::Text { .. }
        | Kind::Emphasis { .. }
        | Kind::Strong { .. }
        | Kind::Delete { .. }
        | Kind::InlineCode { .. }
        | Kind::Link { .. }
        | Kind::Break
        | Kind::TableRow { .. }
        | Kind::TableCell { .. }
        | Kind::Unknown => return None,
    })
}

fn tag_block(tag: &Tag, key: Offset, blocks: Vec<Block>, tags: &HashMap<Offset, TagView>) -> Option<Block> {
    if tag.is("Columns") {
        return Some(Block::Columns(blocks));
    }

    if tag.is("Column") {
        return Some(Block::Column { title: tag.attribute("title").map(str::to_owned), blocks });
    }

    match tags.get(&key)? {
        TagView::Wrong { .. } if !blocks.is_empty() => Some(Block::Unknown { key, blocks }),
        TagView::Wrong { .. } | TagView::Code(_) | TagView::Gone { .. } | TagView::Fact { .. } => {
            Some(Block::Tag(key))
        }
    }
}

impl Block {
    /// Its own, without what is inside.
    const fn own(&self) -> Margins {
        let (top, bottom) = match self {
            Self::Text { look: Look::Heading(1), .. } => (0., 4.),
            Self::Text { look: Look::Heading(2), .. } => (32., 4.),
            Self::Text { look: Look::Heading(_), .. } => (20., 6.),
            Self::Text { look: Look::InItem, .. } => (0., 4.),
            Self::Text { .. }
            | Self::Links { .. }
            | Self::List { .. }
            | Self::Quote(_)
            | Self::Columns(_) => (0., 8.),
            Self::Diagram { .. } | Self::Rule => (16., 16.),
            Self::Code { .. } => (12., 12.),
            Self::Table { .. } => (0., 16.),
            Self::Item { .. } | Self::Column { .. } | Self::Tag(_) | Self::Unknown { .. } => (0., 0.),
        };

        Margins { top, bottom }
    }

    /// Of the blocks inside, where nothing keeps them from reaching outside.
    fn inner(&self) -> Margins {
        match self {
            Self::List { items: blocks, .. }
            | Self::Item { blocks, .. }
            | Self::Quote(blocks)
            | Self::Unknown { blocks, .. } => around(blocks),
            Self::Text { .. }
            | Self::Links { .. }
            | Self::Diagram { .. }
            | Self::Code { .. }
            | Self::Rule
            | Self::Table { .. }
            | Self::Columns(_)
            | Self::Column { .. }
            | Self::Tag(_) => Margins::default(),
        }
    }

    /// In a column, a block's margins and those inside it stand one after another.
    pub fn apart(&self) -> Margins {
        let (own, inner) = (self.own(), self.inner());
        Margins { top: own.top + inner.top, bottom: own.bottom + inner.bottom }
    }

    /// Elsewhere the larger of them stands for both.
    fn collapsed(&self) -> Margins {
        let (own, inner) = (self.own(), self.inner());
        Margins { top: own.top.max(inner.top), bottom: own.bottom.max(inner.bottom) }
    }
}

/// What blocks one under another leave over the first and under the last.
fn around(blocks: &[Block]) -> Margins {
    Margins {
        top: blocks.first().map_or(0., |first| first.collapsed().top),
        bottom: blocks.last().map_or(0., |last| last.collapsed().bottom),
    }
}

/// The distance over each block from the one before it; the first has none.
pub fn gaps(blocks: &[Block]) -> Vec<f32> {
    gaps_between(blocks.iter().map(Block::collapsed))
}

/// The same between sections, but the first keeps what is over it.
pub fn section_gaps(sections: &[Section]) -> Vec<f32> {
    let shown = sections.iter().map(|section| around(&section.blocks));
    let mut gaps = gaps_between(shown.clone());

    if let (Some(gap), Some(first)) = (gaps.first_mut(), shown.clone().next()) {
        *gap = first.top;
    }

    gaps
}

fn gaps_between(margins: impl Iterator<Item = Margins>) -> Vec<f32> {
    let mut before: Option<f32> = None;

    margins
        .map(|margins| {
            let gap = before.map_or(0., |before| before.max(margins.top));
            before = Some(margins.bottom);
            gap
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::super::tags::tags_of;
    use super::super::tags::tests::doc;
    use super::{Block, Margins, Section, gaps, section_gaps, sections_of};
    use serde_json::{Value, json};

    fn sections(children: &Value) -> anyhow::Result<Vec<Section>> {
        let doc = doc(children)?;
        Ok(sections_of(&doc, &tags_of(&doc)))
    }

    fn at(offset: usize, line: usize, mut node: Value) -> Value {
        node["position"] = json!({
            "start": { "line": line, "offset": offset },
            "end": { "line": line, "offset": offset + 5 },
        });

        node
    }

    fn paragraph() -> Value {
        json!({ "type": "paragraph", "children": [{ "type": "text", "value": "a" }] })
    }

    fn heading(depth: u8) -> Value {
        json!({ "type": "heading", "depth": depth, "children": [] })
    }

    fn list(items: &[Value]) -> Value {
        json!({ "type": "list", "ordered": false, "children": items })
    }

    fn item(children: &[Value]) -> Value {
        json!({ "type": "listItem", "children": children })
    }

    fn code() -> Value {
        json!({ "type": "mdxJsxFlowElement", "name": "Code", "attributes": [], "children": [] })
    }

    #[test]
    fn only_the_section_of_a_changed_link_is_stale() -> anyhow::Result<()> {
        let sections = sections(&json!([
            at(0, 1, heading(1)),
            at(12, 3, heading(2)),
            at(18, 4, heading(3)),
            at(20, 5, code()),
            at(30, 7, heading(2)),
        ]))?;

        assert_eq!(sections.iter().map(|section| section.key).collect::<Vec<_>>(), [0, 12, 30]);
        assert_eq!(sections.iter().map(|section| section.is_stale).collect::<Vec<_>>(), [false, true, false]);
        Ok(())
    }

    #[test]
    fn links_on_lines_one_after_another_are_one_row() -> anyhow::Result<()> {
        let sections = sections(&json!([at(1, 1, code()), at(2, 2, code()), paragraph(), at(3, 5, code())]))?;

        let rows: Vec<_> = sections[0]
            .blocks
            .iter()
            .filter_map(|block| {
                let Block::Links { place, tags } = block else {
                    return None;
                };

                Some((place.lines, tags.len()))
            })
            .collect();

        assert_eq!(rows, [((1, 2), 2), ((5, 5), 1)]);
        Ok(())
    }

    #[test]
    fn margins_that_meet_are_one_and_go_through_lists() -> anyhow::Result<()> {
        let nested = item(&[paragraph(), list(&[item(&[paragraph()]), item(&[paragraph()])])]);

        let sections = sections(&json!([
            heading(1),
            paragraph(),
            { "type": "thematicBreak" },
            list(&[item(&[paragraph()]), nested, item(&[paragraph()])]),
            heading(3),
            heading(2),
            paragraph(),
        ]))?;

        assert_eq!(gaps(&sections[0].blocks), [0., 4., 16., 16., 20.]);
        assert_eq!(section_gaps(&sections), [0., 32.]);

        let Block::List { items, .. } = &sections[0].blocks[3] else {
            anyhow::bail!("no list");
        };
        assert_eq!(gaps(items), [0., 4., 8.]);
        assert_eq!(sections[0].blocks[3].apart(), Margins { top: 0., bottom: 12. });
        Ok(())
    }
}
