//! What TypeScript knows of the projects that are open: their files, names and types.

use super::process::Process;
use super::syntax::{Node, SourceFile};
use anyhow::{Context as _, Result, bail};
use serde::de::{DeserializeOwned, IgnoredAny};
use serde::{Deserialize, Serialize};
use std::cell::RefCell;
use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::process::Child;
use std::rc::Rc;
use std::sync::{Arc, Mutex};

mod symbol_flags {
    pub const ALIAS: u32 = 1 << 21;
}

mod type_flags {}

pub struct Session {
    process: Process,
    /// By TypeScript's number for them: one that changed gets another.
    files: RefCell<HashMap<u64, Rc<SourceFile>>>,
}

#[derive(Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Changes<'a> {
    pub open_projects: Vec<&'a Path>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub file_notifications: Option<FileChanges>,
}

#[derive(Default, Serialize)]
pub struct FileChanges {
    pub changed: Vec<PathBuf>,
    pub created: Vec<PathBuf>,
    pub deleted: Vec<PathBuf>,
}

#[derive(Serialize)]
struct Update<'a> {
    snapshot: u64,
    changes: &'a Changes<'a>,
}

#[derive(Serialize)]
struct Release {
    snapshot: u64,
}

#[derive(Serialize)]
struct OfFile<'a, T> {
    file: &'a T,
}

#[derive(Deserialize)]
struct SnapshotMade {
    snapshot: u64,
    projects: Vec<ProjectMade>,
    changes: Option<SnapshotChanges>,
}

#[derive(Default, Deserialize)]
#[serde(rename_all = "camelCase")]
struct SnapshotChanges {
    #[serde(default)]
    removed_projects: Vec<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ProjectMade {
    id: String,
    handle: u64,
    #[serde(default)]
    config_file_name: PathBuf,
    parsed_command_line: ParsedConfig,
}

#[derive(Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ParsedConfig {
    pub file_names: Vec<String>,
    #[serde(default)]
    pub project_references: Vec<Reference>,
}

#[derive(Clone, Deserialize)]
pub struct Reference {
    pub path: PathBuf,
}

impl Session {
    pub fn start(program: &Path, root: &Path) -> Result<Self> {
        let process = Process::start(program, root)?;
        let _: IgnoredAny = process.ask("initialize", &())?;
        Ok(Self { process, files: RefCell::default() })
    }

    pub fn is_broken(&self) -> bool {
        self.process.is_broken()
    }

    pub fn program(&self) -> Arc<Mutex<Child>> {
        self.process.program()
    }

    pub fn parse_config(&self, config: &Path) -> Result<ParsedConfig> {
        self.process.ask("parseConfigFile", &OfFile { file: &config })
    }

    /// For the old texts of files that changed aren't asked about again.
    pub fn forget_files(&self, is_changed: impl Fn(&Path) -> bool) {
        self.files.borrow_mut().retain(|_, file| !is_changed(&file.path));
    }

    fn keep(&self, bytes: Vec<u8>) -> Result<Rc<SourceFile>> {
        let file = SourceFile::decode(bytes)?;
        Ok(self.files.borrow_mut().entry(file.id).or_insert_with(|| Rc::new(file)).clone())
    }
}

/// The projects as they were when it was made; TypeScript keeps it until nobody holds it here.
pub struct Snapshot {
    session: Rc<Session>,
    id: u64,
    projects: BTreeMap<String, Rc<ProjectInfo>>,
}

struct ProjectInfo {
    handle: u64,
    config: PathBuf,
    parsed: ParsedConfig,
}

impl Snapshot {
    pub fn first(session: Rc<Session>, changes: &Changes<'_>) -> Result<Rc<Self>> {
        let made = session.process.ask("createSnapshot", changes)?;
        Ok(Rc::new(Self::of(session, made, BTreeMap::new())))
    }

    pub fn next(self: &Rc<Self>, changes: &Changes<'_>) -> Result<Rc<Self>> {
        let made: SnapshotMade =
            self.session.process.ask("updateSnapshot", &Update { snapshot: self.id, changes })?;

        // TypeScript counts one more who holds it.
        if made.snapshot == self.id {
            self.release()?;
            return Ok(self.clone());
        }

        Ok(Rc::new(Self::of(self.session.clone(), made, self.projects.clone())))
    }

    fn of(session: Rc<Session>, made: SnapshotMade, mut projects: BTreeMap<String, Rc<ProjectInfo>>) -> Self {
        for removed in made.changes.unwrap_or_default().removed_projects {
            projects.remove(&removed);
        }

        for ProjectMade { id, handle, config_file_name, parsed_command_line } in made.projects {
            let info = ProjectInfo { handle, config: config_file_name, parsed: parsed_command_line };
            projects.insert(id, Rc::new(info));
        }

        Self { session, id: made.snapshot, projects }
    }

    pub fn project(self: &Rc<Self>, config: &Path) -> Option<Project> {
        self.projects.values().find(|info| info.config == config).map(|info| self.project_of(info))
    }

    pub fn projects(self: &Rc<Self>) -> impl Iterator<Item = Project> {
        self.projects.values().map(|info| self.project_of(info))
    }

    fn project_of(self: &Rc<Self>, info: &Rc<ProjectInfo>) -> Project {
        Project { snapshot: self.clone(), info: info.clone() }
    }

    fn release(&self) -> Result<()> {
        let _: IgnoredAny = self.session.process.ask("release", &Release { snapshot: self.id })?;
        Ok(())
    }
}

impl Drop for Snapshot {
    fn drop(&mut self) {
        if self.session.is_broken() {
            return;
        }

        // It may also have ended by now, and then keeps nothing.
        if let Err(error) = self.release()
            && !self.session.is_broken()
        {
            eprintln!("TypeScript keeps what it doesn't need: {error:#}");
        }
    }
}

