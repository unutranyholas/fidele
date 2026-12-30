//! What `<Lines>` and `<Upward>` in a doc count to.

use super::front::Front;
use super::layers::{Edge, Layer, import_edges, is_script, is_test, is_under, layer_of, upward};
use super::markdown::FoundTag;
use crate::checkout::Checkout;
use crate::docs::doc::{Fact, Offset};
use anyhow::Result;
use rayon::prelude::*;
use std::collections::{HashMap, HashSet};

pub fn facts_in(tags: &[FoundTag], front: &Front, checkout: &Checkout) -> Result<HashMap<Offset, Fact>> {
    let asks = |name: &str| tags.iter().any(|found| found.tag.is(name));

    if !asks("Lines") && !asks("Upward") {
        return Ok(HashMap::new());
    }

    let mut code = Code { checkout, layers: front.layers(), files: checkout.files()?, imports: Vec::new() };

    if asks("Upward") {
        code.imports = code.read_imports()?;
    }

    let mut facts = HashMap::new();

    for FoundTag { tag, start } in tags {
        let attribute = |name| tag.attribute(name);

        let fact = match tag.name.as_deref() {
            Some("Lines") => code.lines(attribute("layer"), attribute("path"))?,
            Some("Upward") => code.upward(attribute("without").unwrap_or_default(), front.base()),
            _ => continue,
        };

        facts.insert(start.offset, fact);
    }

    Ok(facts)
}

struct Code<'a> {
    checkout: &'a Checkout,
    layers: Vec<Layer>,
    files: Vec<String>,
    /// Between files of the checkout, from those that are in a layer.
    imports: Vec<Edge>,
}

impl Code<'_> {
    fn read_imports(&self) -> Result<Vec<Edge>> {
        let known: HashSet<_> = self.files.iter().map(String::as_str).collect();
        let is_asked = |file: &&String| is_script(file) && layer_of(file, &self.layers).is_some();

        let edges_of = |file: &String| {
            let text = self.checkout.find(file)?.unwrap_or_default();
            import_edges(file, &text, |path| known.contains(path))
        };

        let files: Vec<_> = self.files.iter().filter(is_asked).collect();
        let edges: Vec<_> = files.into_par_iter().map(edges_of).collect::<Result<_>>()?;
        Ok(edges.concat())
    }

    /// Lines with text in a layer, or else under a path: in the code and in its tests.
    fn lines(&self, layer: Option<&str>, path: Option<&str>) -> Result<Fact> {
        let index = self.layers.iter().position(|each| Some(each.name.as_str()) == layer);

        if let (Some(layer), None) = (layer, index) {
            return Ok(Fact::Error { message: format!("No layer \"{layer}\" in the frontmatter") });
        }

        let is_asked = |file: &String| match index {
            Some(_) => layer_of(file, &self.layers) == index,
            None => path.is_some_and(|path| is_under(file, path)),
        };

        let (tests, code): (Vec<_>, Vec<_>) =
            self.files.iter().filter(|file| is_asked(file)).partition(|file| is_test(file));

        let files = tests.len() + code.len();

        if files == 0 {
            let place = layer.or(path).unwrap_or_default();
            return Ok(Fact::Error { message: format!("No files in {place}") });
        }

        Ok(Fact::Value {
            text: format!("{} / {}", self.count(&code)?, self.count(&tests)?),
            detail: vec![format!("{files} files, {} of them tests; non-empty lines", tests.len())],
        })
    }

    fn count(&self, files: &[&String]) -> Result<String> {
        let filled_lines = |file: &&String| {
            let text = self.checkout.find(file)?.unwrap_or_default();
            Ok(text.lines().filter(|line| !line.trim().is_empty()).count())
        };

        let counts: Vec<_> = files.par_iter().map(filled_lines).collect::<Result<_>>()?;
        Ok(with_commas(counts.into_iter().sum()))
    }

    fn upward(&self, without: &str, base: &str) -> Fact {
        let is_left = |layer: &&Layer| !without.split_whitespace().any(|name| name == layer.name);
        let layers: Vec<_> = self.layers.iter().filter(is_left).cloned().collect();
        let found = upward(&self.imports, &layers);
        let short = |path: &str| path.strip_prefix(base).unwrap_or(path).to_owned();

        Fact::Value {
            text: found.len().to_string(),
            detail: found.iter().map(|edge| format!("{} → {}", short(&edge.from), short(&edge.to))).collect(),
        }
    }
}

/// `1234567` as `1,234,567`.
fn with_commas(number: usize) -> String {
    let digits = number.to_string();
    let mut text = String::new();

    for (index, digit) in digits.chars().enumerate() {
        if index > 0 && (digits.len() - index).is_multiple_of(3) {
            text.push(',');
        }

        text.push(digit);
    }

    text
}
