//! The syntax tree of a file, read where it lies in the bytes TypeScript sends: a table of nodes, each followed by its
//! first child and pointing at its next sibling. As in `dist/api/node` of its package.

mod kind;
mod text;

pub use kind::{Kind, Part};

use anyhow::{Context as _, Result, bail};
use std::hash::{Hash, Hasher};
use std::path::PathBuf;
use std::rc::Rc;
use text::Text;

const VERSION: u32 = 10;

/// Where the header holds what, in bytes.
mod header {
    pub const VERSION: usize = 0;
    pub const STRING_ENDS: usize = 24;
    pub const STRINGS: usize = 28;
    pub const EXTENDED: usize = 32;
    pub const NODES: usize = 40;
    pub const FILE_ID: usize = 44;
}

/// The same for a node.
mod node {
    pub const LEN: usize = 28;
    pub const KIND: usize = 0;
    pub const FROM: usize = 4;
    pub const TO: usize = 8;
    pub const NEXT: usize = 12;
    pub const PARENT: usize = 16;
    pub const DATA: usize = 20;
}

/// Stands among the nodes in place of a kind: the nodes after it are one part of their parent.
const LIST: u32 = u32::MAX;
/// Two bits of a node's data say what the rest is: its parts, a string, or a place among the extended data.
const DATA_TYPE: u32 = 0xc000_0000;
const EXTENDED: u32 = 0x8000_0000;
const DATA_INDEX: u32 = 0x00ff_ffff;
/// Where the extended data of a file names it; its text comes first.
const PATH: usize = 4;
const EVERY_PART: u32 = 0xff;
const ROOT: usize = 1;

pub struct SourceFile {
    bytes: Vec<u8>,
    /// TypeScript's own number for this text of the file.
    pub id: u64,
    pub path: PathBuf,
    nodes: usize,
    string_ends: usize,
    strings: usize,
    extended: usize,
    text: Text,
}

impl SourceFile {
    pub fn decode(bytes: Vec<u8>) -> Result<Self> {
        let id = bytes.get(header::FILE_ID..header::FILE_ID + 8).context("TypeScript sent half a file")?;

        let mut file = Self {
            id: u64::from_le_bytes(id.try_into()?),
            path: PathBuf::new(),
            nodes: 0,
            string_ends: 0,
            strings: 0,
            extended: 0,
            text: Text::of(String::new()),
            bytes,
        };

        let version = file.number(header::VERSION) >> 24;

        if version != VERSION {
            bail!("TypeScript sends syntax trees of version {version}, and {VERSION} is what is read here");
        }

        file.nodes = file.number(header::NODES) as usize;
        file.string_ends = file.number(header::STRING_ENDS) as usize;
        file.strings = file.number(header::STRINGS) as usize;
        file.extended = file.number(header::EXTENDED) as usize;
        file.text = Text::of(file.text_of(ROOT));
        let about = file.extended + (file.field(ROOT, node::DATA) & DATA_INDEX) as usize;
        file.path = file.string(file.number(about + PATH) as usize).into();
        Ok(file)
    }

    pub fn root(self: &Rc<Self>) -> Node {
        Node { file: self.clone(), index: ROOT }
    }

    pub fn node(self: &Rc<Self>, index: usize) -> Result<Node> {
        let end = self.nodes + (index + 1) * node::LEN;

        if index < ROOT || end > self.bytes.len() {
            bail!("TypeScript named a node that isn't in its file");
        }

        Ok(Node { file: self.clone(), index })
    }

    /// The name that stands at a line, counted from 1, and a column.
    pub fn name_at(self: &Rc<Self>, line: usize, column: usize) -> Option<Node> {
        let position = self.text.position_of(line.checked_sub(1)?, column)?;
        let mut node = self.root();

        while node.kind() != Kind::Identifier {
            node =
                node.children().into_iter().find(|child| (child.from()..child.to()).contains(&position))?;
        }

        Some(node)
    }

    fn number(&self, at: usize) -> u32 {
        let bytes = self.bytes.get(at..at + 4).and_then(|bytes| bytes.try_into().ok());
        u32::from_le_bytes(bytes.unwrap_or_default())
    }

    fn field(&self, index: usize, field: usize) -> u32 {
        self.number(self.nodes + index * node::LEN + field)
    }

    fn string(&self, index: usize) -> String {
        let at = self.string_ends + index * 4;
        let (from, to) = (self.number(at) as usize, self.number(at + 4) as usize);
        let bytes = self.bytes.get(self.strings + from..self.strings + to).unwrap_or_default();
        String::from_utf8_lossy(bytes).into_owned()
    }

    fn text_of(&self, index: usize) -> String {
        let place = (self.field(index, node::DATA) & DATA_INDEX) as usize;

        let is_extended = self.field(index, node::DATA) & DATA_TYPE == EXTENDED;
        self.string(if is_extended { self.number(self.extended + place) as usize } else { place })
    }

