//! The text of a paragraph, a heading or a cell, for Kit's text view: it reads Markdown, so what the server parsed is
//! written as Markdown again, with a picture in the place of each of our tags, for which the doc draws its own element.

use super::doc::{Kind, Node, Offset};
use super::tags::{CodeLink, Label, Letters, TagView};
use std::collections::HashMap;

const TAG: &str = "tag:";

/// What a text view shows.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Inline {
    pub markdown: String,
    /// The same text as words, and how each piece of it is written.
    pub label: Label,
    /// Links to whole files in it, which tell how much was read.
    pub files: Vec<String>,
}

impl Inline {
    pub fn of(nodes: &[Node], tags: &HashMap<Offset, TagView>) -> Self {
        let mut writer = Writer { tags, markdown: String::new(), label: Label::default(), files: Vec::new() };
        writer.children(nodes, Letters::Plain);
        let markdown = writer.markdown.trim_start().to_owned();

        Self { markdown, label: writer.label, files: writer.files }
    }
}

/// The tag a picture stands for.
pub fn tag_of(url: &str) -> Option<Offset> {
    url.strip_prefix(TAG)?.parse().ok()
}

struct Writer<'a> {
    tags: &'a HashMap<Offset, TagView>,
    markdown: String,
    label: Label,
    files: Vec<String>,
}

impl Writer<'_> {
    fn children(&mut self, nodes: &[Node], letters: Letters) {
        for (index, node) in nodes.iter().enumerate() {
            self.node(node, nodes.get(index + 1), letters);
        }
    }

    #[expect(clippy::wildcard_enum_match_arm, reason = "a text shows of other nodes what is inside")]
    fn node(&mut self, node: &Node, next: Option<&Node>, letters: Letters) {
        match &node.kind {
            Kind::Text { value } => {
                let value = value.replace(['\n', '\t'], " ");
                self.markdown.push_str(&escaped(&value));
                self.label.push(&value, letters);
            }
            Kind::Emphasis { children } => {
                // Beside another mark, `*` would be read as a part of it.
                let is_strong = |node: Option<&Node>| {
                    node.is_some_and(|node| matches!(node.kind, Kind::Strong { .. } | Kind::Emphasis { .. }))
                };

                let beside = self.markdown.ends_with('*') || is_strong(next) || is_strong(children.first());
                self.marked(if beside { "_" } else { "*" }, children, letters);
            }
            Kind::Strong { children } => self.marked("**", children, Letters::Strong),
            Kind::Delete { children } => self.marked("~~", children, letters),
            Kind::InlineCode { value } => {
                self.markdown.push_str(&code(value));
                self.label.push(value, Letters::Code);
            }
            Kind::Link { url, children } => {
                self.markdown.push('[');
                self.children(children, letters);
                self.markdown.push_str(&format!("](<{}>)", in_brackets(url)));
            }
            Kind::Break => {
                self.markdown.push_str("\\\n");
                self.label.push("\n", letters);
            }
            Kind::Tag(tag) => match self.tags.get(&node.start()) {
                Some(view) => {
                    self.markdown.push_str(&format!("![]({TAG}{})", node.start()));
                    self.label.append(view.label());

                    if let TagView::Code(CodeLink { path, lines: None, .. }) = view {
                        self.files.push(path.clone());
                    }
                }
                None => self.children(&tag.children, letters),
            },
            _ => self.children(node.children(), letters),
        }
    }

    fn marked(&mut self, mark: &str, children: &[Node], letters: Letters) {
        self.markdown.push_str(mark);
        self.children(children, letters);
        self.markdown.push_str(mark);
    }
}

fn escaped(text: &str) -> String {
    let mut escaped = String::with_capacity(text.len());

    for letter in text.chars() {
        if letter.is_ascii_punctuation() {
            escaped.push('\\');
        }

        escaped.push(letter);
    }

    escaped
}

fn in_brackets(url: &str) -> String {
    url.replace('\\', "\\\\").replace('<', "\\<").replace('>', "\\>")
}

/// Between more backticks than there are in it one after another.
fn code(text: &str) -> String {
    let longest = text.split(|letter| letter != '`').map(str::len).max().unwrap_or_default();
    let fence = "`".repeat(longest + 1);

    let is_padded = text.starts_with('`')
        || text.ends_with('`')
        || (text.starts_with(' ') && text.ends_with(' ') && !text.trim().is_empty());

    let space = if is_padded { " " } else { "" };

    format!("{fence}{space}{text}{space}{fence}")
}

#[cfg(test)]
mod tests {
    use super::super::tags::tags_of;
    use super::super::tags::tests::doc;
    use super::Inline;
    use gpui_kit::component::text::markdown_ast as mdast;
    use serde_json::{Value, json};

