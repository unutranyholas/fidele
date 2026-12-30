use super::DeclaredName;
use super::fixture::{TestCheckout, checkout_of};
use crate::api::{Link, Target, Usage};
use crate::checkout::fixture::write;
use anyhow::{Context as _, Result};
use std::sync::mpsc::channel;

fn target(path: &str, line: usize) -> Target {
    Target { path: path.to_owned(), line }
}

impl TestCheckout {
    /// Where the names on a line lead, inside the checkout's own code.
    fn targets(&self, path: &str, line: usize) -> Result<Vec<Target>> {
        let links = self.typescript.links(path)?.into_iter();

        Ok(links
            .filter_map(|link| match link {
                Link::Definition { line: at, target, .. } if at == line => Some(target),
                Link::Definition { .. } | Link::Usages { .. } => None,
            })
            .filter(|target| !target.path.starts_with("node_modules/"))
            .collect())
    }

    fn write(&self, path: &str, text: &str) -> Result<()> {
        write(&self.checkout, path, text)?;
        self.typescript.changed(vec![path.to_owned()]);
        Ok(())
    }

    fn remove(&self, path: &str) -> Result<()> {
        std::fs::remove_file(self.checkout.root().join(path))?;
        self.typescript.changed(vec![path.to_owned()]);
        Ok(())
    }

    /// Ends TypeScript's program as a crash would.
    fn end(&self) -> Result<()> {
        self.typescript.ask(|projects| Ok(projects.program().lock().unwrap().kill()?))
    }

    fn config_of(&self, path: &str) -> Result<String> {
        let path = path.to_owned();

        self.typescript.ask(move |projects| {
            let project = projects.project_for(&projects.root().join(&path))?.context("no project has it")?;
            Ok(project.config().strip_prefix(projects.root())?.to_string_lossy().into_owned())
        })
    }

    /// Of the first place a file has the name in.
    fn usages(&self, path: &str, name: &str) -> Result<Vec<Usage>> {
        let text = self.checkout.find(path)?.context("no such file")?;
        let before = text.split(name).next().unwrap_or_default();
        let from = before.lines().last().filter(|_| !before.ends_with('\n')).unwrap_or_default().len();

        self.typescript.usages(DeclaredName {
            path: path.to_owned(),
            line: before.matches('\n').count() + 1,
            from,
        })
    }
}

fn usage(path: &str, line: usize, within: impl Into<Option<&'static str>>) -> Usage {
    Usage { path: path.to_owned(), line, within: within.into().map(ToOwned::to_owned) }
}

#[test]
fn links_follow_files_that_are_edited_added_and_deleted() -> Result<()> {
    let here = checkout_of(&[
        ("a.ts", "import { one } from \"./b\";\nimport { two } from \"./c\";\nconsole.log(one, two);"),
        ("b.ts", "export const one = 1;"),
    ])?;

    let targets = here.targets("a.ts", 3)?;
    assert!(targets.contains(&target("b.ts", 1)));
    assert!(!targets.contains(&target("c.ts", 1)));

    write(&here.checkout, "b.ts", "\n\nexport const one = 1;")?;
    write(&here.checkout, "c.ts", "export const two = 2;")?;
    here.typescript.changed(vec!["b.ts".to_owned(), "c.ts".to_owned()]);
    let targets = here.targets("a.ts", 3)?;
    assert!(targets.contains(&target("b.ts", 3)));
    assert!(targets.contains(&target("c.ts", 1)));

    here.remove("c.ts")?;
    assert!(!here.targets("a.ts", 3)?.contains(&target("c.ts", 1)));
    Ok(())
}

const APP: &str = r#"{"compilerOptions": {"module": "ESNext", "moduleResolution": "bundler", "noEmit": true, "types": []}, "include": ["src"]}"#;