    /// Nodes and lists right under a node, comments of documentation left out.
    fn under(&self, index: usize) -> impl Iterator<Item = usize> {
        let first = index + 1;
        let has_any = self.field(first, node::PARENT) as usize == index;

        std::iter::successors(has_any.then_some(first), |index| self.next(*index))
            .filter(|index| Kind::numbered(self.field(*index, node::KIND)) != Kind::JSDoc)
    }

    fn next(&self, index: usize) -> Option<usize> {
        Some(self.field(index, node::NEXT) as usize).filter(|next| *next != 0)
    }

    fn is_list(&self, index: usize) -> bool {
        self.field(index, node::KIND) == LIST
    }
}

/// Two are equal when they are one node of one text of a file.
#[derive(Clone)]
pub struct Node {
    file: Rc<SourceFile>,
    index: usize,
}

impl PartialEq for Node {
    fn eq(&self, other: &Self) -> bool {
        (self.file.id, self.index) == (other.file.id, other.index)
    }
}

impl Eq for Node {}

impl Hash for Node {
    fn hash<H: Hasher>(&self, state: &mut H) {
        (self.file.id, self.index).hash(state);
    }
}

impl Node {
    pub fn kind(&self) -> Kind {
        Kind::numbered(self.file.field(self.index, node::KIND))
    }

    pub fn is(&self, kind: Kind) -> bool {
        self.kind() == kind
    }

    /// How TypeScript is told of the node.
    pub fn handle(&self) -> String {
        format!("{}.#{}", self.index, self.file.id)
    }

    pub fn parent(&self) -> Option<Self> {
        if self.index == ROOT {
            return None;
        }

        let mut index = self.file.field(self.index, node::PARENT) as usize;

        while self.file.is_list(index) {
            index = self.file.field(index, node::PARENT) as usize;
        }

        Some(self.beside(index))
    }

    /// This node and what it stands in, up to the statement at the top level of its file.
    pub fn upwards(&self) -> impl Iterator<Item = Self> {
        std::iter::successors(Some(self.clone()), Self::parent).take_while(|node| !node.is(Kind::SourceFile))
    }

    pub fn children(&self) -> Vec<Self> {
        let mut children = Vec::new();

        for index in self.file.under(self.index) {
            if self.file.is_list(index) {
                children.extend(self.listed(index));
            } else {
                children.push(self.beside(index));
            }
        }

        children
    }

    /// Everything inside the node, in the order of the text.
    pub fn descendants(&self) -> impl Iterator<Item = Self> {
        self.descendants_outside(|_| false)
    }

    /// What is inside some nodes is left out, though not those nodes.
    pub fn descendants_outside(&self, is_closed: impl Fn(&Self) -> bool) -> impl Iterator<Item = Self> {
        let mut ahead = self.children();
        ahead.reverse();

        std::iter::from_fn(move || {
            let node = ahead.pop()?;

            if !is_closed(&node) {
                ahead.extend(node.children().into_iter().rev());
            }

            Some(node)
        })
    }

    pub fn part(&self, part: Part) -> Option<Self> {
        self.index_of(part).map(|index| self.beside(index))
    }

    /// The nodes of a part that is a list; none when the node has no such part.
    pub fn list(&self, part: Part) -> Vec<Self> {
        self.index_of(part).map(|index| self.listed(index).collect()).unwrap_or_default()
    }

    pub fn name(&self) -> Option<Self> {
        self.part(Part::Name)
    }

    pub fn expression(&self) -> Option<Self> {
        self.part(Part::Expression)
    }

    /// The node as it is written, without what stands before it.
    pub fn source(&self) -> &str {
        self.file.text.between(self.start(), self.to())
    }

    pub fn from(&self) -> usize {
        self.file.field(self.index, node::FROM) as usize
    }

    pub fn to(&self) -> usize {
        self.file.field(self.index, node::TO) as usize
    }

    pub fn start(&self) -> usize {
        let is_missing = self.from() == self.to() && !self.is(Kind::EndOfFile);
        if is_missing { self.from() } else { self.file.text.skip_trivia(self.from()) }
    }

    /// The line, counted from 1, and the column.
    pub fn place(&self) -> (usize, usize) {
        let (line, column) = self.file.text.place_of(self.start());
        (line + 1, column)
    }

    pub fn line(&self) -> usize {
        self.place().0
    }

    fn index_of(&self, part: Part) -> Option<usize> {
        let slot = self.kind().slot_of(part)?;
        let data = self.file.field(self.index, node::DATA);
        let present = if data & DATA_TYPE == 0 { data & EVERY_PART } else { EVERY_PART };

        if present & (1 << slot) == 0 {
            return None;
        }

        let before = (present & ((1 << slot) - 1)).count_ones();
        self.file.under(self.index).nth(before as usize)
    }

    fn listed(&self, list: usize) -> impl Iterator<Item = Self> {
        let is_empty = self.file.field(list, node::DATA) == 0;
        let first = (!is_empty).then_some(list + 1);
        std::iter::successors(first, |index| self.file.next(*index)).map(|index| self.beside(index))
    }

    fn beside(&self, index: usize) -> Self {
        Self { file: self.file.clone(), index }
    }
}
