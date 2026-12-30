use crate::driver::{Bounds, Element, bounds};
use crate::fidele::{Fidele, Setup, THREAD, code_windows, design, expect, expect_so};
use crate::repository::{APPLE, BANANA, CHERRY, write};
use crate::sidebar::CIRCLE;
use anyhow::{Context as _, Result};
use serde_json::json;
use std::fs;

fn setup() -> Setup {
    Setup::default().layout(json!({ "view": { "tab": "Files" } }))
}

fn write_doc(fidele: &Fidele, name: &str, text: &str) -> Result<()> {
    write(&fidele.root, &format!(".reading/docs/{name}.md"), text)
}

/// The labels of those right of the sidebar.
fn labels(fidele: &Fidele, role: &str) -> Result<Vec<String>> {
    let middle = design("sidebar.width");
    let mut found = fidele.find(&format!("role:{role}"))?;
    found.retain(|element| element.bounds.x >= middle);
    Ok(found.iter().map(|element| element.label().to_owned()).collect())
}

fn owned(names: &[&str]) -> Vec<String> {
    names.iter().map(ToString::to_string).collect()
}

fn expect_labels(fidele: &Fidele, role: &str, expected: &[&str]) -> Result<()> {
    expect(&owned(expected), || labels(fidele, role)).with_context(|| role.to_owned())
}

/// The sidebar's list of docs, with a sign before the one on screen.
fn expect_docs(fidele: &Fidele, expected: &[&str]) -> Result<()> {
    expect(&owned(expected), || {
        let mut rows = fidele.find("role:tree-item")?;
        rows.retain(|row| row.path.iter().any(|id| id == "Docs"));
        let sign = |row: &Element| if row.is_selected() { "> " } else { "" };
        Ok(rows.iter().map(|row| format!("{}{}", sign(row), row.label())).collect())
    })
}

fn open_doc(fidele: &Fidele, title: &str) -> Result<()> {
    fidele.click("role:tab label:Docs")?;
    fidele.click_row(title)
}

fn expect_text(fidele: &Fidele, paragraphs: &[&str]) -> Result<()> {
    expect_labels(fidele, "paragraph", paragraphs)
}

