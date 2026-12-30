use crate::driver::{Bounds, bounds};
use crate::fidele::{
    Fidele, Setup, THREAD, code_windows, design, expect, expect_so, frame_json, high_for, window_of,
};
use crate::lines::{LINKED, OVEN, PIE, USAGES};
use crate::repository::{APPLE, BLUEBERRY, CHERRY};
use crate::sidebar::{CIRCLE, item};
use anyhow::{Context as _, Result};
use serde_json::{Value, json};
use std::fmt::Write as _;

const HERE: Bounds = bounds(300.0, 40.0, 400.0, 320.0);
const FIND: &str = r#"label:"Find""#;

/// All but the last six lines of a short file are on screen in it.
fn tall() -> Bounds {
    bounds(300.0, design("title.height"), 500.0, high_for(26))
}

fn linked(layout: Value) -> Result<Fidele> {
    Setup::default().files(LINKED).layout(layout).open()
}

fn reader(layout: Value) -> Result<Fidele> {
    Setup::default().files(LINKED).env("FIDELE_READS", "1").layout(layout).open()
}

fn in_files(path: &str, frame: Bounds) -> Value {
    json!({ "view": { "tab": "Files" }, "panels": code_windows(&[(path, frame)]) })
}

fn expect_selected(fidele: &Fidele, window: &str, line: usize) -> Result<()> {
    expect_so(&format!("line {line} of {window} is selected"), || {
        Ok(fidele.lines_of(window, &format!("Line {line}"))?.first().is_some_and(|row| row.is_selected()))
    })
}

/// How many lines of a file its row in the Files tab says were read.
fn seen_in(fidele: &Fidele, path: &str) -> Result<usize> {
    let row = fidele.one(&item(path))?;
    let seen = row.value().split('/').next().context("a row has a count")?;
    Ok(seen.parse()?)
}

