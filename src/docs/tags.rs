//! What each tag of a doc stands for, by where it starts.

use super::doc::{Anchor, Doc, Fact, Kind, Node, Offset, Tag};
use crate::api::Lines;
use std::collections::HashMap;
use std::ops::Range;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Letters {
    Plain,
    Strong,
    /// In a box.
    Code,
    /// Those of a link to code.
    Link,
}

#[derive(Clone, Debug, PartialEq)]
pub enum TagView {
    Code(CodeLink),
    /// A link whose code is gone.
    Gone {
        label: Label,
        why: String,
    },
    Fact {
        label: Label,
        detail: String,
    },
    /// A tag nobody knows, or a number that can't be counted.
    Wrong {
        label: Label,
        why: String,
    },
}

#[derive(Clone, Debug, PartialEq)]
pub struct CodeLink {
    pub path: String,
    /// None for a whole file.
    pub lines: Option<Lines>,
    pub label: Label,
    /// How the code read when the doc was saved, if it reads differently now.
    pub before: Option<String>,
}

/// Words, and how each piece of them is written.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Label {
    pub text: String,
    pub runs: Vec<(Range<usize>, Letters)>,
}

impl Label {
    pub fn push(&mut self, text: &str, letters: Letters) {
        let start = self.text.len();
        self.text.push_str(text);
        self.runs.push((start..self.text.len(), letters));
    }

    pub fn append(&mut self, other: &Self) {
        for (text, letters) in other.pieces() {
            self.push(text, letters);
        }
    }

    pub fn pieces(&self) -> impl Iterator<Item = (&str, Letters)> {
        self.runs.iter().filter_map(|(range, letters)| Some((self.text.get(range.clone())?, *letters)))
    }

    pub fn of(text: &str, letters: Letters) -> Self {
        let mut label = Self::default();
        label.push(text, letters);
        label
    }
}

impl TagView {
    pub const fn label(&self) -> &Label {
        match self {
            Self::Code(CodeLink { label, .. })
            | Self::Gone { label, .. }
            | Self::Fact { label, .. }
            | Self::Wrong { label, .. } => label,
        }
    }
}

/// Those that stand in a line of text; columns are blocks.
pub fn tags_of(doc: &Doc) -> HashMap<Offset, TagView> {
    let mut tags = HashMap::new();
    collect(&doc.tree, doc, &mut tags);
    tags
}

fn collect(node: &Node, doc: &Doc, tags: &mut HashMap<Offset, TagView>) {
    if let Some(view) = node.tag().and_then(|tag| view_of(tag, node.start(), doc)) {
        tags.insert(node.start(), view);
    }

    for child in node.children() {
        collect(child, doc, tags);
    }
}

fn view_of(tag: &Tag, at: Offset, doc: &Doc) -> Option<TagView> {
    match tag.name.as_deref().unwrap_or_default() {
        "Code" => Some(code(tag, at, doc)),
        "Lines" | "Upward" => match doc.facts.get(&at)? {
            Fact::Value { text, detail } => {
                Some(TagView::Fact { label: Label::of(text, Letters::Plain), detail: detail.join("\n") })
            }
            Fact::Error { message } => {
                Some(TagView::Wrong { label: Label::of("?", Letters::Plain), why: message.clone() })
            }
        },
        "Columns" | "Column" => None,
        name => Some(TagView::Wrong {
            label: words(&tag.children, Letters::Plain).unwrap_or_default(),
            why: format!("Unknown tag <{name}>"),
        }),
    }
}