fn vite() -> Vec<(&'static str, &'static str)> {
    vec![
        (
            "tsconfig.json",
            r#"{"files": [], "references": [{"path": "./tsconfig.node.json"}, {"path": "./tsconfig.app.json"}]}"#,
        ),
        ("tsconfig.app.json", APP),
        (
            "tsconfig.node.json",
            r#"{"compilerOptions": {"module": "ESNext", "moduleResolution": "bundler", "noEmit": true, "types": []}, "include": ["vite.config.ts"]}"#,
        ),
        (
            "vite.config.ts",
            "import { port } from \"./src/port\";\nimport { plugin } from \"./plugin\";\nconsole.log(port, plugin);",
        ),
        ("plugin.ts", "const name = 1;\nexport const plugin = name;"),
        ("src/port.ts", "export const port = 1;"),
        ("src/main.ts", "import { port } from \"./port\";\nconsole.log(port);"),
    ]
}

#[test]
fn a_file_belongs_to_the_referenced_config_that_includes_it_or_else_to_one_whose_files_import_it()
-> Result<()> {
    let here = checkout_of(&vite())?;

    assert!(here.targets("src/main.ts", 2)?.contains(&target("src/port.ts", 1)));
    assert!(here.targets("vite.config.ts", 3)?.contains(&target("plugin.ts", 2)));
    assert!(here.targets("plugin.ts", 2)?.contains(&target("plugin.ts", 1)));
    // The config for Vite comes first and has this file too, through an import.
    assert_eq!(here.config_of("src/port.ts")?, "tsconfig.app.json");
    Ok(())
}