#[test]
fn a_name_leads_to_its_definition_in_another_file_and_in_its_own() -> Result<()> {
    let fidele = linked(json!({ "panels": code_windows(&[(PIE, HERE)]) }))?;
    fidele.follow(PIE, 4, "apple1", &window_of(APPLE), 1)?;
    fidele.expect_windows(&[PIE, APPLE])?;
    expect_selected(&fidele, APPLE, 1)?;
    let [from, to] = [fidele.window(PIE)?.bounds, fidele.window(APPLE)?.bounds];
    assert!(to.x >= from.right());
    fidele.key("escape")?;
    fidele.expect_windows(&[PIE])?;
    fidele.follow(PIE, 7, "filling", &window_of(PIE), 2)?;

    expect_so("line 4 is selected", || {
        Ok(fidele.find(r#"role:row label:"Line 4""#)?.iter().any(|row| row.is_selected()))
    })
}

#[test]
fn a_declaration_leads_to_its_only_usage_at_once_and_to_several_through_a_menu() -> Result<()> {
    let fidele = linked(json!({ "panels": code_windows(&[(PIE, HERE)]) }))?;

    let usages = || {
        let entries = fidele.find("role:menu-item")?;
        Ok(entries.iter().map(|entry| entry.label().to_owned()).collect::<Vec<_>>())
    };

    let menu = || Ok(fidele.find(r#"role:menu label:"Usages""#)?.len());
    let both = || expect(&vec!["dinner oven.ts:4".to_owned(), "supper oven.ts:8".to_owned()], usages);

    fidele.follow(PIE, 10, "crust", &window_of(OVEN), 1)?;
    expect_selected(&fidele, OVEN, 8)?;
    fidele.key("escape")?;
    fidele.expect_windows(&[PIE])?;
    fidele.follow(PIE, 6, "bake", USAGES, 1)?;
    both()?;
    fidele.key("escape")?;
    expect(&0, menu)?;
    fidele.expect_windows(&[PIE])?;
    fidele.follow(PIE, 6, "bake", USAGES, 1)?;
    both()?;
    fidele.key("down")?;
    fidele.key("enter")?;
    fidele.expect_windows(&[PIE, OVEN])?;
    expect_selected(&fidele, OVEN, 4)?;
    fidele.key("escape")?;
    fidele.expect_windows(&[PIE])?;
    fidele.follow(PIE, 11, "crumbs", USAGES, 1)?;
    expect(&Vec::new(), usages)
}

#[test]
fn find_goes_through_the_matches_in_a_window_and_escape_closes_it_alone() -> Result<()> {
    let windows = code_windows(&[(APPLE, HERE), (CHERRY, bounds(500.0, 80.0, 500.0, 400.0))]);
    let fidele = linked(json!({ "panels": windows }))?;
    let expect_count = |count: &str| fidele.one(&format!(r#"role:status label:"{count}""#));
    let expect_closed = || expect(&0, || Ok(fidele.find(FIND)?.len()));
    let height = || Ok::<_, anyhow::Error>(fidele.line(CHERRY, 150)?.bounds.y);

    fidele.click_code(CHERRY, 1, 50)?;
    fidele.key("cmd-f")?;
    assert!(fidele.one(FIND)?.is_focused());
    fidele.type_text("CHERRY15")?;
    expect_count("1/11")?;
    fidele.line(CHERRY, 15)?;
    fidele.key("enter")?;
    expect_count("2/11")?;
    fidele.expect_line(CHERRY, "Line 150", "cherry150")?;
    fidele.click(r#"role:button label:"Next match""#)?;
    expect_count("3/11")?;
    fidele.click(r#"role:button label:"Previous match""#)?;
    expect_count("2/11")?;
    fidele.click(FIND)?;
    fidele.key("shift-enter shift-enter")?;
    expect_count("11/11")?;
    fidele.key("enter")?;
    expect_count("1/11")?;
    fidele.key("cmd-a")?;
    fidele.type_text("cherry150")?;
    expect_count("1/1")?;
    fidele.expect_line(CHERRY, "Line 150", "cherry150")?;
    let y = height()?;
    fidele.key("escape")?;
    expect_closed()?;
    assert_eq!(height()?, y);
    fidele.key("cmd-f")?;
    assert_eq!(fidele.one(FIND)?.value(), "cherry150");
    fidele.type_text("plum")?;
    expect_count("0")?;
    fidele.key("escape")?;
    expect_closed()?;
    fidele.expect_windows(&[APPLE, CHERRY])?;
    fidele.key("escape")?;
    fidele.expect_windows(&[APPLE])
}

#[test]
fn open_windows_of_a_file_that_changes_show_its_new_text_and_keep_their_place() -> Result<()> {
    let mut panels = code_windows(&[(CHERRY, HERE)]);
    let frame = Bounds { x: 710.0, width: 680.0, ..tall() };
    let content = json!({ "Change": { "path": APPLE, "branch": null } });
    let change = json!({ "id": 2, "content": content, "frame": frame_json(frame) });
    panels.as_array_mut().context("windows are a list")?.push(change);
    let fidele = linked(json!({ "panels": panels }))?;

    fidele.expect_line(APPLE, "Line 32", "apple32 = 32")?;
    fidele.run(&format!("scroll 500 200 0 -{}", 50.0 * design("code.line")))?;
    fidele.expect_line(CHERRY, "Line 60", "cherry60")?;
    let y = fidele.line(CHERRY, 60)?.bounds.y;
    fidele.edit(APPLE, |text| format!("// Fruit\n{}", text.replace("apple32 = 32", "apple32 = 'ripe'")))?;
    fidele.edit(CHERRY, |text| format!("// One\n// Two\n{text}"))?;
    fidele.expect_line(APPLE, "Line 1", "// Fruit")?;
    fidele.expect_line(APPLE, "Line 33", "apple32 = 'ripe'")?;
    fidele.expect_line(CHERRY, "Line 60", "cherry58")?;
    assert_eq!(fidele.line(CHERRY, 60)?.bounds.y, y);
    Ok(())
}

fn commented() -> Result<Fidele> {
    linked(json!({ "panels": code_windows(&[(APPLE, bounds(300.0, 40.0, 400.0, 740.0))]) }))
}

#[test]
fn a_line_with_an_open_thread_is_marked_and_the_mark_follows_its_code() -> Result<()> {
    let fidele = commented()?;
    fidele.click_number(APPLE, "Line 5")?;
    fidele.window("New comment on line 5")?;
    fidele.type_text("why five?")?;
    fidele.key("cmd-enter")?;
    fidele.expect_marked(5)?;
    fidele.expect_unmarked(6)?;
    fidele.edit(APPLE, |text| format!("// One\n// Two\n{text}"))?;
    fidele.expect_marked(7)?;
    fidele.expect_unmarked(5)?;
    fidele.edit(APPLE, |text| text.replacen("export const apple5 = 5;\n", "", 1))?;
    fidele.expect_unmarked(7)?;
    let listed = fidele.cli(&["comments"])?;
    let id = listed.split_once("# ").and_then(|(_, rest)| rest.split_whitespace().next());
    let id = id.context("a thread has an id")?;
    fidele.cli(&["move", id, &format!("{APPLE}:9-10")])?;
    fidele.expect_marked(9)?;
    fidele.expect_marked(10)?;
    fidele.cli(&["resolve", id])?;
    fidele.expect_unmarked(9)?;
    fidele.cli(&["reopen", id])?;
    fidele.expect_marked(9)
}

#[test]
fn lines_dragged_over_are_commented_together() -> Result<()> {
    let fidele = commented()?;
    let middle = |line: usize| Ok::<_, anyhow::Error>(fidele.line(APPLE, line)?.bounds.center());
    fidele.run(&format!("drag {} to {}", middle(8)?, middle(5)?))?;
    fidele.expect_windows(&[APPLE, "New comment on lines 5–8"])?;
    fidele.type_text("why these?")?;
    fidele.key("cmd-enter")?;
    fidele.window(THREAD)?;
    fidele.expect_marked(5)?;
    fidele.expect_marked(8)?;
    fidele.expect_unmarked(9)?;
    fidele.run(&format!("drag {} to {}", middle(6)?, middle(10)?))?;
    fidele.expect_windows(&[APPLE, THREAD, "New comment on lines 6–10"])
}

#[test]
fn lines_on_screen_for_a_second_are_read_look_so_once_they_come_back_and_after_another_start() -> Result<()> {
    let fidele = reader(in_files(CHERRY, Bounds { height: high_for(14), ..HERE }))?;
    fidele.expect_read(CHERRY, "Line 1", false)?;
    expect_so("more than 12 lines are read", || Ok(seen_in(&fidele, CHERRY)? > 12))?;
    assert!(seen_in(&fidele, CHERRY)? < 17);
    fidele.run("wait 500")?;
    fidele.expect_read(CHERRY, "Line 1", false)?;
    fidele.run("scroll 500 200 0 -1000")?;
    fidele.expect_no_line(CHERRY, "Line 1")?;
    fidele.run("scroll 500 200 0 1000")?;
    fidele.expect_read(CHERRY, "Line 1", true)?;
    fidele.expect_read(CHERRY, "Line 10", true)?;
    fidele.restart()?;
    fidele.expect_read(CHERRY, "Line 10", true)
}

#[test]
fn lines_on_screen_look_read_at_once_when_they_are_marked_by_hand() -> Result<()> {
    let fidele = Setup::default().files(LINKED).env("FIDELE_READS", "1").open()?;
    fidele.restart_with(&in_files(APPLE, tall()))?;
    fidele.expect_counts(&[(APPLE, "26/32")])?;
    fidele.expect_read(APPLE, "Line 1", false)?;
    fidele.mark_under(CIRCLE, "unread")?;
    fidele.expect_counts(&[(APPLE, "0/32")])?;
    fidele.one(r#"role:button label:"0% read, 0 of 32 lines""#)?;
    fidele.key("r")?;
    fidele.one(r#"role:button label:"100% read, 32 of 32 lines""#)?;
    fidele.expect_read(APPLE, "Line 1", true)
}

#[test]
fn an_edited_line_is_unread_and_code_that_moved_to_another_file_is_still_read() -> Result<()> {
    let fidele = reader(in_files(APPLE, tall()))?;
    fidele.expect_counts(&[(APPLE, "26/32")])?;
    // The window goes, or it would read the new line at once.
    fidele.key("escape")?;
    fidele.expect_windows(&[])?;
    fidele.edit(APPLE, |text| text.replacen("apple10 = 10", "apple10 = 11", 1))?;
    fidele.expect_counts(&[(APPLE, "25/32")])?;

    let moved = (20..=24).fold(String::new(), |mut moved, at| {
        let _ignored = writeln!(moved, "  export const apple{at} = {at};");
        moved
    });

    fidele.edit(BLUEBERRY, |_| format!("const fig = 1;\n{moved}const figs = 2;\n"))?;
    fidele.expect_counts(&[(BLUEBERRY, "5/7")])
}

#[test]
fn an_agents_window_reads_nothing() -> Result<()> {
    let fidele = linked(in_files(PIE, tall()))?;
    fidele.expect_read(PIE, "Line 1", false)?;
    fidele.run("wait 2500")?;
    fidele.expect_read(PIE, "Line 1", false)?;
    assert_eq!(seen_in(&fidele, PIE)?, 0);
    Ok(())
}
