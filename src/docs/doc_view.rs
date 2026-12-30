//! A doc's text, with links to code and a margin to comment from.

use super::blocks::{Block, Look, Place, Section, gaps, section_gaps, sections_of};
use super::diagram::DiagramView;
use super::doc::{Doc, Offset};
use super::inline::{Inline, tag_of};
use super::problem_note;
use super::tags::{CodeLink, Letters, TagView, tags_of};
use crate::api::{BrokenLink, Lines, Progress, Status};
use crate::asked::Asked;
use crate::look::circle_side;
use crate::look::docs as look;
use crate::read_slider::{read_words, share_of};
use crate::screen::{Area, Host, Origin};
use crate::state::{Live, State};
use crate::windows::placement::Frame;
use crate::windows::threads::{Places, frame_of};
use gpui_kit::base::{SelectableText, TextView};
use gpui_kit::component::scroll::ScrollableElement as _;
use gpui_kit::component::text::{
    InlineElement, InlineRenderContext, MarkdownExtensions, MarkdownNode, MarkdownParseContext,
    MarkdownPlugin, markdown_ast as mdast,
};
use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::component::{ActiveTheme as _, ElementExt as _, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::rc::Rc;

const STALE: &str = "Code under a link here changed since the doc was saved";

pub struct DocView {
    name: String,
    state: State,
    places: Places,
    loaded: Option<Result<Rc<Loaded>, BrokenLink>>,
    /// Links that windows were opened from.
    marks: HashSet<String>,
    /// The block under the pointer.
    hovered: Option<Offset>,
    /// Blocks as they were drawn last, each after the one it is in.
    drawn: Rc<RefCell<Vec<DrawnBlock>>>,
    scroll: ScrollHandle,
    /// The line held at the top until everything over it has its size, or the reader scrolls.
    target: Option<usize>,
}

/// A doc's answer, made ready to be drawn many times.
struct Loaded {
    path: String,
    sections: Vec<Section>,
    tags: HashMap<Offset, TagView>,
    diagrams: HashMap<Offset, Entity<DiagramView>>,
    markdown: MarkdownExtensions,
}

struct DrawnBlock {
    place: Place,
    bounds: Bounds<Pixels>,
}

/// What a block takes from the ones it is in.
#[derive(Clone, Copy)]
struct Within {
    color: Hsla,
    /// Whether it is in a block that comments can be on.
    is_nested: bool,
}

impl EventEmitter<Asked> for DocView {}

impl DocView {
    pub fn new(name: String, state: State, places: Places, cx: &mut Context<Self>) -> Self {
        let (server, asked) = (state.server.clone(), name.clone());
        let doc = cx.new(|_| Live::new(move || Ok(server.doc(&asked))));

        cx.observe(&doc, |this, doc, cx| {
            if let Some(doc) = doc.read(cx).get().cloned() {
                match doc {
                    Ok(doc) => this.show(&doc, cx),
                    Err(broken) => this.loaded = Some(Err(broken)),
                }

                cx.notify();
            }
        })
        .detach();

        cx.observe(&state.versions, {
            let doc = doc.clone();
            move |_, _, cx| doc.update(cx, |doc, cx| doc.reload(cx))
        })
        .detach();

        cx.observe(&state.reading, |_, _, cx| cx.notify()).detach();
        cx.observe(&state.comments, |_, _, cx| cx.notify()).detach();
        doc.update(cx, |doc, cx| doc.reload(cx));

        cx.on_release({
            let host = Host::Doc(name.clone());
            // Threads of its comments have nowhere to go from then on.
            move |this, _| this.places.borrow_mut().begin_host(host, Frame::default())
        })
        .detach();

        Self {
            name,
            state,
            places,
            loaded: None,
            marks: HashSet::new(),
            hovered: None,
            drawn: Rc::default(),
            scroll: ScrollHandle::new(),
            target: None,
        }
    }

    pub fn mark(&mut self, marks: HashSet<String>, cx: &mut Context<Self>) {
        self.marks = marks;
        cx.notify();
    }

    fn show(&mut self, doc: &Doc, cx: &mut Context<Self>) {
        let tags = tags_of(doc);
        let sections = sections_of(doc, &tags);
        let mut before = self.loaded().map(|loaded| loaded.diagrams.clone()).unwrap_or_default();
        let mut diagrams = HashMap::new();

        for (key, text) in sections.iter().flat_map(|section| diagrams_in(&section.blocks)) {
            // One that only moved in the doc keeps its picture.
            let same = before.iter().find(|(_, diagram)| diagram.read(cx).shows(&text)).map(|(key, _)| *key);

            let diagram = same.and_then(|key| before.remove(&key)).unwrap_or_else(|| {
                let (state, places) = (self.state.clone(), self.places.clone());
                let diagram = cx.new(|cx| DiagramView::new(text, state, places, cx));
                cx.subscribe(&diagram, |_, _, asked: &Asked, cx| cx.emit(asked.clone())).detach();
                diagram
            });

            let at = self.key_of(key);
            diagram.update(cx, |diagram, cx| diagram.place(at, doc.links.clone(), cx));
            diagrams.insert(key, diagram);
        }

        let plugin = Tags {
            view: cx.weak_entity(),
            words: tags.iter().map(|(at, tag)| (*at, tag.label().text.clone())).collect(),
        };

        let markdown = MarkdownExtensions::default().raw_html(false).plugin(plugin);
        let loaded = Loaded { path: doc.path.clone(), sections, tags, diagrams, markdown };
        self.loaded = Some(Ok(Rc::new(loaded)));
    }

    /// The doc may have been written a moment ago, so it is read again first.
    pub fn scroll_to(&self, line: usize, cx: &mut Context<Self>) {
        let (server, name) = (self.state.server.clone(), self.name.clone());

        cx.spawn(async move |this, cx| {
            let doc = cx.background_spawn(async move { server.doc(&name) }).await;

            this.update(cx, |this, cx| {
                if let Ok(doc) = doc {
                    this.show(&doc, cx);
                    this.target = Some(line);
                    cx.notify();
                }
            })
        })
        .detach_and_log_err(cx);
    }

    /// Scrolls to the target by where blocks were laid out in this frame.
    fn hold_target(&mut self, view: Bounds<Pixels>, cx: &mut Context<Self>) {
        let Some((line, loaded)) = self.target.zip(self.loaded()) else {
            return;
        };

        let is_settled = loaded.diagrams.values().all(|diagram| diagram.read(cx).is_settled());
        let drawn = self.drawn.borrow();
        let block = drawn.iter().rfind(|block| block.place.lines.0 <= line);
        let offset = self.scroll.offset();
        let top = block.map_or(view.top() + offset.y, |block| block.bounds.top());
        drop(drawn);

        let wanted = offset.y + view.top() + look::TARGET_TOP - top;
        let wanted = wanted.clamp(-self.scroll.max_offset().y, px(0.));

        if (wanted - offset.y).abs() >= px(1.) {
            self.scroll.set_offset(point(offset.x, wanted));
            cx.notify();
        } else if is_settled {
            self.target = None;
        }
    }

    fn loaded(&self) -> Option<&Rc<Loaded>> {
        self.loaded.as_ref()?.as_ref().ok()
    }

    /// Unlike an offset, not the same in another doc.
    fn key_of(&self, at: Offset) -> String {
        format!("{}@{at}", self.name)
    }

    fn block_at(&self, at: Point<Pixels>) -> Option<Place> {
        let is_over = |block: &&DrawnBlock| {
            let across = at.x - block.bounds.left();

            let is_across =
                look::is_in_comment_area(across) || (px(0.)..block.bounds.size.width).contains(&across);

            is_across && (block.bounds.top()..block.bounds.bottom()).contains(&at.y)
        };

        self.drawn.borrow().iter().rfind(is_over).map(|block| block.place)
    }

    fn hover(&mut self, block: Option<Offset>, cx: &mut Context<Self>) {
        if self.hovered != block {
            self.hovered = block;
            cx.notify();
        }
    }

    /// A click left of a block comments on it.
    fn click(&self, at: Point<Pixels>, cx: &mut Context<Self>) {
        let Some((loaded, place)) = self.loaded().zip(self.block_at(at)) else {
            return;
        };

        let left = |block: &DrawnBlock| (block.place == place).then_some(block.bounds.left());

        if self.drawn.borrow().iter().find_map(left).is_some_and(|left| at.x < left) {
            cx.emit(Asked::Comment { path: loaded.path.clone(), lines: place.lines });
        }
    }

    fn is_commented(&self, path: &str, lines: Lines, cx: &App) -> bool {
        self.state.thread_on(path, lines, cx).is_some_and(|thread| thread.status == Status::Open)
    }

    fn sections(&self, loaded: &Loaded, window: &mut Window, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let within = Within { color: cx.theme().foreground, is_nested: false };
        let gaps = section_gaps(&loaded.sections);

        loaded
            .sections
            .iter()
            .zip(gaps)
            .map(|(section, gap)| {
                let blocks = self.stack(loaded, &section.blocks, within, window, cx);
                let section_box = v_flex().relative().mt(px(gap));

                if !section.is_stale {
                    return section_box.children(blocks).into_any_element();
                }

                section_box
                    .id(("section", section.key))
                    .role(Role::Section)
                    .aria_label(STALE)
                    .tooltip(|window, cx| Tooltip::new(STALE).build(window, cx))
                    .test_support()
                    .child(look::stale_bar(cx))
                    .children(blocks)
                    .into_any_element()
            })
            .collect()
    }

    fn stack(
        &self,
        loaded: &Loaded,
        blocks: &[Block],
        within: Within,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Vec<Div> {
        let drawn = blocks.iter().zip(gaps(blocks));

        drawn
            .map(|(block, gap)| div().mt(px(gap)).child(self.block(loaded, block, within, window, cx)))
            .collect()
    }

    fn block(
        &self,
        loaded: &Loaded,
        block: &Block,
        within: Within,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let nested = Within { is_nested: true, ..within };

        match block {
            Block::Text { place, look, text } => {
                let id = ("text", place.key);

                let role = match look {
                    Look::Heading(_) => Role::Heading,
                    Look::Paragraph | Look::InItem => Role::Paragraph,
                };

                let content = look::text(*look).child(Self::text(loaded, id, text, within, cx));

                self.commented(loaded, *place, within, cx)
                    .role(role)
                    .when_some(level(*look), |this, level| this.aria_level(level))
                    .aria_label(text.label.text.clone())
                    .test_support()
                    .child(content)
                    .into_any_element()
            }
            Block::Links { place, tags } => {
                let links: Vec<_> = tags.iter().filter_map(|at| self.tag(loaded, *at, cx)).collect();

                self.commented(loaded, *place, within, cx)
                    .child(look::links().children(links))
                    .into_any_element()
            }
            Block::Diagram { place, .. } => {
                let diagram = loaded.diagrams.get(&place.key).cloned();
                self.commented(loaded, *place, within, cx).children(diagram).into_any_element()
            }
            Block::Code { key, text } => look::code_block(cx)
                .id(("code", *key))
                .role(Role::Code)
                .aria_label(text.clone())
                .overflow_x_scroll()
                .test_support()
                .child(
                    div().whitespace_nowrap().child(
                        SelectableText::new(("code-text", *key), text.clone())
                            .in_paint_order()
                            .selection_color(cx.theme().selection),
                    ),
                )
                .into_any_element(),
            Block::List { is_ordered, items } => {
                let marks = (1..).map(|number| is_ordered.then_some(number));
                let items = self.stack(loaded, items, within, window, cx);

                let marked =
                    |(item, number): (Div, Option<usize>)| item.relative().child(look::list_mark(number, cx));

                look::list().children(items.into_iter().zip(marks).map(marked)).into_any_element()
            }
            Block::Item { place, blocks } => self
                .commented(loaded, *place, within, cx)
                .role(Role::ListItem)
                .aria_label(words(blocks, &loaded.tags))
                .test_support()
                .children(self.stack(loaded, blocks, nested, window, cx))
                .into_any_element(),
            Block::Quote(blocks) => {
                let within = Within { color: cx.theme().muted_foreground, ..within };
                look::quote(cx).children(self.stack(loaded, blocks, within, window, cx)).into_any_element()
            }
            Block::Rule => look::rule(cx).into_any_element(),
            Block::Table { place, rows } => self.table(loaded, *place, rows, within, window, cx),
            Block::Columns(columns) => {
                let columns = columns.iter().map(|column| self.block(loaded, column, within, window, cx));
                look::columns().children(columns.collect::<Vec<_>>()).into_any_element()
            }
            Block::Column { title, blocks } => {
                let blocks = blocks.iter().map(|block| {
                    let margins = block.apart();
                    let block = self.block(loaded, block, within, window, cx);
                    div().pt(px(margins.top)).pb(px(margins.bottom)).child(block)
                });

                let blocks: Vec<_> = blocks.collect();

                look::column()
                    .children(title.as_ref().map(|title| look::column_title(title, cx)))
                    .children(blocks)
                    .into_any_element()
            }
            Block::Tag(at) => h_flex().children(self.tag(loaded, *at, cx)).into_any_element(),
            Block::Unknown { key, blocks } => {
                let color = cx.theme().danger;

                let why = match loaded.tags.get(key) {
                    Some(TagView::Wrong { why, .. }) => why.clone(),
                    _ => String::new(),
                };

                titled(("unknown", *key), why)
                    .role(Role::Group)
                    .text_color(color)
                    .test_support()
                    .children(self.stack(loaded, blocks, Within { color, ..within }, window, cx))
                    .into_any_element()
            }
        }
    }

    /// A block with its margin.
    fn commented(&self, loaded: &Loaded, place: Place, within: Within, cx: &App) -> Stateful<Div> {
        let bar = if self.is_commented(&loaded.path, place.lines, cx) {
            Some(cx.theme().primary)
        } else {
            (self.hovered == Some(place.key)).then_some(cx.theme().border)
        };

        let (drawn, places, path) = (self.drawn.clone(), self.places.clone(), loaded.path.clone());
        let host = Host::Doc(self.name.clone());

        div()
            .id(("block", place.key))
            .relative()
            .on_prepaint(move |bounds, _, _| {
                drawn.borrow_mut().push(DrawnBlock { place, bounds });

                // The outermost block of a line stands for it.
                if !within.is_nested {
                    let mut places = places.borrow_mut();

                    for line in place.lines.0..=place.lines.1 {
                        places.line_at(&host, &path, line, frame_of(bounds));
                    }
                }
            })
            .child(look::comment_area())
            .children(bar.map(look::comment_bar))
    }

    fn text(loaded: &Loaded, id: impl Into<ElementId>, text: &Inline, within: Within, cx: &App) -> TextView {
        TextView::markdown(id, text.markdown.clone())
            .selectable(true)
            .markdown_extensions(loaded.markdown.clone())
            .style(look::text_view(within.color))
            .inline_code_style(look::code_in_text(cx))
    }

    fn table(
        &self,
        loaded: &Loaded,
        place: Place,
        rows: &[Vec<Inline>],
        within: Within,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let count = rows.iter().map(Vec::len).max().unwrap_or_default();

        let widths: Vec<(Pixels, Pixels)> = (0..count)
            .map(|column| {
                let cells =
                    rows.iter().enumerate().filter_map(|(row, cells)| Some((row, cells.get(column)?)));

                let widths = cells.map(|(row, cell)| {
                    let reads: Vec<_> = cell.files.iter().map(|path| self.read_lines(path, cx)).collect();
                    text_widths(cell, &reads, row == 0, window, cx)
                });

                widths.fold((px(0.), px(0.)), |all, cell| (all.0.max(cell.0), all.1.max(cell.1)))
            })
            .collect();

        let rows = rows.iter().enumerate().map(|(row, cells)| {
            let cells = cells.iter().zip(&widths).enumerate().map(|(column, (cell, (least, most)))| {
                let id = SharedString::from(format!("cell-{}-{row}-{column}", place.key));
                let role = if row == 0 { Role::ColumnHeader } else { Role::Cell };

                look::table_cell(row == 0, *least, *most)
                    .id(id.clone())
                    .role(role)
                    .aria_label(cell.label.text.clone())
                    .test_support()
                    .child(Self::text(loaded, id, cell, within, cx))
            });

            look::table_row(row == 0, cx).children(cells)
        });

        self.commented(loaded, place, within, cx)
            .child(v_flex().children(rows))
            .child(look::table_outline(cx))
            .into_any_element()
    }

    fn tag(&self, loaded: &Loaded, at: Offset, cx: &mut Context<Self>) -> Option<AnyElement> {
        let tag = loaded.tags.get(&at)?;
        let danger = cx.theme().danger;

        Some(match tag {
            TagView::Code(link) => self.code_link(at, link, cx),
            TagView::Gone { label, why } => look::mono(cx)
                .text_color(danger)
                .line_through()
                .child(
                    titled(("tag", at), why.clone())
                        .role(Role::Label)
                        .test_support()
                        .child(look::label(label, cx)),
                )
                .into_any_element(),
            TagView::Fact { label, detail } => titled(("tag", at), detail.clone())
                .role(Role::Label)
                .aria_label(label.text.clone())
                .test_support()
                .child(look::label(label, cx))
                .into_any_element(),
            TagView::Wrong { label, why } => titled(("tag", at), why.clone())
                .role(Role::Label)
                .text_color(danger)
                .test_support()
                .child(look::label(label, cx))
                .into_any_element(),
        })
    }

    fn read_lines(&self, path: &str, cx: &App) -> Progress {
        let reading = self.state.reading.read(cx).get();
        reading.and_then(|reading| reading.get(path)).copied().unwrap_or_default()
    }

    fn code_link(&self, at: Offset, link: &CodeLink, cx: &mut Context<Self>) -> AnyElement {
        let key = self.key_of(at);
        let is_marked = self.marks.contains(&key);
        let read = link.lines.is_none().then(|| self.read_lines(&link.path, cx));
        let origin = Origin::Mark { area: Area::Page, key: key.clone() };
        let asked = Asked::Code { path: link.path.clone(), lines: link.lines, origin: Some(origin) };
        let places = self.places.clone();

        let button = look::link(look::label(&link.label, cx))
            .id(("tag", at))
            .role(Role::Button)
            .aria_label(link.label.text.clone())
            .when_some(read, |this, read| {
                this.px_1()
                    .aria_value(share_of(read).to_string())
                    .children(look::read_circle(read, cx))
                    .tooltip(move |window, cx| Tooltip::new(read_words(read)).build(window, cx))
            })
            .when(read.is_none(), |this| this.text_color(cx.theme().primary_foreground))
            .when(is_marked, |this| this.rounded(px(2.)).bg(look::marked(cx)))
            .hover(|style| look::link_hover(style, cx))
            .on_prepaint(move |bounds, _, _| {
                places.borrow_mut().mark_at(Area::Page, &key, frame_of(bounds));
            })
            .test_support()
            .on_click(cx.listener(move |_, _, _, cx| {
                cx.stop_propagation();
                cx.emit(asked.clone());
            }));

        let dot = link.before.as_ref().map(|before| {
            titled(("stale", at), format!("Changed since the doc was saved. It read:\n{before}"))
                .role(Role::Image)
                .test_support()
                .child(look::stale_dot(cx))
        });

        look::mono(cx).child(h_flex().gap_1().child(button).children(dot)).into_any_element()
    }
}

/// With words that show when the pointer rests on it.
fn titled(id: impl Into<ElementId>, title: String) -> Stateful<Div> {
    let title = SharedString::from(title);

    div().id(id).aria_label(title.clone()).when(!title.is_empty(), |this| {
        this.tooltip(move |window, cx| Tooltip::new(title.clone()).build(window, cx))
    })
}

const fn level(look: Look) -> Option<usize> {
    match look {
        Look::Heading(depth) => Some(depth as usize),
        Look::Paragraph | Look::InItem => None,
    }
}

fn words(blocks: &[Block], tags: &HashMap<Offset, TagView>) -> String {
    let words = blocks.iter().flat_map(|block| match block {
        Block::Text { text, .. } => vec![text.label.text.as_str()],
        Block::Links { tags: links, .. } => {
            links.iter().filter_map(|at| tags.get(at)).map(|tag| tag.label().text.as_str()).collect()
        }
        Block::Tag(at) => tags.get(at).map(|tag| tag.label().text.as_str()).into_iter().collect(),
        Block::Diagram { .. }
        | Block::Code { .. }
        | Block::List { .. }
        | Block::Item { .. }
        | Block::Quote(_)
        | Block::Rule
        | Block::Table { .. }
        | Block::Columns(_)
        | Block::Column { .. }
        | Block::Unknown { .. } => Vec::new(),
    });

    words.collect::<Vec<_>>().join(" ")
}

fn diagrams_in(blocks: &[Block]) -> Vec<(Offset, String)> {
    blocks
        .iter()
        .flat_map(|block| match block {
            Block::Diagram { place, text } => vec![(place.key, text.clone())],
            Block::List { items: blocks, .. }
            | Block::Item { blocks, .. }
            | Block::Quote(blocks)
            | Block::Columns(blocks)
            | Block::Column { blocks, .. }
            | Block::Unknown { blocks, .. } => diagrams_in(blocks),
            Block::Text { .. }
            | Block::Links { .. }
            | Block::Code { .. }
            | Block::Rule
            | Block::Table { .. }
            | Block::Tag(_) => Vec::new(),
        })
        .collect()
}

/// How narrow a cell's text can get, a word to a line, and how wide it is in one line.
fn text_widths(
    cell: &Inline,
    reads: &[Progress],
    is_head: bool,
    window: &Window,
    cx: &App,
) -> (Pixels, Pixels) {
    let width = |text: &str, letters: Letters| {
        let mut font = window.text_style().font();
        let mut size = look::text_size();

        match letters {
            Letters::Plain if !is_head => {}
            Letters::Plain | Letters::Strong => font.weight = FontWeight::MEDIUM,
            Letters::Code | Letters::Link => {
                font.family = cx.theme().mono_font_family.clone();
                size = look::code_size();
            }
        }

        let run = TextRun { len: text.len(), font, ..Default::default() };
        window.text_system().layout_line(text, size, &[run], None).width
    };

    let pieces = cell.label.pieces().map(|(text, letters)| {
        // Code stands in a box with room at its sides.
        let sides = if letters == Letters::Code { px(8.) } else { px(0.) };
        let whole = width(text, letters) + sides;

        // A link is one piece of a line.
        let least = if letters == Letters::Link {
            whole
        } else {
            text.split_whitespace().map(|word| width(word, letters)).fold(px(0.), Pixels::max) + sides
        };

        (least, whole)
    });

    let reads: Pixels = reads.iter().map(|lines| circle_side(lines.total) + look::READ_SIDES).sum();

    // A line that fits to the pixel would wrap after rounding.
    let (least, most) = pieces.fold((px(0.), px(0.)), |all, piece| (all.0.max(piece.0), all.1 + piece.1));
    ((least + reads).ceil(), (most + reads).ceil())
}

/// Draws the doc's tags where the Markdown has pictures for them.
struct Tags {
    view: WeakEntity<DocView>,
    words: HashMap<Offset, String>,
}

impl MarkdownPlugin for Tags {
    fn name(&self) -> &'static str {
        "tag"
    }

    fn parse(&self, node: &mdast::Node, _: &MarkdownParseContext<'_>) -> Option<MarkdownNode> {
        let mdast::Node::Image(image) = node else {
            return None;
        };

        let at = tag_of(&image.url)?;

        Some(MarkdownNode::new(self.name(), at).text(self.words.get(&at)?.clone()))
    }

    fn render_inline(
        &self,
        node: &MarkdownNode,
        context: &InlineRenderContext,
        window: &mut Window,
        cx: &mut App,
    ) -> Option<InlineElement> {
        let at = *node.data::<Offset>()?;

        let (element, is_code) = self
            .view
            .update(cx, |view, cx| {
                let loaded = view.loaded()?.clone();
                let is_code = matches!(loaded.tags.get(&at), Some(TagView::Code(_) | TagView::Gone { .. }));

                Some((view.tag(&loaded, at, cx)?, is_code))
            })
            .ok()??;

        let mut font = context.text_style().font();
        let size = if is_code { look::code_size() } else { context.font_size() };

        if is_code {
            font.family = cx.theme().mono_font_family.clone();
        }

        // Not `TextSystem::baseline_offset`, which takes the descent with the wrong sign.
        let run = TextRun { len: 1, font, ..Default::default() };
        let letters = window.text_system().layout_line(" ", size, &[run], None);
        let line = context.line_height() * (size / context.font_size());
        let baseline = (line + letters.ascent - letters.descent) / 2.;

        Some(InlineElement::new(element).with_baseline(baseline))
    }
}

impl Render for DocView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let (places, drawn, host) = (self.places.clone(), self.drawn.clone(), Host::Doc(self.name.clone()));

        let view = cx.weak_entity();

        let content = match &self.loaded {
            None => Vec::new(),
            Some(Ok(loaded)) => self.sections(loaded, window, cx),
            Some(Err(BrokenLink { doc, line, problem })) => {
                let note = problem_note(format!("{doc}.md:{line} {problem}"));
                vec![note.text_color(cx.theme().danger).into_any_element()]
            }
        };

        div()
            .relative()
            .size_full()
            .child(div().absolute().inset_0().on_prepaint(move |bounds, _, _| {
                let mut places = places.borrow_mut();
                places.begin_area(Area::Page, frame_of(bounds));
                places.begin_host(host.clone(), frame_of(bounds));
                drawn.borrow_mut().clear();
            }))
            .child(
                div()
                    .id("doc")
                    .size_full()
                    .overflow_y_scroll()
                    .track_scroll(&self.scroll)
                    .vertical_scrollbar(&self.scroll)
                    .on_scroll(cx.listener(|this, _, _, _| this.target = None))
                    .child(
                        look::article()
                            .id("article")
                            .on_mouse_move(cx.listener(|this, event: &MouseMoveEvent, _, cx| {
                                let block = this.block_at(event.position).map(|place| place.key);
                                this.hover(block, cx);
                            }))
                            .on_hover(cx.listener(|this, is_over: &bool, _, cx| {
                                if !is_over {
                                    this.hover(None, cx);
                                }
                            }))
                            .on_click(cx.listener(|this, event: &ClickEvent, _, cx| {
                                this.click(event.position(), cx);
                            }))
                            .children(content),
                    ),
            )
            .child(div().absolute().inset_0().on_prepaint(move |bounds, _, cx| {
                // What it changes is drawn in the next frame.
                cx.defer(move |cx| _ = view.update(cx, |this, cx| this.hold_target(bounds, cx)));
            }))
    }
}
