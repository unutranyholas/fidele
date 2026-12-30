//! Layers of the code, and imports that go against them.

use crate::checkout::inside;
use anyhow::Result;
use oxc_allocator::Allocator;
use oxc_parser::{ParseOptions, Parser};
use oxc_span::SourceType;
use regex::Regex;
use std::sync::LazyLock;

/// Folders and files from the checkout's root. A list of layers goes from the top one to the bottom one.
#[derive(Clone, Debug)]
pub struct Layer {
    pub name: String,
    pub paths: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Edge {
    pub from: String,
    pub to: String,
}

static SCRIPT: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"\.(?:[cm]?[jt]s|[jt]sx)$").expect("endings of scripts are a valid pattern")
});

static TEST: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\.test\.[cm]?[jt]sx?$").expect("endings of tests are a valid pattern"));

pub fn is_script(file: &str) -> bool {
    SCRIPT.is_match(file)
}

pub fn is_test(file: &str) -> bool {
    TEST.is_match(file)
}

pub fn is_under(file: &str, path: &str) -> bool {
    file.strip_prefix(path).is_some_and(|rest| rest.is_empty() || rest.starts_with('/'))
}

/// The layer whose path matches the file most closely, so a file listed by name wins over its folder.
pub fn layer_of(file: &str, layers: &[Layer]) -> Option<usize> {
    let mut best: Option<(usize, usize)> = None;

    for (index, layer) in layers.iter().enumerate() {
        for path in layer.paths.iter().filter(|path| is_under(file, path)) {
            if best.is_none_or(|(_, length)| path.len() > length) {
                best = Some((index, path.len()));
            }
        }
    }

    best.map(|(index, _)| index)
}

/// Relative imports, one edge per import statement, resolved against the files that exist.
pub fn import_edges(file: &str, text: &str, exists: impl Fn(&str) -> bool) -> Result<Vec<Edge>> {
    let folder = file.rsplit_once('/').map_or("", |(folder, _)| folder);

    let resolved = |specifier: &str| {
        // A folder with a slash at its end is left alone.
        if !specifier.starts_with('.') || specifier.ends_with('/') {
            return None;
        }

        let base = inside(format!("{folder}/{specifier}").trim_start_matches('/')).ok()?;

        ["", ".ts", ".tsx", "/index.ts", "/index.tsx"]
            .into_iter()
            .map(|ending| format!("{base}{ending}"))
            .find(|path| exists(path))
    };

    let specifiers = specifiers_in(file, text)?;
    let found = specifiers.iter().filter_map(|specifier| resolved(specifier));
    Ok(found.map(|to| Edge { from: file.to_owned(), to }).collect())
}

/// What a file imports: with `import`, then with `export … from`, then with `import()`.
fn specifiers_in(file: &str, text: &str) -> Result<Vec<String>> {
    let allocator = Allocator::default();
    let kind = SourceType::from_path(file)?;

    let options = ParseOptions { build_module_record: true, ..ParseOptions::default() };

    let Some(record) = Parser::new(&allocator, text, kind).with_options(options).parse().module_record else {
        return Ok(Vec::new());
    };

    let mut requests: Vec<_> = record
        .requested_modules
        .iter()
        .flat_map(|(name, requests)| requests.iter().map(move |request| (request, name.as_str())))
        .collect();

    requests.sort_unstable_by_key(|(request, _)| (!request.is_import, request.span.start));

    let quoted = record.dynamic_imports.iter().filter_map(|import| {
        let (from, to) = (import.module_request.start as usize, import.module_request.end as usize);
        text.get(from + 1..to - 1)
    });

    Ok(requests.into_iter().map(|(_, name)| name).chain(quoted).map(ToOwned::to_owned).collect())
}