fn code(tag: &Tag, at: Offset, doc: &Doc) -> TagView {
    let path = tag.attribute("path").unwrap_or_default().to_owned();
    let name = path.rsplit('/').next().unwrap_or_default();

    let label =
        |usual: &str| words(&tag.children, Letters::Link).unwrap_or_else(|| Label::of(usual, Letters::Link));

    match doc.anchors.get(&at) {
        None => TagView::Code(CodeLink { lines: None, label: label(name), before: None, path }),
        Some(Anchor::Found { lines: lines @ (from, to) }) => {
            let usual = if from == to { format!("{name}:{from}") } else { format!("{name}:{from}–{to}") };

            TagView::Code(CodeLink {
                lines: Some(*lines),
                label: label(&usual),
                before: doc.stale.get(&at).cloned(),
                path,
            })
        }
        Some(Anchor::NoFile) => TagView::Gone { label: label(name), why: format!("{path} is gone") },
        Some(Anchor::NoMatch { text }) => {
            TagView::Gone { label: label(name), why: format!("\"{text}\" is not in {path}") }
        }
    }
}

/// What is written between a tag's ends, if anything is.
fn words(nodes: &[Node], letters: Letters) -> Option<Label> {
    #[expect(clippy::wildcard_enum_match_arm, reason = "a label takes of other nodes what is inside")]
    fn write(node: &Node, letters: Letters, label: &mut Label) {
        match &node.kind {
            Kind::Text { value } => label.push(&value.replace('\n', " "), letters),
            Kind::InlineCode { value } => label.push(value, Letters::Code),
            Kind::Strong { children } => {
                for child in children {
                    write(child, Letters::Strong, label);
                }
            }
            _ => {
                for child in node.children() {
                    write(child, letters, label);
                }
            }
        }
    }

    let mut label = Label::default();

    for node in nodes {
        write(node, letters, &mut label);
    }

    (!nodes.is_empty()).then_some(label)
}

#[cfg(test)]
pub mod tests {
    use super::super::doc::Doc;
    use super::{TagView, tags_of};
    use serde_json::{Value, json};

    /// A doc of these nodes.
    pub fn doc(children: &Value) -> anyhow::Result<Doc> {
        Ok(serde_json::from_value(json!({
            "name": "a",
            "title": "A",
            "path": ".reading/docs/a.md",
            "tree": { "type": "root", "children": children },
            "stale": { "20": "old" },
            "anchors": {
                "10": { "kind": "found", "lines": [3, 3] },
                "20": { "kind": "found", "lines": [3, 5] },
                "30": { "kind": "no-file" },
                "40": { "kind": "no-match", "text": "pear" },
            },
            "facts": {},
            "links": {},
        }))?)
    }

    fn code(offset: usize, words: Option<&str>) -> Value {
        let children: Vec<Value> =
            words.map(|words| json!({ "type": "text", "value": words })).into_iter().collect();

        json!({
            "type": "mdxJsxFlowElement",
            "name": "Code",
            "attributes": [{ "type": "mdxJsxAttribute", "name": "path", "value": "src/a.ts" }],
            "children": children,
            "position": { "start": { "line": 1, "offset": offset }, "end": { "line": 1, "offset": offset + 5 } },
        })
    }

    #[test]
    fn a_link_reads_as_its_words_or_as_its_place() -> anyhow::Result<()> {
        let doc = doc(&json!([code(1, None), code(10, None), code(20, None), code(11, Some("one"))]))?;
        let tags = tags_of(&doc);
        let label = |at| tags.get(&at).map(|tag: &TagView| tag.label().text.as_str());

        assert_eq!(label(1), Some("a.ts"));
        assert_eq!(label(10), Some("a.ts:3"));
        assert_eq!(label(20), Some("a.ts:3–5"));
        assert_eq!(label(11), Some("one"));
        Ok(())
    }

    #[test]
    fn a_link_to_nothing_says_what_is_gone() -> anyhow::Result<()> {
        let tags = tags_of(&doc(&json!([code(30, None), code(40, None)]))?);

        let why = |at| match tags.get(&at) {
            Some(TagView::Gone { why, .. }) => Some(why.as_str()),
            _ => None,
        };

        assert_eq!(why(30), Some("src/a.ts is gone"));
        assert_eq!(why(40), Some("\"pear\" is not in src/a.ts"));
        Ok(())
    }
}
