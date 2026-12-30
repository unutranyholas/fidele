//! Where what a file declares is used. TypeScript finds references within one tsconfig only, so it is asked in the
//! project of every file git finds the name in, and again for each name the declaration is exported under.

use super::checker::Declaration;
use super::projects::Projects;
use super::syntax::{Kind, Node, Part};
use crate::api::Usage;
use crate::threads::order::order_of;
use anyhow::{Context as _, Result};
use std::collections::{BTreeMap, HashSet};
use std::path::{Path, PathBuf};

/// A declared name's place, to the character: one line can declare several.
#[derive(Clone, Debug)]
pub struct DeclaredName {
    pub path: String,
    pub line: usize,
    pub from: usize,
}

/// A search on its way: it is done in pieces, so that others are answered in between.
pub struct Search {
    of: DeclaredName,
    /// By path and line.
    usages: BTreeMap<(String, usize), Usage>,
    /// Projects, by their configs.
    asked: HashSet<PathBuf>,
    /// Names to look for in files. Grows on the way: a project can export the declaration under one more.
    names: Vec<String>,
}

impl Search {
    pub fn of(name: DeclaredName) -> Self {
        Self { of: name, usages: BTreeMap::new(), asked: HashSet::new(), names: Vec::new() }
    }

    pub fn name(&self, at: usize) -> Option<&str> {
        self.names.get(at).map(String::as_str)
    }

    /// Looks through the project a file belongs to.
    pub fn look_from(&mut self, file: &str, projects: &Projects) -> Result<()> {
        let project = projects.project_for(&projects.root().join(file))?;

        let Some(project) = project.filter(|project| !self.asked.contains(project.config())) else {
            return Ok(());
        };

        if let Some(source) = project.source(&projects.root().join(&self.of.path))? {
            let name = source.name_at(self.of.line, self.of.from).with_context(|| {
                format!("{}:{} has no name at column {}", self.of.path, self.of.line, self.of.from)
            })?;

            self.look_for(name.source().to_owned());

            for handle in project.references(&name)? {
                let reference = Declaration::at(&handle)?;
                let path = projects.relative(reference.path);
                let node = project.resolve(&reference)?;

                if let Some(path) = path {
                    self.add(&node, path);
                }
            }
        }

        self.asked.insert(project.config().to_owned());
        Ok(())
    }

    fn add(&mut self, node: &Node, path: String) {
        if let Some(name) = exported_as(node, &path) {
            self.look_for(name);
        }

        let (line, from) = node.place();
        let is_declaration = path == self.of.path && (line, from) == (self.of.line, self.of.from);

        if !is_declaration && is_use(node) {
            self.usages.entry((path.clone(), line)).or_insert_with(|| Usage {
                path,
                line,
                within: declaration_around(node),
            });
        }
    }

    fn look_for(&mut self, name: String) {
        if !self.names.contains(&name) {
            self.names.push(name);
        }
    }

    /// In the file itself first, and in tests and stories last.
    pub fn found(&mut self) -> Vec<Usage> {
        let mut usages: Vec<_> = std::mem::take(&mut self.usages).into_values().collect();

        usages.sort_by_cached_key(|usage| {
            let rank = if usage.path == self.of.path { 0 } else { 1 + u8::from(is_aside(&usage.path)) };
            (rank, order_of(&usage.path), usage.line)
        });

        usages
    }
}

fn is_aside(path: &str) -> bool {
    let name = path.strip_suffix(".ts").or_else(|| path.strip_suffix(".tsx"));
    name.is_some_and(|name| [".test", ".spec", ".stories"].iter().any(|aside| name.ends_with(aside)))
}

/// What a file is imported by: its own name, or its folder's for an index.
fn module_name(path: &str) -> Option<String> {
    let path = Path::new(path);

    let name = match path.extension()?.to_str()? {
        "ts" | "tsx" => path.file_stem()?,
        _ => path.file_name()?,
    };

    let name = if name == "index" { path.parent()?.file_name()? } else { name };
    Some(name.to_string_lossy().into_owned())
}

/// What to look for in other projects when this is where the declaration is exported.
fn exported_as(node: &Node, path: &str) -> Option<String> {
    let parent = node.parent()?;

    let is_default = node.source() == "default"
        || parent.is(Kind::ExportAssignment)
        || (matches!(parent.kind(), Kind::FunctionDeclaration | Kind::ClassDeclaration)
            && parent.list(Part::Modifiers).iter().any(|modifier| modifier.is(Kind::DefaultKeyword)));

    if is_default {
        // A default export is imported by its file, under any name.
        return module_name(path);
    }

    node.upwards().any(|around| around.is(Kind::ExportDeclaration)).then(|| node.source().to_owned())
}

/// Not an import, a re-export or a closing tag.
fn is_use(node: &Node) -> bool {
    let Some(statement) = node.upwards().last() else {
        return false;
    };

    let is_passed_on = matches!(statement.kind(), Kind::ImportDeclaration | Kind::ExportDeclaration)
        || (statement.is(Kind::ExportAssignment) && statement.expression().as_ref() == Some(node));

    let is_closing = node.parent().is_some_and(|parent| parent.is(Kind::JsxClosingElement));
    node.is(Kind::Identifier) && !is_closing && !is_passed_on
}

fn declaration_around(node: &Node) -> Option<String> {
    let around: Vec<_> = node.upwards().collect();
    let statement = around.last()?;

    // A variable's declaration stands in a list, and the list in the statement.
    let declaration =
        if statement.is(Kind::VariableStatement) { around.iter().rev().nth(2)? } else { statement };

    let has_name = matches!(
        declaration.kind(),
        Kind::VariableDeclaration | Kind::FunctionDeclaration | Kind::ClassDeclaration
    );

    Some(declaration.name().filter(|_| has_name)?.source().to_owned())
}