/// Imports from a lower layer into a higher one. Tests are left out: they may reach anywhere.
pub fn upward<'a>(edges: &'a [Edge], layers: &[Layer]) -> Vec<&'a Edge> {
    let goes_up = |edge: &&Edge| {
        let (from, to) = (layer_of(&edge.from, layers), layer_of(&edge.to, layers));
        from.zip(to).is_some_and(|(from, to)| to < from)
    };

    edges.iter().filter(|edge| !is_test(&edge.from)).filter(goes_up).collect()
}

#[cfg(test)]
mod tests {
    use super::{Edge, Layer, import_edges, layer_of, upward};

    fn layers() -> Vec<Layer> {
        let layer = |name: &str, paths: &[&str]| Layer {
            name: name.to_owned(),
            paths: paths.iter().map(|&path| path.to_owned()).collect(),
        };

        vec![
            layer("views", &["src/views"]),
            layer("provider", &["src/provider"]),
            layer("model", &["src/provider/period.ts", "src/views/math.ts"]),
        ]
    }

    fn edge(from: &str, to: &str) -> Edge {
        Edge { from: from.to_owned(), to: to.to_owned() }
    }

    fn imported(text: &str, files: &[&str]) -> anyhow::Result<Vec<String>> {
        let edges = import_edges("src/d/e.ts", text, |path| files.contains(&path))?;
        Ok(edges.into_iter().map(|edge| edge.to).collect())
    }

    #[test]
    fn a_file_named_in_a_layer_belongs_there_not_to_its_folder() {
        assert_eq!(layer_of("src/provider/period.ts", &layers()), Some(2));
        assert_eq!(layer_of("src/provider/state.ts", &layers()), Some(1));
        assert_eq!(layer_of("src/providers/x.ts", &layers()), None);
    }

    #[test]
    fn upward_counts_imports_into_a_higher_layer_skipping_tests() {
        let edges = [
            edge("src/provider/state.ts", "src/views/math.ts"),
            edge("src/provider/state.ts", "src/views/grid.tsx"),
            edge("src/provider/period.ts", "src/provider/state.ts"),
            edge("src/views/grid.tsx", "src/provider/state.ts"),
            edge("src/provider/state.test.ts", "src/views/grid.tsx"),
        ];

        assert_eq!(upward(&edges, &layers()), [&edges[1], &edges[2]]);
        assert_eq!(upward(&edges, &layers()[..2]), [&edges[0], &edges[1]]);
    }

    #[test]
    fn import_edges_resolve_extensions_and_index_files_one_per_statement() -> anyhow::Result<()> {
        let files = ["src/a/b.ts", "src/c/index.tsx"];
        let text = "import {x} from \"../a/b\";\nimport type {Y} from \"../a/b.ts\";\nexport {z} from \"../c\";\nimport \"lodash\";";

        assert_eq!(
            import_edges("src/d/e.ts", text, |path| files.contains(&path))?,
            [
                edge("src/d/e.ts", "src/a/b.ts"),
                edge("src/d/e.ts", "src/a/b.ts"),
                edge("src/d/e.ts", "src/c/index.tsx"),
            ]
        );
        Ok(())
    }

    #[test]
    fn imports_are_read_from_the_code_not_from_its_comments_whatever_stands_inside_them() -> anyhow::Result<()>
    {
        let text = "// import {x} from \"../a/b\";\nconst load = () => import(/* chunk */ \"../a/b\");\nimport {y} from \".\";";
        assert_eq!(imported(text, &["src/a/b.ts", "src/d/index.ts"])?, ["src/d/index.ts", "src/a/b.ts"]);
        Ok(())
    }

    #[test]
    fn a_name_imported_then_exported_is_one_import() -> anyhow::Result<()> {
        let text = "import {x, y} from \"../a/b\";\nimport {z} from \"../a/c\";\nconst own = 1;\nexport {own, x, z};\nexport {y};";
        assert_eq!(imported(text, &["src/a/b.ts", "src/a/c.ts"])?, ["src/a/b.ts", "src/a/c.ts"]);
        Ok(())
    }
}