/// A tsconfig with all its files, as of one snapshot.
#[derive(Clone)]
pub struct Project {
    snapshot: Rc<Snapshot>,
    info: Rc<ProjectInfo>,
}

#[derive(Serialize)]
struct Question<T> {
    snapshot: u64,
    project: u64,
    #[serde(flatten)]
    about: T,
}

#[derive(Serialize)]
#[serde(untagged, rename_all_fields = "camelCase")]
enum About<'a> {
    File { file: &'a Path },
    Positions { file: &'a Path, positions: Vec<usize> },
    Node { location: String },
    Name { node: String, position: usize },
    Symbol { symbol: &'a SymbolReference },
}

#[derive(Clone, Debug, Deserialize)]
pub struct Symbol {
    reference: SymbolReference,
    flags: u32,
    #[serde(default)]
    declarations: Vec<String>,
}

/// Sent back to TypeScript as it came.
#[derive(Clone, Debug, Serialize, Deserialize)]
struct SymbolReference {
    kind: u8,
    id: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    file: Option<FileReference>,
    #[serde(skip_serializing_if = "Option::is_none")]
    snapshot: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    project: Option<u64>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct FileReference {
    file_name: String,
    path: String,
    content_hash: String,
    parse_options_key: String,
    script_kind: u32,
    node_id: String,
}

impl Symbol {
    /// The first of the places that declare it.
    pub fn declaration(&self) -> Result<Option<Declaration<'_>>> {
        self.declarations
            .first()
            .map(|handle| Declaration::parse(handle, self.reference.file.as_ref()))
            .transpose()
    }
}

/// Where a node is, before its file is asked for.
pub struct Declaration<'a> {
    index: usize,
    file: u64,
    pub path: &'a Path,
    owner: Option<&'a FileReference>,
}

impl<'a> Declaration<'a> {
    /// By a handle that comes without its file.
    pub fn at(handle: &'a str) -> Result<Self> {
        Self::parse(handle, None)
    }

    /// `index.kind.#file.path`
    fn parse(handle: &'a str, owner: Option<&'a FileReference>) -> Result<Self> {
        let mut parts = handle.splitn(4, '.');
        let mut next = || parts.next().with_context(|| format!("TypeScript named a node {handle}"));
        let index = next()?.parse()?;
        next()?;
        let file = next()?.trim_start_matches('#').parse()?;
        Ok(Self { index, file, path: Path::new(next()?), owner })
    }
}

#[derive(Deserialize)]
struct References {
    #[serde(default)]
    references: Vec<String>,
}

impl Project {
    pub fn config(&self) -> &Path {
        &self.info.config
    }

    pub fn parsed(&self) -> &ParsedConfig {
        &self.info.parsed
    }

    pub fn source(&self, file: &Path) -> Result<Option<Rc<SourceFile>>> {
        let bytes =
            self.session().process.ask_bytes("getSourceFile", &self.question(About::File { file }))?;

        if bytes.is_empty() { Ok(None) } else { self.session().keep(bytes).map(Some) }
    }

    pub fn resolve(&self, Declaration { index, file, path, owner }: &Declaration<'_>) -> Result<Node> {
        let known = self.session().files.borrow().get(file).cloned();

        let source = match (known, owner) {
            (Some(known), _) => known,
            (None, Some(owner)) => {
                let question = OfFile { file: owner };
                self.session().keep(self.session().process.ask_bytes("getCachedSourceFile", &question)?)?
            }
            (None, None) => {
                self.source(path)?.with_context(|| format!("{} isn't in the project", path.display()))?
            }
        };

        if source.id != *file {
            bail!("{} isn't what it was", path.display());
        }

        source.node(*index)
    }

    pub fn symbols_at(&self, file: &Path, names: &[Node]) -> Result<Vec<Option<Symbol>>> {
        let positions = names.iter().map(Node::start).collect();
        self.ask("getSymbolsAtPositions", About::Positions { file, positions })
    }

    /// The variable `{name}` reads, in a node that declares a property as well.
    pub fn shorthand_value(&self, node: &Node) -> Result<Option<Symbol>> {
        self.ask("getShorthandAssignmentValueSymbol", About::Node { location: node.handle() })
    }

    /// What an imported name stands for in the file it comes from.
    pub fn through_imports(&self, symbol: Symbol) -> Result<Symbol> {
        if symbol.flags & symbol_flags::ALIAS == 0 {
            return Ok(symbol);
        }

        let found: Option<Symbol> =
            self.ask("getAliasedSymbol", About::Symbol { symbol: &symbol.reference })?;

        Ok(found.unwrap_or(symbol))
    }

    /// Every place in the project where what a name stands for is named, as handles of nodes.
    pub fn references(&self, name: &Node) -> Result<Vec<String>> {
        let about = About::Name { node: name.handle(), position: name.start() };
        let found: Vec<References> = self.ask_all("getReferencedSymbolsForNode", about)?;
        Ok(found.into_iter().flat_map(|found| found.references).collect())
    }

    fn session(&self) -> &Session {
        &self.snapshot.session
    }

    fn question<T>(&self, about: T) -> Question<T> {
        Question { snapshot: self.snapshot.id, project: self.info.handle, about }
    }

    fn ask<T: DeserializeOwned>(&self, method: &str, about: About<'_>) -> Result<T> {
        self.session().process.ask(method, &self.question(about))
    }

    /// TypeScript says nothing instead of an empty list.
    fn ask_all<T: DeserializeOwned>(&self, method: &str, about: About<'_>) -> Result<Vec<T>> {
        Ok(self.ask::<Option<Vec<T>>>(method, about)?.unwrap_or_default())
    }
}
