use crate::driver::{Bounds, bounds};
use crate::fidele::{Fidele, Setup, THREAD, expect, expect_so, window_of, within};
use crate::lines::{HERE, LINKED, OVEN, PIE, USAGES};
use crate::repository::{APPLE, BANANA, BLUEBERRY, commit_to};
use anyhow::{Context as _, Result};
use serde_json::json;
use std::time::Duration;

const FIND: &str = r#"label:"Find""#;

/// In the heading of the first file.
const CIRCLE_OF_APPLE: &str = "id:reading-0";

const OTHER: &str = "team/ovens";

/// Low enough that a file of a diff doesn't fit.
const LOW: Bounds = bounds(300.0, 40.0, 900.0, 300.0);

fn setup() -> Setup {
    Setup::default().files(LINKED)
}

fn open() -> Result<Fidele> {
    setup().open()
}

fn reader() -> Result<Fidele> {
    setup().env("FIDELE_READS", "1").open()
}

fn theirs() -> String {
    format!("{OVEN} {OTHER}")
}

fn replace(fidele: &Fidele, path: &str, from: &str, to: &str) -> Result<()> {
    fidele.edit(path, |text| text.replace(from, to))
}

fn prepend(fidele: &Fidele, path: &str, comment: &str) -> Result<()> {
    fidele.edit(path, |text| format!("{comment}{text}"))
}

fn bake_twice(fidele: &Fidele) -> Result<()> {
    replace(fidele, OVEN, "bake(10)", "bake(12)")?;
    fidele.commit("Bake longer", &[OVEN])?;
    replace(fidele, OVEN, "bake(20)", "bake(22)")?;
    fidele.commit("Bake even longer", &[OVEN])
}

/// Commits to the other branch without a checkout, as an agent in another worktree does.
fn bake(fidele: &Fidele, message: &str, minutes: u32) -> Result<()> {
    let (_, oven) = LINKED.iter().find(|(path, _)| *path == OVEN).context("the oven is linked")?;
    let text = oven.replace("bake(10)", &format!("bake({minutes})"));
    commit_to(&fidele.root, OTHER, message, &[(OVEN, &text)])
}

/// Clicks a number until it takes a comment: it doesn't until the server has said where the line is now.
fn start_comment(fidele: &Fidele, window: &str, line: usize) -> Result<()> {
    let draft = window_of(&format!("New comment on line {line}"));

    within(Duration::from_secs(15), &(), || {
        fidele.click_number(window, &format!("Line {line}"))?;
        within(Duration::from_secs(1), &1, || Ok(fidele.find(&draft)?.len()))
    })
}

