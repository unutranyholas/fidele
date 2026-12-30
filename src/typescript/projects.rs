//! Projects in a checkout, from the tsconfig nearest each file or one it references, as the editor finds them.

use super::checker::{Changes, FileChanges, Project, Session, Snapshot, Symbol};
use super::syntax::{Kind, Node, Part, SourceFile};
use crate::api::{Link, Target};
use crate::checkout::{Checkout, slashed};
use anyhow::Result;
use std::cell::RefCell;
use std::collections::{BTreeSet, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::process::Child;
use std::rc::Rc;
use std::sync::{Arc, Mutex};

const SCRIPTS: &[&str] =
    &["ts", "tsx", "js", "jsx", "mts", "mtsx", "mjs", "mjsx", "cts", "ctsx", "cjs", "cjsx"];

pub struct Projects {
    root: PathBuf,
    /// As the disk names it: TypeScript hands paths back in small letters where their case doesn't matter.
    real_root: PathBuf,
    session: Rc<Session>,
    snapshot: RefCell<Option<Rc<Snapshot>>>,
    opened: RefCell<BTreeSet<PathBuf>>,
    found: RefCell<Found>,
}

/// A changed file can change what any other resolves to, so all of it is looked up again after one.
#[derive(Default)]
struct Found {
    configs: HashMap<PathBuf, Rc<Config>>,
    owners: HashMap<PathBuf, PathBuf>,
    links: HashMap<String, Vec<Link>>,
    relative: HashMap<PathBuf, Option<String>>,
}

/// What a tsconfig includes, its paths in the form they are compared in, and the configs it references.
#[derive(Default)]
struct Config {
    files: HashSet<String>,
    references: Vec<PathBuf>,
}

impl Projects {
    pub fn of(checkout: &Checkout, program: &Path) -> Result<Self> {
        Ok(Self {
            root: checkout.root().to_owned(),
            real_root: dunce::canonicalize(checkout.root())?,
            session: Rc::new(Session::start(program, checkout.root())?),
            snapshot: RefCell::default(),
            opened: RefCell::default(),
            found: RefCell::default(),
        })
    }

    pub fn is_broken(&self) -> bool {
        self.session.is_broken()
    }

    /// TypeScript's own, to end it from another thread.
    pub fn program(&self) -> Arc<Mutex<Child>> {
        self.session.program()
    }

    pub fn changed(&self, paths: &[String]) -> Result<()> {
        *self.found.borrow_mut() = Found::default();

        let Some(before) = self.snapshot.borrow().clone() else {
            return Ok(());
        };

        self.opened.borrow_mut().retain(|config| config.exists());
        let mut changes = FileChanges::default();

        // The disk doesn't say what happened to a file: it is new if no project had it.
        for file in paths.iter().map(|path| self.root.join(path)) {
            if !file.exists() {
                changes.deleted.push(file);
            } else if had(&before, &file)? {
                changes.changed.push(file);
            } else {
                changes.created.push(file);
            }
        }

        let changed: HashSet<_> = paths.iter().map(|path| comparable(&self.root.join(path))).collect();

        self.session.forget_files(|file| changed.contains(&comparable(file)));
        // Projects that aren't named again keep the old text.
        let opened = self.opened.borrow();
        let open_projects = opened.iter().map(PathBuf::as_path).collect();
        let after = before.next(&Changes { open_projects, file_notifications: Some(changes) })?;
        *self.snapshot.borrow_mut() = Some(after);
        Ok(())
    }

    pub fn links_of(&self, path: &str) -> Result<Vec<Link>> {
        if let Some(known) = self.found.borrow().links.get(path) {
            return Ok(known.clone());
        }

        let links = self.find_links(path)?;
        self.found.borrow_mut().links.insert(path.to_owned(), links.clone());
        Ok(links)
    }

    fn find_links(&self, path: &str) -> Result<Vec<Link>> {
        let file = self.root.join(path);

        let Some((project, source)) = self.source(&file)? else {
            return Ok(Vec::new());
        };

        let names: Vec<_> = source.root().descendants().filter(|node| node.is(Kind::Identifier)).collect();

        if names.is_empty() {
            return Ok(Vec::new());
        }

        let declared_here: HashSet<_> = declared_values(&source.root()).into_iter().collect();
        let symbols = project.symbols_at(&file, &names)?;
        let mut links = Vec::new();

        for (name, symbol) in names.iter().zip(symbols) {
            let (line, from) = name.place();
            let to = from + name.source().encode_utf16().count();

            if declared_here.contains(name) {
                links.push(Link::Usages { line, from, to });
            } else if let Some(target) = self.definition_of(symbol, &project)?
                && (target.path != path || target.line != line)
            {
                links.push(Link::Definition { line, from, to, target });
            }
        }

        Ok(links)
    }

    /// Where what a name stands for is declared, through imports.
    fn definition_of(&self, symbol: Option<Symbol>, project: &Project) -> Result<Option<Target>> {
        let Some(mut symbol) = symbol else {
            return Ok(None);
        };

        let declaration =
            symbol.declaration()?.map(|declaration| project.resolve(&declaration)).transpose()?;

        // `{name}` declares a property and reads a variable: the variable is the one worth following.
        if let Some(property) = declaration.filter(|node| node.is(Kind::ShorthandPropertyAssignment))
            && let Some(variable) = project.shorthand_value(&property)?
        {
            symbol = variable;
        }

        self.target_of(&project.through_imports(symbol)?, project)
    }

    fn target_of(&self, symbol: &Symbol, project: &Project) -> Result<Option<Target>> {
        let Some(declaration) = symbol.declaration()? else {
            return Ok(None);
        };

        let Some(path) = self.relative(declaration.path) else {
            return Ok(None);
        };

        let node = project.resolve(&declaration)?;
        Ok(Some(Target { path, line: node.name().unwrap_or(node).line() }))
    }

    /// From the checkout's root; nothing for a file outside of it, or one that is gone.
    pub fn relative(&self, file: &Path) -> Option<String> {
        if let Some(known) = self.found.borrow().relative.get(file) {
            return known.clone();
        }

        let real = dunce::canonicalize(file).ok();
        let inside = real.as_ref().and_then(|real| real.strip_prefix(&self.real_root).ok());
        let path = inside.and_then(slashed);
        self.found.borrow_mut().relative.insert(file.to_owned(), path.clone());
        path
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    fn source(&self, file: &Path) -> Result<Option<(Project, Rc<SourceFile>)>> {
        let Some(project) = self.project_for(file)? else {
            return Ok(None);
        };

        Ok(project.source(file)?.map(|source| (project, source)))
    }

    pub fn project_for(&self, file: &Path) -> Result<Option<Project>> {
        let Some(nearest) = self.nearest_config(file) else {
            return Ok(None);
        };

        let project = self.open(&nearest)?;

        if project.as_ref().is_none_or(|project| project.parsed().project_references.is_empty()) {
            return Ok(project);
        }

        let known = self.found.borrow().owners.get(file).cloned();

        if let Some(owner) = known {
            return self.open(&owner);
        }

        let owner = self.owner_of(file, nearest)?;
        self.found.borrow_mut().owners.insert(file.to_owned(), owner.clone());
        self.open(&owner)
    }

    /// The config that includes a file, else one whose files import it, among the nearest one and those it references.
    fn owner_of(&self, file: &Path, nearest: PathBuf) -> Result<PathBuf> {
        // Grows while it is walked, and holds each config once: references may go in a circle.
        let mut configs = vec![nearest.clone()];
        let mut at = 0;

        while let Some(path) = configs.get(at).cloned() {
            let config = self.config_at(&path)?;

            if config.files.contains(&comparable(file)) {
                return Ok(path);
            }

            for reference in &config.references {
                if !configs.contains(reference) {
                    configs.push(reference.clone());
                }
            }

            at += 1;
        }

        // Opening every project is slow, and none has a text like a readme.
        if !is_script(file) {
            return Ok(nearest);
        }

        for config in configs {
            if let Some(project) = self.open(&config)?
                && project.source(file)?.is_some()
            {
                return Ok(config);
            }
        }

        Ok(nearest)
    }

    fn config_at(&self, path: &Path) -> Result<Rc<Config>> {
        if let Some(known) = self.found.borrow().configs.get(path) {
            return Ok(known.clone());
        }

        let config = Rc::new(self.read_config(path)?);
        self.found.borrow_mut().configs.insert(path.to_owned(), config.clone());
        Ok(config)
    }

    /// Reading a config that isn't open costs much less than opening it, which loads all its files.
    fn read_config(&self, path: &Path) -> Result<Config> {
        if !path.exists() {
            return Ok(Config::default());
        }

        let open = self.snapshot.borrow().as_ref().and_then(|snapshot| snapshot.project(path));

        let parsed = match open {
            Some(project) => project.parsed().clone(),
            None => self.session.parse_config(path)?,
        };

        Ok(Config {
            files: parsed.file_names.iter().map(|file| comparable(Path::new(file))).collect(),
            references: parsed.project_references.into_iter().map(|to| referenced_config(to.path)).collect(),
        })
    }

    fn open(&self, config: &Path) -> Result<Option<Project>> {
        // TypeScript wouldn't notice a config that is made after it was asked to open it.
        if !config.exists() {
            return Ok(None);
        }

        let is_new = self.opened.borrow_mut().insert(config.to_owned());
        let before = self.snapshot.borrow().clone();

        let snapshot = match before {
            Some(snapshot) if !is_new => snapshot,
            before => {
                let opened = self.opened.borrow();
                let open_projects = opened.iter().map(PathBuf::as_path).collect();
                let changes = Changes { open_projects, file_notifications: None };

                let after = match before {
                    Some(before) => before.next(&changes)?,
                    None => Snapshot::first(self.session.clone(), &changes)?,
                };

                *self.snapshot.borrow_mut() = Some(after.clone());
                after
            }
        };

        Ok(snapshot.project(config))
    }

    fn nearest_config(&self, file: &Path) -> Option<PathBuf> {
        file.ancestors()
            .skip(1)
            .take_while(|folder| folder.starts_with(&self.root))
            .map(|folder| folder.join("tsconfig.json"))
            .find(|config| config.exists())
    }
}

fn had(snapshot: &Rc<Snapshot>, file: &Path) -> Result<bool> {
    for project in snapshot.projects() {
        if project.source(file)?.is_some() {
            return Ok(true);
        }
    }

    Ok(false)
}

/// Names of the functions and variables a file declares at its top level.
fn declared_values(root: &Node) -> Vec<Node> {
    root.list(Part::Statements)
        .iter()
        .flat_map(|statement| {
            let is_function = statement.is(Kind::FunctionDeclaration);
            if is_function { vec![statement.clone()] } else { variables_of(statement) }
        })
        .filter_map(|declaration| declaration.name())
        .flat_map(|name| names_bound(&name))
        .collect()
}

/// What `const a = 1, b = 2;` declares; nothing for any other statement.
pub fn variables_of(statement: &Node) -> Vec<Node> {
    statement.part(Part::DeclarationList).map(|list| list.list(Part::Declarations)).unwrap_or_default()
}

/// The names in `a`, `{ a, b: c }` or `[a, [b]]`.
fn names_bound(name: &Node) -> Vec<Node> {
    if name.is(Kind::Identifier) {
        return vec![name.clone()];
    }

    name.list(Part::Elements).iter().filter_map(Node::name).flat_map(|name| names_bound(&name)).collect()
}

fn is_script(file: &Path) -> bool {
    file.extension().is_some_and(|ending| SCRIPTS.iter().any(|script| ending == *script))
}

/// Where the disk makes no difference between small and capital letters, and elsewhere two such files are rare.
fn comparable(file: &Path) -> String {
    slashed(file).unwrap_or_default().to_lowercase()
}

/// A reference names a config or the folder it is in.
fn referenced_config(path: PathBuf) -> PathBuf {
    if path.extension().is_some_and(|ending| ending == "json") { path } else { path.join("tsconfig.json") }
}