fn link(name: &str) -> String {
    format!(r#"role:button label:"{name}""#)
}

fn words(name: &str) -> String {
    format!("role:label label:{}", json!(name))
}

fn none(fidele: &Fidele, selector: &str) -> Result<()> {
    expect(&0, || Ok(fidele.find(selector)?.len())).with_context(|| format!("no {selector}"))
}

/// Waits until a line is on screen in a window.
fn expect_line(fidele: &Fidele, name: &str, line: usize) -> Result<()> {
    assert!(fidele.line(name, line)?.visible);
    Ok(())
}

fn diagrams(fidele: &Fidele) -> Result<Vec<Element>> {
    fidele.find("role:graphics-document")
}

#[test]
fn docs_are_listed_in_the_order_of_their_files_and_the_open_one_is_there_at_the_next_start() -> Result<()> {
    let fidele = setup().open()?;
    write_doc(&fidele, "10-last", "Last text")?;
    write_doc(&fidele, "02-second", "---\ntitle: Second\n---\n\nSecond text")?;
    write_doc(&fidele, "01-first", "---\ntitle: First\n---\n\nFirst text")?;
    fidele.click("role:tab label:Docs")?;
    expect_docs(&fidele, &["> First", "Second", "last"])?;
    expect_text(&fidele, &["First text"])?;
    fidele.click_row("Second")?;
    expect_text(&fidele, &["Second text"])?;
    fidele.restart()?;
    expect_docs(&fidele, &["First", "> Second", "last"])?;
    expect_text(&fidele, &["Second text"])?;
    fidele.click_row("First")?;
    fidele.restart()?;
    expect_docs(&fidele, &["> First", "Second", "last"])?;
    expect_text(&fidele, &["First text"])
}

#[test]
fn arrows_and_letters_go_through_the_docs_and_enter_shows_one() -> Result<()> {
    let fidele = setup().open()?;
    write_doc(&fidele, "01-first", "First text")?;
    write_doc(&fidele, "02-second", "Second text")?;
    write_doc(&fidele, "03-third", "Third text")?;
    expect_text(&fidele, &["First text"])?;
    open_doc(&fidele, "first")?;
    fidele.key("down")?;
    expect_text(&fidele, &["First text"])?;
    fidele.key("enter")?;
    expect_text(&fidele, &["Second text"])?;
    fidele.key("t")?;
    fidele.key("enter")?;
    expect_text(&fidele, &["Third text"])
}

#[test]
fn with_a_window_of_code_the_middle_follows_docs_as_they_are_written_edited_and_deleted() -> Result<()> {
    let panels = code_windows(&[(APPLE, bounds(700.0, 40.0, 500.0, 400.0))]);
    let fidele = Setup::default().layout(json!({ "view": { "tab": "Files" }, "panels": panels })).open()?;
    fidele.one(&words("No docs yet: write one in .reading/docs."))?;
    write_doc(&fidele, "02-fruit", "---\ntitle: Fruit\n---\n\nApples are red.")?;
    expect_text(&fidele, &["Apples are red."])?;
    write_doc(&fidele, "02-fruit", "---\ntitle: Berries\n---\n\nApples are green.")?;
    expect_text(&fidele, &["Apples are green."])?;
    write_doc(&fidele, "01-start", "---\ntitle: Start\n---\n\nRead me.")?;
    fidele.click("role:tab label:Docs")?;
    expect_docs(&fidele, &["> Start", "Berries"])?;
    fs::remove_file(fidele.root.join(".reading/docs/01-start.md"))?;
    expect_docs(&fidele, &["> Berries"])?;
    expect_text(&fidele, &["Apples are green."])?;
    fidele.expect_windows(&[APPLE])
}

fn long_doc(last: &str) -> String {
    let paragraphs: Vec<_> = (0..60).map(|index| format!("Paragraph {index}")).collect();
    format!("{}\n\n{last}", paragraphs.join("\n\n"))
}

#[test]
fn a_doc_stays_scrolled_where_it_was_when_it_changes() -> Result<()> {
    let fidele = setup().open()?;

    let top =
        || anyhow::Ok(fidele.find(r#"label:"Paragraph 30""#)?.first().map(|paragraph| paragraph.bounds.y));

    write_doc(&fidele, "01-long", &long_doc("The end"))?;
    fidele.one(r#"label:"Paragraph 0""#)?;
    let before = top()?;
    fidele.run("scroll 700 400 0 -300")?;
    expect_so("the doc is scrolled", || Ok(top()? != before))?;
    let scrolled = top()?;
    write_doc(&fidele, "01-long", &long_doc("Another end"))?;
    expect(&1, || Ok(fidele.find(r#"label:"Another end""#)?.len()))?;
    assert_eq!(top()?, scrolled);
    Ok(())
}

const MARKDOWN: &str = r#"# Fruit

## Kinds

### Pome

An **apple** is _not_ a ~~berry~~, see `apple1` and [more](https://example.com/apple).

- red
- green

1. wash
2. eat

> Quoted

| Fruit | Colour |
| ----- | ------ |
| apple | `red` |

```ts
const raw = "<Code>";
```

---

<Columns>
<Column title="Before">

Left **side**

</Column>
<Column title="After">

Right side

</Column>
</Columns>

<Widget>odd</Widget>
"#;

#[test]
fn a_doc_is_markdown_with_tables_columns_and_nothing_that_runs() -> Result<()> {
    let fidele = setup().open()?;
    write_doc(&fidele, "01-text", MARKDOWN)?;
    expect_labels(&fidele, "heading", &["Fruit", "Kinds", "Pome"])?;
    fidele.one(r#"role:paragraph label:"An apple is not a berry, see apple1 and more.""#)?;
    expect_labels(&fidele, "list-item", &["red", "green", "wash", "eat"])?;
    fidele.one(r#"role:paragraph label:"Quoted""#)?;
    expect_labels(&fidele, "column-header", &["Fruit", "Colour"])?;
    expect_labels(&fidele, "cell", &["apple", "red"])?;
    expect_labels(&fidele, "code", &[r#"const raw = "<Code>";"#])?;
    let before = fidele.one(r#"label:"Left side""#)?.bounds;
    let after = fidele.one(r#"label:"Right side""#)?.bounds;
    assert_eq!(after.y, before.y);
    assert!(after.x > before.right());
    fidele.one(&words("Unknown tag <Widget>"))?;
    assert!(fidele.cli(&["docs"])?.contains("unknown tag <Widget>"));
    Ok(())
}

#[test]
fn a_link_opens_the_code_it_names_and_one_of_a_whole_file_shows_how_much_was_read() -> Result<()> {
    let fidele = setup().open()?;

    let doc = format!(
        r#"See <Code path="{CHERRY}" find="cherry150 =">the late cherry</Code>.

<Code path="{CHERRY}" find="cherry120 =" />
<Code path="{CHERRY}" find="cherry60 =" to="cherry63 =" />
<Code path="{BANANA}" />
"#
    );

    write_doc(&fidele, "01-links", &doc)?;
    fidele.one(&link("cherry.ts:120"))?;
    fidele.click(&link("cherry.ts:60–63"))?;
    fidele.expect_windows(&[CHERRY])?;
    expect_line(&fidele, CHERRY, 62)?;
    fidele.key("escape")?;
    fidele.expect_windows(&[])?;
    fidele.click(&link("the late cherry"))?;
    expect_line(&fidele, CHERRY, 150)?;
    fidele.key("escape")?;
    fidele.expect_windows(&[])?;
    assert_eq!(fidele.one(&link("banana.ts"))?.value.as_deref(), Some("0"));
    fidele.click(&link("banana.ts"))?;
    fidele.expect_windows(&[BANANA])?;
    fidele.mark_under(CIRCLE, "read")?;

    expect(&Some("100".to_owned()), || {
        Ok(fidele.find(&link("banana.ts"))?.first().and_then(|found| found.value.clone()))
    })
}

#[test]
fn links_whose_code_is_gone_open_nothing_and_the_command_line_lists_them() -> Result<()> {
    let fidele = setup().open()?;

    let doc = format!(
        r#"Fine: <Code path="{APPLE}" find="apple2 =" />

No text: <Code path="{APPLE}" find="pear" />

No end: <Code path="{APPLE}" find="apple2 =" to="pear" />

No file: <Code path="src/pear.ts" />
"#
    );

    write_doc(&fidele, "01-broken", &doc)?;
    fidele.one(&link("apple.ts:2"))?;

    let missing = format!(r#""pear" is not in {APPLE}"#);
    expect_labels(&fidele, "label", &[&missing, &missing, "src/pear.ts is gone"])?;

    fidele.click(&words("src/pear.ts is gone"))?;
    fidele.expect_windows(&[])?;

    let printed = fidele.cli(&["docs"])?;

    assert_eq!(
        printed.trim().lines().collect::<Vec<_>>(),
        [
            format!(r#"01-broken.md:3 {APPLE}: "pear" not found"#),
            format!(r#"01-broken.md:5 {APPLE}: "pear" not found"#),
            "01-broken.md:7 src/pear.ts: file is gone".to_owned(),
        ]
    );

    Ok(())
}

fn is_problem(text: &str) -> bool {
    text.strip_prefix("01-half.md:3 ").is_some_and(|rest| !rest.is_empty() && !rest.starts_with('\n'))
}

#[test]
fn a_doc_that_cant_be_read_says_why_in_its_place_and_the_others_are_read() -> Result<()> {
    let fidele = setup().open()?;
    write_doc(&fidele, "01-half", "Text\n\n<Code path=>\n")?;
    let whole = format!("---\ntitle: Whole\n---\n\nSee <Code path=\"{APPLE}\" find=\"apple2 =\" />.");
    write_doc(&fidele, "02-whole", &whole)?;
    fidele.click("role:tab label:Docs")?;
    expect_docs(&fidele, &["> half", "Whole"])?;
    expect_so("the problem is told", || Ok(is_problem(&labels(&fidele, "label")?.join("\n"))))?;
    assert!(is_problem(&fidele.cli(&["docs"])?));
    open_doc(&fidele, "Whole")?;
    fidele.one(&link("apple.ts:2"))?;
    open_doc(&fidele, "half")?;
    write_doc(&fidele, "01-half", "Now it can be read.")?;
    expect_text(&fidele, &["Now it can be read."])?;
    expect_labels(&fidele, "label", &[])
}

fn tells_it_read(label: &str) -> bool {
    label.split("It read:").skip(1).any(|rest| {
        rest.starts_with(char::is_whitespace) && rest.trim_start().starts_with("export const banana2 = 2;")
    })
}

#[test]
fn a_section_is_marked_once_the_code_under_its_link_changed_until_the_doc_is_saved() -> Result<()> {
    let fidele = setup().open()?;

    let doc = format!(
        r#"# Fruit

Nothing here.

## Bananas

<Code path="{BANANA}" find="banana2" />

## Apples

<Code path="{APPLE}" find="apple2 =" />
"#
    );

    let banana = |text: &str| write(&fidele.root, BANANA, &format!("{text}\n"));
    let marked = r#"label:"Code under a link here changed since the doc was saved""#;
    write_doc(&fidele, "01-fruit", &doc)?;
    fidele.one(&link("banana.ts:2"))?;
    banana("// moved\n\nexport const banana2 = 2;")?;
    fidele.one(&link("banana.ts:3"))?;
    none(&fidele, marked)?;
    banana("export const banana2 = 22;")?;
    let section = fidele.one(marked)?;
    let mut headings = fidele.find("role:heading")?;
    headings.retain(|heading| heading.is_in(&section));
    assert_eq!(headings.iter().map(Element::label).collect::<Vec<_>>(), ["Bananas"]);
    let images = fidele.find("role:image")?;
    let dot = images.iter().find(|image| image.is_in(&section));
    assert!(dot.is_some_and(|dot| tells_it_read(dot.label())), "{dot:?}");
    let changed = format!(r#"{BANANA}: the code under "banana2" changed since the doc was saved"#);
    assert!(fidele.cli(&["docs"])?.contains(&changed));
    write_doc(&fidele, "01-fruit", &format!("{doc}\nChecked.\n"))?;
    fidele.one(r#"label:"Checked.""#)?;
    none(&fidele, marked)
}

#[test]
fn links_of_an_open_doc_follow_the_code_as_it_changes() -> Result<()> {
    let fidele = setup().open()?;
    write_doc(&fidele, "01-fruit", &format!("<Code path=\"{BANANA}\" find=\"banana2 =\" />\n"))?;
    fidele.one(&link("banana.ts:2"))?;
    write(&fidele.root, BANANA, "// moved\n\n\nexport const banana2 = 2;\n")?;
    fidele.one(&link("banana.ts:4"))?;
    Ok(())
}

const LAYERED: &[(&str, &str)] = &[
    ("shop/view/page.ts", "import { price } from \"../model/price.ts\";\n\nexport const page = price;\n"),
    (
        "shop/model/price.ts",
        "import { page } from \"../view/page.ts\";\nexport const price = 1;\nexport const shown = page;\n",
    ),
    ("shop/model/price.test.ts", "import { page } from \"../view/page.ts\";\npage;\n"),
    ("shop/tools/round.ts", "import { price } from \"../model/price\";\nexport const round = price;\n"),
];

#[test]
fn numbers_counted_from_the_code_a_doc_counts_lines_and_the_imports_that_go_up_its_layers() -> Result<()> {
    let fidele = setup().files(LAYERED).open()?;

    write_doc(
        &fidele,
        "01-layers",
        r#"---
base: shop/
layers:
  view: view
  model: model
  tools: [tools]
---

- <Lines layer="model" />
- <Lines path="shop/view" />
- <Upward />
- <Upward without="model" />
- <Lines layer="cellar" />
"#,
    )?;

    expect_labels(&fidele, "list-item", &["3 / 2", "2 / 0", "2", "0", "?"])?;
    assert!(fidele.cli(&["docs"])?.contains(r#"No layer "cellar" in the frontmatter"#));
    Ok(())
}

#[test]
fn a_diagram_is_drawn_and_its_nodes_open_code() -> Result<()> {
    let fidele = setup().open()?;

    let doc = format!(
        r#"```mermaid
flowchart LR
  basket[Basket] --> cherry[Cherry]
  basket --> pear[Pear]
  click cherry "code:{CHERRY}#cherry150 ="
  click pear "code:{APPLE}#pear"
```
"#
    );

    write_doc(&fidele, "01-diagram", &doc)?;
    let drawn = fidele.one("role:graphics-document")?.bounds;
    let pear = fidele.one(r#"role:link label:"Pear""#)?.bounds;
    assert!(pear.x > drawn.x + drawn.width / 2.0);
    assert!(pear.right() < drawn.right());
    fidele.click(r#"role:link label:"Pear""#)?;
    fidele.click(r#"role:link label:"Cherry""#)?;
    fidele.expect_windows(&[CHERRY])?;
    expect_line(&fidele, CHERRY, 150)?;
    assert!(fidele.cli(&["docs"])?.contains(&format!(r#"diagram: {APPLE}: "pear" not found"#)));
    Ok(())
}

fn flowchart(text: &str) -> String {
    format!("```mermaid\nflowchart LR\n  {text}\n```\n")
}

/// A PNG has its width there, with two pixels for each point.
fn saved_width(line: &str) -> Result<f64> {
    let numbered = line.strip_prefix("01-diagram.md:").and_then(|rest| rest.split_once(' '));
    let path = numbered.map_or(line, |(_, path)| path);
    let picture = fs::read(path).with_context(|| path.to_owned())?;
    let width = picture.get(16..20).context("too short for a PNG")?;
    Ok((f64::from(u32::from_be_bytes(width.try_into()?)) / 2.0).round())
}

#[test]
fn the_diagrams_of_a_doc_are_saved_as_pictures_of_the_size_the_window_shows_them_in() -> Result<()> {
    let fidele = setup().open()?;
    let wide: Vec<_> = (0..30).map(|index| format!("step{index}")).collect();
    let narrow = "c[As wide as its letters are in this font]";
    let doc = [flowchart("a[Basket --> b"), flowchart(&wide.join(" --> ")), flowchart(narrow)].join("\n");
    write_doc(&fidele, "01-diagram", &doc)?;
    expect(&2, || Ok(diagrams(&fidele)?.len()))?;
    let shown: Vec<_> = diagrams(&fidele)?.iter().map(|diagram| diagram.bounds.width.round()).collect();

    let printed = fidele.cli(&["docs", "--pictures", ".reading/docs/01-diagram.md"])?;
    let mut lines = printed.trim().lines();
    let mistake = lines.next().unwrap_or_default();
    assert!(mistake.starts_with("01-diagram.md:1 diagram: PeleError: "), "{mistake}");

    assert_eq!(lines.map(saved_width).collect::<Result<Vec<_>>>()?, shown);
    let refusal = fidele.cli(&["docs", "--pictures", "nope"]).expect_err("there is no such doc").to_string();
    assert!(refusal.contains("No doc nope"), "{refusal}");
    Ok(())
}

#[test]
fn a_diagram_with_a_mistake_says_what_is_wrong_and_is_drawn_once_it_is_corrected() -> Result<()> {
    let fidele = setup().open()?;
    let second = flowchart("c --> d");
    write_doc(&fidele, "01-diagram", &format!("{}\n{second}", flowchart("a[Basket --> b")))?;
    fidele.one("role:graphics-document")?;

    expect_so("the mistake is told", || {
        Ok(matches!(labels(&fidele, "label")?.as_slice(), [only] if only.starts_with("PeleError: ")))
    })?;

    write_doc(&fidele, "01-diagram", &format!("{}\n{second}", flowchart("a[Basket] --> b")))?;
    expect(&2, || Ok(diagrams(&fidele)?.len()))
}

#[test]
fn a_diagram_too_wide_for_the_doc_can_be_looked_at_closer_and_moved() -> Result<()> {
    let fidele = setup().open()?;
    let nodes: Vec<_> = (0..7).map(|index| format!(r#"n{index}["a rather long name {index}"]"#)).collect();
    let chain = format!("{}\n  click n3 \"code:{APPLE}\"", nodes.join(" --> "));
    write_doc(&fidele, "01-wide", &flowchart(&chain))?;
    let node = || anyhow::Ok(fidele.find("role:link")?.first().map(|link| link.bounds));
    fidele.one("role:link")?;
    let small = node()?;
    none(&fidele, r#"label:"Reset zoom""#)?;
    fidele.click(r#"label:"Zoom in""#)?;
    fidele.one(r#"label:"Reset zoom""#)?;
    let large = node()?;
    let width = |found: Option<Bounds>| found.map_or(0.0, |found| found.width);
    assert!(width(large) > width(small) * 1.4);
    let at = fidele.one("role:graphics-document")?.bounds;
    let (x, y) = (at.x + at.width / 2.0, at.y + at.height / 2.0);
    fidele.run(&format!("drag {x} {y} {} {y}", x - 60.0))?;
    let moved = node()?.context("the node is gone")?;
    assert!((moved.x - (large.map_or(0.0, |large| large.x) - 60.0)).abs() < 0.5);
    fidele.expect_windows(&[])?;
    fidele.click(r#"label:"Reset zoom""#)?;
    expect(&small, node)
}

fn is_told_of(comments: &str) -> bool {
    let mut after = comments.split(".reading/docs/01-fruit.md:5-6\n").skip(1);
    after.any(|rest| rest.lines().next().is_some_and(|line| line.contains("why two?")))
}

#[test]
fn a_click_in_the_margin_of_a_docs_block_comments_on_it() -> Result<()> {
    let fidele = setup().open()?;
    write_doc(&fidele, "01-fruit", "# Fruit\n\nFirst paragraph.\n\nSecond paragraph,\non two lines.\n")?;

    let click = |across: f64| {
        let Bounds { x, y, .. } = fidele.one(r#"label:"Second paragraph, on two lines.""#)?.bounds;
        fidele.run(&format!("click {} {}", x + across, y + 8.0))
    };

    let close = || {
        fidele.click(&format!(r#"label:"Close {THREAD}""#))?;
        fidele.expect_windows(&[])
    };

    click(40.0)?;
    fidele.expect_windows(&[])?;
    click(-12.0)?;
    assert_eq!(fidele.one("role:multiline-text-input")?.focused, Some(true));
    fidele.type_text("why two?")?;
    fidele.key("cmd-enter")?;
    fidele.expect_windows(&[THREAD])?;
    let comments = fidele.cli(&["comments"])?;
    assert!(is_told_of(&comments), "{comments}");
    fidele.restart()?;
    fidele.expect_windows(&[THREAD])?;
    fidele.expect_message("why two?")?;
    close()?;
    click(-12.0)?;
    fidele.expect_windows(&[THREAD])?;
    fidele.expect_message("why two?")?;
    fidele.click(r#"role:button label:"Resolve""#)?;
    fidele.one(r#"role:button label:"Reopen""#)?;
    close()?;
    click(-12.0)?;
    fidele.expect_windows(&[THREAD])
}