fn heading(path: &str) -> String {
    format!(r#"role:heading label:"{path}""#)
}

fn top(fidele: &Fidele, path: &str) -> Result<f64> {
    Ok(fidele.one(&heading(path))?.bounds.y)
}

fn expect_top(fidele: &Fidele, path: &str, place: f64) -> Result<()> {
    expect_so(&format!("{path} is at {place}"), || Ok((top(fidele, path)? - place).abs() < 0.5))
}

#[test]
fn names_in_the_right_column_lead_to_the_code_as_it_is_now() -> Result<()> {
    let fidele = open()?;
    let subject = "Bake longer";
    replace(&fidele, OVEN, "bake(10)", "bake(12)")?;
    fidele.commit(subject, &[OVEN])?;
    prepend(&fidele, OVEN, "// Hot\n// Very\n")?;
    fidele.open_commits(subject, subject, HERE)?;
    fidele.follow(subject, 4, "bake", &window_of(PIE), 1)?;
    fidele.expect_windows(&[subject, PIE])?;

    expect(&Some(Some(true)), || Ok(fidele.lines_of(PIE, "Line 6")?.first().map(|line| line.selected)))?;
    fidele.key("escape")?;
    fidele.expect_windows(&[subject])?;
    let old = fidele.lines_of(subject, "Old line 4")?;
    let Bounds { x, y, width, height } = old.first().context("no old line 4")?.bounds;
    fidele.run(&format!("click {} {}", x + width + 16.0 + 10.0 * 8.0, y + height / 2.0))?;
    fidele.run("wait 500")?;
    fidele.expect_windows(&[subject])?;
    fidele.open_change(OVEN, HERE)?;
    fidele.follow(OVEN, 6, "bake", &window_of(PIE), 1)?;
    fidele.expect_windows(&[OVEN, PIE])
}

/// With every digit taken for any other.
fn shape(text: &str) -> String {
    text.chars().map(|letter| if letter.is_ascii_digit() { '0' } else { letter }).collect()
}

#[test]
fn a_commit_says_who_made_it_and_when() -> Result<()> {
    let fidele = open()?;
    fidele.open_commits("Grow apples", "Grow apples", HERE)?;

    expect(&Some("t · 0000-00-00 00:00".to_owned()), || {
        Ok(fidele.find("role:label id:commit")?.first().map(|label| shape(label.label())))
    })
}

#[test]
fn a_click_on_left_out_lines_shows_more_of_them_and_the_code_stays_in_its_place() -> Result<()> {
    let fidele = open()?;
    let subject = "Grow cherries";
    fidele.open_commits(subject, subject, bounds(300.0, 40.0, 900.0, 240.0))?;
    fidele.expect_line(subject, "Line 198", "cherry198")?;
    fidele.one(r#"label:"197 lines""#)?;
    fidele.expect_no_line(subject, "Line 197")?;
    let before = fidele.height_of(subject, "Line 198")?;
    fidele.click(r#"role:button label:"197 lines""#)?;
    fidele.expect_line(subject, "Line 197", "cherry197 = 197")?;
    assert_eq!(fidele.height_of(subject, "Line 198")?, before);
    fidele.run("scroll 700 200 0 2000")?;
    fidele.expect_line(subject, "Line 178", "cherry178 = 178")?;
    fidele.expect_line(subject, "Old line 178", "cherry178 = 178")?;
    fidele.expect_no_line(subject, "Line 177")?;
    fidele.one(r#"label:"177 lines""#)?;
    fidele.click_with(r#"role:button label:"177 lines""#, "mods=shift")?;
    fidele.run("scroll 700 200 0 9000")?;
    fidele.expect_line(subject, "Line 1", "cherry1 = 1")
}

#[test]
fn find_goes_through_all_files_of_a_commit_to_code_that_isnt_shown_yet_too() -> Result<()> {
    let fidele = open()?;
    let subject = "Grow both";
    let expect_count = |count: &str| fidele.one(&format!(r#"role:status label:"{count}""#));
    replace(&fidele, APPLE, "apple2 = 2;", "apple2 = 'ripe';")?;
    replace(&fidele, BANANA, "banana2 = 2;", "banana2 = 'ripe';")?;
    fidele.commit(subject, &[APPLE, BANANA])?;
    fidele.open_commits(subject, subject, HERE)?;
    fidele.one(r#"label:"25 lines""#)?;
    fidele.run("click 900 100")?;
    fidele.key("cmd-f")?;
    fidele.type_text("ripe")?;
    expect_count("1/2")?;
    fidele.key("enter")?;
    expect_count("2/2")?;
    fidele.key("cmd-a")?;
    fidele.type_text("banana25")?;
    expect_count("1/2")?;
    fidele.expect_line(subject, "Line 25", "banana25")?;
    let y = fidele.line(subject, 25)?.bounds.y;
    fidele.key("escape")?;
    expect(&0, || Ok(fidele.find(FIND)?.len()))?;
    assert_eq!(fidele.line(subject, 25)?.bounds.y, y);
    fidele.expect_windows(&[subject])
}

#[test]
fn new_lines_take_comments_where_the_file_still_has_them() -> Result<()> {
    let fidele = open()?;
    let subject = "Grow apples";

    fidele.edit(APPLE, |text| format!("// Fruit\n{}", text.replace("export const apple32 = 32;\n", "")))?;
    fidele.open_commits(subject, subject, HERE)?;
    fidele.follow(subject, 31, "apple31", USAGES, 1)?;
    fidele.key("escape")?;
    fidele.click_number(subject, "Old line 30")?;
    fidele.click_number(subject, "Line 32")?;
    fidele.run("wait 500")?;
    fidele.expect_windows(&[subject])?;
    fidele.click_number(subject, "Line 31")?;
    fidele.window("New comment on line 32")?;
    fidele.type_text("why more?")?;
    fidele.key("cmd-enter")?;
    fidele.window(THREAD)?;
    fidele.expect_marked(31)?;
    fidele.expect_unmarked(32)?;
    assert!(fidele.cli(&["comments"])?.contains(&format!("{APPLE}:32")));
    prepend(&fidele, APPLE, "// Sweet\n")?;
    let moved = format!("{APPLE}:33");
    expect_so(&moved, || Ok(fidele.cli(&["comments"])?.contains(&moved)))?;
    fidele.expect_marked(31)
}

#[test]
fn a_run_of_commits_is_one_diff_which_takes_comments() -> Result<()> {
    let fidele = open()?;
    fidele.open_commits("Grow apples", "Grow cherries", HERE)?;
    fidele.expect_line("3 commits", "Line 31", "apple31")?;
    fidele.expect_line("3 commits", "Line 1", "blueberry1")?;
    start_comment(&fidele, "3 commits", 31)
}

#[test]
fn a_run_of_commits_is_followed_and_commented_as_the_file_is_now() -> Result<()> {
    let fidele = open()?;
    bake_twice(&fidele)?;
    prepend(&fidele, OVEN, "// Hot\n")?;
    fidele.open_commits("Bake longer", "Bake even longer", HERE)?;
    fidele.follow("2 commits", 4, "bake", &window_of(PIE), 1)?;
    fidele.expect_windows(&["2 commits", PIE])?;
    fidele.key("escape")?;
    fidele.click_number("2 commits", "Line 8")?;
    fidele.expect_windows(&["2 commits", "New comment on line 9"])
}

#[test]
fn a_window_with_a_comment_stays_when_the_run_grows() -> Result<()> {
    let fidele = open()?;
    let subject = "Grow cherries";
    fidele.restart_with(&json!({ "view": { "tab": "Commits" } }))?;
    fidele.click_row(subject)?;
    start_comment(&fidele, subject, 201)?;
    fidele.type_text("half a thought")?;
    fidele.click_with(r#"role:tree-item label:"Plant blueberries""#, "mods=shift")?;
    fidele.window("2 commits")?;
    fidele.window(subject)?;
    assert_eq!(fidele.one("role:multiline-text-input")?.value(), "half a thought");
    Ok(())
}

#[test]
fn another_branch_its_diffs_have_links_and_comments_where_the_file_on_disk_has_the_lines() -> Result<()> {
    let fidele = open()?;
    let theirs = theirs();
    bake(&fidele, "Bake longer", 12)?;
    prepend(&fidele, OVEN, "// Hot\n")?;
    fidele.open_theirs(OTHER, OVEN, HERE)?;
    fidele.follow(&theirs, 1, "bake", &window_of(PIE), 1)?;
    fidele.expect_windows(&[&theirs, PIE])?;
    fidele.key("escape")?;
    fidele.click_number(&theirs, "Line 4")?;
    fidele.run("wait 500")?;
    fidele.expect_windows(&[&theirs])?;
    fidele.click_number(&theirs, "Line 5")?;
    fidele.expect_windows(&[&theirs, "New comment on line 6"])?;
    fidele.type_text("why?")?;
    fidele.key("cmd-enter")?;
    fidele.window(THREAD)?;
    fidele.expect_marked(5)?;
    fidele.restart()?;
    fidele.expect_windows(&[&theirs, THREAD])
}

#[test]
fn another_branch_its_open_windows_follow_commits_made_elsewhere() -> Result<()> {
    let fidele = open()?;
    let theirs = theirs();
    bake(&fidele, "Bake longer", 12)?;
    fidele.open_theirs(OTHER, OVEN, HERE)?;
    fidele.expect_line(&theirs, "Line 4", "bake(12)")?;
    bake(&fidele, "Bake much longer", 99)?;
    fidele.expect_line(&theirs, "Line 4", "bake(99)")
}

#[test]
fn a_readers_commit_read_counts_in_it_in_the_branch_and_in_the_file() -> Result<()> {
    let fidele = reader()?;
    let subject = "Grow apples";
    fidele.open_commits(subject, subject, HERE)?;
    fidele.open_tab("Commits")?;
    let hash = fidele.git(&["log", &format!("--grep={subject}"), "--format=%H"])?;
    fidele.expect_counts(&[(&hash, "2/2")])?;
    fidele.open_tab("Changes")?;
    fidele.expect_counts(&[(APPLE, "2/2")])?;
    fidele.open_tab("Files")?;
    fidele.expect_counts(&[(APPLE, "5/32")])
}

#[test]
fn a_readers_lines_taken_out_are_read_only_in_a_diff() -> Result<()> {
    let fidele = reader()?;

    fidele
        .edit(BANANA, |text| text.replace("export const banana10 = 10;\n", "").replace("= 20;", "= 21;"))?;

    let content = json!({ "Code": { "path": BANANA, "lines": null } });
    let frame = json!({ "x": 300, "y": 20, "width": 500, "height": 760 });
    fidele.restart_with(&json!({ "panels": [{ "id": 1, "content": content, "frame": frame }] }))?;
    fidele.expect_counts(&[(BANANA, "1/3")])?;
    fidele.open_change(BANANA, bounds(300.0, 20.0, 900.0, 760.0))?;
    fidele.open_tab("Changes")?;
    fidele.expect_counts(&[(BANANA, "3/3")])?;
    fidele.restart()?;
    fidele.expect_read(BANANA, "Line 19", true)?;
    fidele.expect_read(BANANA, "Old line 10", true)?;
    fidele.expect_read(BANANA, "Old line 20", true)
}

#[test]
fn a_readers_run_counts_in_each_of_its_commits() -> Result<()> {
    let fidele = reader()?;
    bake_twice(&fidele)?;
    fidele.open_commits("Bake longer", "Bake even longer", HERE)?;
    let hashes = fidele.git(&["log", "-2", "--format=%H"])?;
    fidele.click("role:tab label:Commits")?;
    let counts: Vec<_> = hashes.lines().map(|hash| (hash, "2/2")).collect();
    fidele.expect_counts(&counts)
}

#[test]
fn a_file_is_marked_in_its_heading_which_goes_on_to_the_next_file() -> Result<()> {
    let fidele = open()?;
    fidele.open_commits("Grow apples", "Grow cherries", LOW)?;
    fidele.expect_offered(CIRCLE_OF_APPLE, true, false)?;
    let start = top(&fidele, APPLE)?;

    fidele.mark_under(CIRCLE_OF_APPLE, "read")?;
    expect_top(&fidele, BLUEBERRY, start)?;
    fidele.run("scroll 600 200 0 40")?;
    fidele.expect_offered(CIRCLE_OF_APPLE, false, true)?;
    fidele.mark_under(CIRCLE_OF_APPLE, "unread")?;
    expect_top(&fidele, BLUEBERRY, start)?;
    fidele.run("scroll 600 200 0 40")?;
    fidele.expect_offered(CIRCLE_OF_APPLE, true, false)
}

#[test]
fn a_click_on_a_heading_collapses_its_file_and_opens_it_again() -> Result<()> {
    let fidele = open()?;
    fidele.open_commits("Grow apples", "Grow cherries", LOW)?;
    let place = heading(APPLE);
    let Bounds { y, height, .. } = fidele.one(&place)?.bounds;

    // From the middle of the file, where its heading is over the code.
    fidele.run("scroll 600 200 0 -50")?;
    fidele.click(&place)?;
    expect_top(&fidele, BLUEBERRY, y + height)?;
    assert!((top(&fidele, APPLE)? - y).abs() < 0.5);

    // The circle has a menu of its own.
    fidele.expect_offered(CIRCLE_OF_APPLE, true, false)?;
    assert!((top(&fidele, BLUEBERRY)? - (y + height)).abs() < 0.5);

    fidele.click(&place)?;
    expect_so("the file is open again", || Ok(top(&fidele, BLUEBERRY)? > y + 2.0 * height))?;
    assert!((top(&fidele, APPLE)? - y).abs() < 0.5);
    Ok(())
}

#[test]
fn a_heading_stays_at_the_top_while_its_file_goes_by() -> Result<()> {
    let fidele = open()?;
    fidele.open_commits("Grow apples", "Grow cherries", LOW)?;

    let line = || -> Result<f64> {
        Ok(fidele.find(r#"role:row label:"Line 31""#)?.first().map_or(0.0, |row| row.bounds.y))
    };

    let (heading, before) = (top(&fidele, APPLE)?, line()?);
    fidele.run("scroll 600 200 0 -50")?;
    expect_so("the code goes by", || Ok((line()? - (before - 50.0)).abs() < 0.5))?;
    assert_eq!(top(&fidele, APPLE)?, heading);
    Ok(())
}