#[test]
fn references_lead_through_folders_and_other_references_in_circles_and_to_configs_that_are_gone() -> Result<()>
{
    let here = checkout_of(&[
        ("tsconfig.json", r#"{"files": [], "references": [{"path": "./gone"}, {"path": "./all.json"}]}"#),
        ("all.json", r#"{"files": [], "references": [{"path": "./tsconfig.json"}, {"path": "./kit"}]}"#),
        ("kit/tsconfig.json", &APP.replace("\"src\"", "\"../shared\"")),
        ("shared/one.ts", "const one = 1;\nexport const two = one;"),
        ("alone.ts", "export const alone = 1;"),
    ])?;

    assert!(here.targets("shared/one.ts", 2)?.contains(&target("shared/one.ts", 1)));
    assert!(here.typescript.links("alone.ts")?.is_empty());
    Ok(())
}

#[test]
fn links_follow_referenced_configs_that_are_edited_added_and_deleted() -> Result<()> {
    let mut files = vite();
    files.push(("late/one.ts", "const one = 1;\nexport const two = one;"));
    let here = checkout_of(&files)?;
    let late = || here.targets("late/one.ts", 2);
    let found = [target("late/one.ts", 1)];
    let late_config = APP.replace("\"src\"", "\"late\"");

    assert_eq!(late()?, []);
    here.write("tsconfig.app.json", &APP.replace("\"src\"", "\"src\", \"late\""))?;
    assert_eq!(late()?, found);
    here.write("tsconfig.app.json", APP)?;
    assert_eq!(late()?, []);

    here.write("tsconfig.json", r#"{"files": [], "references": [{"path": "./tsconfig.late.json"}]}"#)?;
    assert_eq!(late()?, []);
    here.write("tsconfig.late.json", &late_config)?;
    assert_eq!(late()?, found);

    here.remove("tsconfig.late.json")?;
    assert_eq!(late()?, []);
    here.write("tsconfig.late.json", &late_config)?;
    assert_eq!(late()?, found);
    Ok(())
}

#[test]
fn typescript_that_ended_starts_again_with_the_next_question() -> Result<()> {
    let here = checkout_of(&[("a.ts", "const one = 1;\nexport const two = one;")])?;
    let found = [target("a.ts", 1)];
    assert_eq!(here.targets("a.ts", 2)?, found);

    here.end()?;
    here.write("b.ts", "const three = 3;\nexport const four = three;")?;
    assert_eq!(here.targets("b.ts", 2)?, [target("b.ts", 1)]);
    assert_eq!(here.targets("a.ts", 2)?, found);

    here.end()?;
    here.write("a.ts", "\nconst one = 1;\nexport const two = one;")?;
    assert_eq!(here.targets("a.ts", 3)?, [target("a.ts", 2)]);
    Ok(())
}

#[test]
fn a_question_that_panics_fails_alone() -> Result<()> {
    let here = checkout_of(&[("a.ts", "const one = 1;\nexport const two = one;")])?;

    for _ in 0..20 {
        here.typescript.ask(|_| -> Result<()> { panic!("as a test") }).expect_err("it panicked");
        here.typescript.ask(|_| Ok(()))?;
    }

    assert_eq!(here.targets("a.ts", 2)?, [target("a.ts", 1)]);
    Ok(())
}

#[test]
fn a_long_answer_ends_when_typescript_is_stopped_and_it_doesnt_start_again() -> Result<()> {
    let here = checkout_of(&[("a.ts", "const one = 1;\nexport const two = one;")])?;
    let (begun, has_begun) = channel();

    std::thread::scope(|scope| {
        let asking = scope.spawn(|| {
            here.typescript.ask(move |projects| -> Result<()> {
                loop {
                    projects.links_of("a.ts")?;
                    projects.changed(&["a.ts".to_owned()])?;
                    _ = begun.send(());
                }
            })
        });

        has_begun.recv()?;
        here.typescript.stop();
        asking.join().expect("asking doesn't panic").expect_err("it was stopped");
        here.typescript.links("a.ts").expect_err("it was stopped");
        Ok(())
    })
}

const CARD: &str = "export function Card() {
  return null;
}
export const useCard = () => 1;
export const Memoized = Object.freeze(Card);
export const size = Number(\"1\");
export default function Panel() {
  const size = useCard();
  return <Card />;
}";

fn cards() -> Result<TestCheckout> {
    checkout_of(&[
        ("card.tsx", CARD),
        ("index.ts", "export {Card as Tile} from \"./card\";\nexport {default as Board} from \"./card\";"),
        (
            "page.tsx",
            "import Side, {Card} from \"./card\";
import {Board, Tile} from \"./index\";
const slots = {Card};
export const Page = () => {
  const render = () => <Tile></Tile>;
  return <Side />;
};
export function Wide() {
  return <Board />;
}",
        ),
        (
            "page.test.tsx",
            "import {Card} from \"./card\";
[1].map(() => { const card = <Card />; return card; });
export default {
  render: () => <Card />,
};",
        ),
        ("other.tsx", "function Card() {\n  return null;\n}\nexport const Other = () => <Card />;"),
    ])
}

#[test]
fn finds_where_a_component_is_used_under_any_of_its_names_not_its_namesakes() -> Result<()> {
    let here = cards()?;

    assert_eq!(
        here.usages("card.tsx", "Card")?,
        [
            usage("card.tsx", 5, "Memoized"),
            usage("card.tsx", 9, "Panel"),
            usage("page.tsx", 3, "slots"),
            usage("page.tsx", 5, "Page"),
            usage("page.test.tsx", 2, None),
            usage("page.test.tsx", 4, None),
        ]
    );

    assert_eq!(here.usages("other.tsx", "Card")?, [usage("other.tsx", 4, "Other")]);
    Ok(())
}

#[test]
fn finds_a_default_export_by_the_names_it_is_imported_under() -> Result<()> {
    let found = cards()?.usages("card.tsx", "Panel")?;
    assert_eq!(found, [usage("page.tsx", 6, "Page"), usage("page.tsx", 9, "Wide")]);
    Ok(())
}

#[test]
fn finds_where_a_constant_is_used_also_one_taken_out_of_an_array() -> Result<()> {
    let here = checkout_of(&[
        (
            "sizes.ts",
            "export const ROW = 24;\nexport const [gap, { first }] = [4, { first: 1 }];\nconst unused = ROW;",
        ),
        (
            "grid.ts",
            "import { ROW, gap } from \"./sizes\";\nexport const height = (rows: number) => rows * ROW + gap;",
        ),
    ])?;

    let links = here.typescript.links("sizes.ts")?;
    assert_eq!(links.iter().filter(|link| matches!(link, Link::Usages { .. })).count(), 4);

    assert_eq!(
        here.usages("sizes.ts", "ROW")?,
        [usage("sizes.ts", 3, "unused"), usage("grid.ts", 2, "height")]
    );

    assert_eq!(here.usages("sizes.ts", "gap")?, [usage("grid.ts", 2, "height")]);
    Ok(())
}

#[test]
fn a_name_leads_to_its_usages_where_it_is_declared_and_to_its_definition_elsewhere() -> Result<()> {
    let lines: Vec<_> = CARD.lines().collect();
    let named = |line: usize, from, to| lines[line - 1].get(from..to).unwrap_or_default();

    let links: Vec<_> = cards()?
        .typescript
        .links("card.tsx")?
        .into_iter()
        .map(|link| match link {
            Link::Usages { line, from, to } => (named(line, from, to), None),
            Link::Definition { line, from, to, target } => (named(line, from, to), Some(target)),
        })
        .collect();

    assert_eq!(
        links,
        [
            ("Card", None),
            ("useCard", None),
            ("Memoized", None),
            ("Card", Some(target("card.tsx", 1))),
            ("size", None),
            ("Panel", None),
            ("useCard", Some(target("card.tsx", 4))),
            ("Card", Some(target("card.tsx", 1))),
        ]
    );

    Ok(())
}

const PLAIN: &str = r#"{"compilerOptions": {"jsx": "preserve", "module": "ESNext", "moduleResolution": "bundler", "types": []}}"#;

#[test]
fn finds_usages_in_packages_with_a_tsconfig_of_their_own_under_the_name_they_import() -> Result<()> {
    let here = checkout_of(&[
        ("kit/tsconfig.json", PLAIN),
        (
            "kit/card.tsx",
            "export function Card() {\n  return null;\n}\nexport default function Panel() {\n  return null;\n}",
        ),
        ("kit/index.ts", "export {Card as Tile} from \"./card\";"),
        ("app/tsconfig.json", PLAIN),
        ("app/page.tsx", "import {Tile} from \"../kit\";\nexport const Page = () => <Tile />;"),
        ("site/tsconfig.json", PLAIN),
        ("site/home.tsx", "import Side from \"../kit/card\";\nexport const Home = () => <Side />;"),
    ])?;

    assert_eq!(here.usages("kit/card.tsx", "Card")?, [usage("app/page.tsx", 2, "Page")]);
    assert_eq!(here.usages("kit/card.tsx", "Panel")?, [usage("site/home.tsx", 2, "Home")]);
    Ok(())
}

#[test]
fn finds_usages_across_the_configs_that_a_root_config_references() -> Result<()> {
    let with = |more: &str| format!("{}{more}", PLAIN.strip_suffix('}').unwrap_or_default());

    let here = checkout_of(&[
        (
            "tsconfig.json",
            r#"{"files": [], "references": [{"path": "./app"}, {"path": "./kit"}, {"path": "./tsconfig.node.json"}]}"#,
        ),
        ("tsconfig.node.json", &with(r#", "include": ["vite.config.ts"]}"#)),
        ("app/tsconfig.json", &with(r#", "references": [{"path": "../kit"}]}"#)),
        (
            "kit/tsconfig.json",
            &PLAIN.replace(r#"{"jsx""#, r#"{"composite": true, "outDir": "../dist", "jsx""#),
        ),
        ("kit/size.ts", "export const size = 1;\nexport const twice = size * 2;"),
        ("app/page.ts", "import { size } from \"../kit/size\";\nexport const page = size;"),
        ("vite.config.ts", "import { size } from \"./kit/size\";\nexport const config = { size };"),
    ])?;

    assert_eq!(
        here.usages("kit/size.ts", "size")?,
        [
            usage("kit/size.ts", 2, "twice"),
            usage("app/page.ts", 2, "page"),
            usage("vite.config.ts", 2, "config")
        ]
    );

    Ok(())
}