    fn text(value: &str) -> Value {
        json!({ "type": "text", "value": value })
    }

    fn marked(kind: &str, children: &[Value]) -> Value {
        json!({ "type": kind, "children": children })
    }

    fn inline(children: &[Value]) -> anyhow::Result<Inline> {
        let doc = doc(&json!([marked("paragraph", children)]))?;

        Ok(Inline::of(doc.tree.children()[0].children(), &tags_of(&doc)))
    }

    /// What Kit's parser makes of the Markdown, in the words of tags.
    fn read_back(markdown: &str) -> String {
        #[expect(clippy::wildcard_enum_match_arm, reason = "a dozen nodes no test has")]
        fn write(node: &mdast::Node, out: &mut String) {
            let tag = match node {
                mdast::Node::Text(text) => return out.push_str(&text.value),
                mdast::Node::InlineCode(code) => {
                    return out.push_str(&format!("<code>{}</code>", code.value));
                }
                mdast::Node::Image(image) => return out.push_str(&format!("<img {}>", image.url)),
                mdast::Node::Break(_) => return out.push_str("<br>"),
                mdast::Node::Emphasis(_) => "em",
                mdast::Node::Strong(_) => "b",
                mdast::Node::Delete(_) => "s",
                mdast::Node::Link(link) => link.url.as_str(),
                mdast::Node::Paragraph(_) | mdast::Node::Root(_) => "",
                _ => "?",
            };

            if !tag.is_empty() {
                out.push_str(&format!("<{tag}>"));
            }

            for child in node.children().into_iter().flatten() {
                write(child, out);
            }

            if !tag.is_empty() {
                out.push_str("</>");
            }
        }

        let mut out = String::new();

        if let Ok(root) = markdown::to_mdast(markdown, &markdown::ParseOptions::gfm()) {
            write(&root, &mut out);
        }

        out
    }

    #[test]
    fn text_that_looks_like_markdown_stays_text() -> anyhow::Result<()> {
        for words in ["1. *no* list", "# a `b` [c](d) <e> &amp; f_g_h ~~i~~ \\ |", "- https://a.b www.a.b"] {
            assert_eq!(read_back(&inline(&[text(words)])?.markdown), words);
        }

        Ok(())
    }

    #[test]
    fn marks_beside_and_inside_each_other_are_read_as_they_were() -> anyhow::Result<()> {
        let em = |children: &[Value]| marked("emphasis", children);
        let strong = |children: &[Value]| marked("strong", children);

        let cases = [
            (vec![em(&[text("a")]), strong(&[text("b")])], "<em>a</><b>b</>"),
            (vec![strong(&[text("a")]), em(&[text("b")])], "<b>a</><em>b</>"),
            (vec![em(&[strong(&[text("a")]), text(" b")])], "<em><b>a</> b</>"),
            (vec![strong(&[em(&[text("a")]), text(" b")])], "<b><em>a</> b</>"),
            (vec![strong(&[em(&[text("a")])])], "<b><em>a</></>"),
            (vec![text("a"), em(&[text("b")]), text("c")], "a<em>b</>c"),
            (vec![marked("delete", &[text("a")]), json!({ "type": "break" }), text("b")], "<s>a</><br>b"),
        ];

        for (children, expected) in cases {
            assert_eq!(read_back(&inline(&children)?.markdown), expected);
        }

        Ok(())
    }

    #[test]
    fn code_may_have_backticks_and_an_address_brackets() -> anyhow::Result<()> {
        for value in ["a", "`", "a``b", " a ", "a`"] {
            let markdown = inline(&[json!({ "type": "inlineCode", "value": value })])?.markdown;
            assert_eq!(read_back(&markdown), format!("<code>{value}</code>"));
        }

        let link = json!({ "type": "link", "url": "https://a.b/<c>(d) e", "children": [text("a]b")] });
        assert_eq!(read_back(&inline(&[link])?.markdown), "<https://a.b/<c>(d) e>a]b</>");
        Ok(())
    }

    #[test]
    fn a_tag_is_a_picture_and_reads_as_its_words() -> anyhow::Result<()> {
        let tag = json!({
            "type": "mdxJsxTextElement",
            "name": "Code",
            "attributes": [{ "type": "mdxJsxAttribute", "name": "path", "value": "src/a.ts" }],
            "children": [],
            "position": { "start": { "line": 1, "offset": 7 }, "end": { "line": 1, "offset": 20 } },
        });

        let inline = inline(&[text("See "), tag, text(".")])?;

        assert_eq!(read_back(&inline.markdown), "See <img tag:7>.");
        assert_eq!(super::tag_of("tag:7"), Some(7));
        assert_eq!(inline.label.text, "See a.ts.");
        Ok(())
    }
}
