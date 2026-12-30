use super::Docs;
use crate::api::BrokenLink;
use crate::checkout::Checkout;
use crate::checkout::fixture::{repository, write};
use crate::docs::doc::Doc;
use serde::Deserialize;
use std::collections::BTreeMap;
use tempfile::TempDir;

const DOC: &str = "See <Code path=\"src/a.ts\" find=\"export function f\" />.\n";

fn setup() -> anyhow::Result<(TempDir, Checkout, Docs)> {
    let (folder, checkout) = repository()?;
    write(&checkout, "src/a.ts", "const a = 1;\nexport function f() {}\n")?;
    let docs = Docs::of(checkout.clone());
    Ok((folder, checkout, docs))
}

fn read(docs: &Docs, name: &str) -> anyhow::Result<Doc> {
    docs.read(name).map_err(|broken| anyhow::anyhow!("{broken:?}"))
}

fn stale(docs: &Docs) -> anyhow::Result<Vec<String>> {
    Ok(read(docs, "x")?.stale.into_values().collect())
}

#[test]
fn a_link_goes_stale_when_its_code_changes_after_the_doc_was_saved_not_when_it_only_moves()
-> anyhow::Result<()> {
    let (_folder, checkout, docs) = setup()?;
    write(&checkout, ".reading/docs/x.md", DOC)?;
    assert!(stale(&docs)?.is_empty());
    write(&checkout, "src/a.ts", "// moved down\nconst a = 1;\nexport function f() {}\n")?;
    assert!(stale(&docs)?.is_empty());
    write(&checkout, "src/a.ts", "const a = 1;\nexport function f(changed: boolean) {}\n")?;
    assert_eq!(stale(&docs)?, ["export function f() {}"]);
    Ok(())
}

#[test]
fn saving_the_doc_again_accepts_the_code_as_it_is() -> anyhow::Result<()> {
    let (_folder, checkout, docs) = setup()?;
    write(&checkout, ".reading/docs/x.md", DOC)?;
    stale(&docs)?;
    write(&checkout, "src/a.ts", "const a = 1;\nexport function f(changed: boolean) {}\n")?;
    write(&checkout, ".reading/docs/x.md", &format!("{DOC}\nChecked.\n"))?;
    assert!(stale(&docs)?.is_empty());
    Ok(())
}

/// Docs with all that is easy to read wrongly, the code they lead to, and what the npm packages of remark make of them.
const ANSWERS: &str = include_str!("answers.json");

#[derive(Deserialize)]
struct Answers {
    files: BTreeMap<String, String>,
    docs: BTreeMap<String, Doc>,
    titles: Vec<String>,
    broken: Vec<Told>,
    linked: Vec<String>,
    snapshots: BTreeMap<String, String>,
}

#[derive(Debug, PartialEq, Deserialize)]
struct Told {
    doc: String,
    line: usize,
    problem: String,
}

#[test]
fn docs_are_read_as_the_typescript_server_reads_them() -> anyhow::Result<()> {
    let Answers { files, docs: expected, titles, broken, linked, snapshots } = serde_json::from_str(ANSWERS)?;
    let (_folder, checkout) = repository()?;

    for (path, text) in &files {
        write(&checkout, path, text)?;
    }

    let docs = Docs::of(checkout.clone());

    for (name, doc) in &expected {
        assert_eq!(docs.read(name).as_ref(), Ok(doc), "{name}");
    }

    let shown: Vec<_> = docs.list()?.into_iter().map(|entry| entry.title).collect();
    assert_eq!(shown, titles);

    let found =
        docs.broken()?.into_iter().map(|BrokenLink { doc, line, problem }| Told { doc, line, problem });
    assert_eq!(found.collect::<Vec<_>>(), broken);
    assert_eq!(docs.linked_files()?, linked);

    for (name, snapshot) in &snapshots {
        let file = checkout.notes().join("snapshots").join(name);
        assert_eq!(&std::fs::read_to_string(file)?, snapshot, "{name}");
    }

    Ok(())
}

#[test]
fn a_doc_that_cannot_be_read_says_where_and_leaves_the_others_as_they_are() -> anyhow::Result<()> {
    let (_folder, checkout, docs) = setup()?;
    write(&checkout, ".reading/docs/01-list.md", "- ```\n1. a\n")?;
    write(&checkout, ".reading/docs/02-tag.md", "Text\n\n<Code path=>\n")?;
    write(&checkout, ".reading/docs/03-front.md", "---\ntitle: One\nlayers: [\n---\n\nText\n")?;
    write(&checkout, ".reading/docs/x.md", &format!("{DOC}\n<Code path=\"src/a.ts\" />\n"))?;

    let titles: Vec<_> = docs.list()?.into_iter().map(|entry| entry.title).collect();
    assert_eq!(titles, ["list", "tag", "front", "x"]);
    assert_eq!(read(&docs, "x")?.anchors.len(), 1);
    assert_eq!(docs.linked_files()?, ["src/a.ts"]);

    let broken = docs.broken()?;
    let places: Vec<_> = broken.iter().map(|broken| (broken.doc.as_str(), broken.line)).collect();
    assert_eq!(places, [("01-list", 1), ("02-tag", 3), ("03-front", 3)], "{broken:#?}");
    assert_eq!(broken[2].problem, "expected mapping start");
    assert_eq!(docs.read("02-tag").as_ref(), Err(&broken[1]));
    Ok(())
}

#[test]
fn a_diagram_that_cannot_be_drawn_is_told_with_its_line() -> anyhow::Result<()> {
    let (_folder, checkout, docs) = setup()?;
    let good = "```mermaid\nstateDiagram-v2\n  a --> b\n  click a \"code:src/a.ts\"\n```";
    write(&checkout, ".reading/docs/01-good.md", good)?;

    write(
        &checkout,
        ".reading/docs/02-bad.md",
        "- In a list:\n\n  ```mermaid\n  flowchart LR\n    a[ --> b\n  ```\n",
    )?;

    write(&checkout, "src/a.ts", "")?;

    let broken = docs.broken()?;
    assert_eq!(
        broken.iter().map(|broken| (broken.doc.as_str(), broken.line)).collect::<Vec<_>>(),
        [("02-bad", 3)]
    );
    assert!(broken[0].problem.starts_with("diagram: PeleError: Parse error on line 2"), "{broken:?}");
    Ok(())
}

#[test]
fn every_common_kind_of_diagram_is_drawn() -> anyhow::Result<()> {
    let (_folder, checkout, docs) = setup()?;
    write(&checkout, ".reading/docs/01-kinds.md", include_str!("kinds.md"))?;
    write(&checkout, "a.ts", "")?;
    assert_eq!(docs.broken()?, []);
    Ok(())
}
