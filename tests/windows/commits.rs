use crate::fidele::{Fidele, Setup, THREAD, expect, expect_so};
use crate::repository::{APPLE, BANANA, BLUEBERRY, CHERRY, write};
use crate::sidebar::{UNCOMMITTED, item};
use anyhow::Result;
use serde_json::json;

const CHERRIES: &str = "Grow cherries";
const BLUEBERRIES: &str = "Plant blueberries";
const APPLES: &str = "Grow apples";

const DATE: &str = "src/date.ts";

fn listed() -> Result<Fidele> {
    Setup::default().layout(json!({ "view": { "tab": "Commits" } })).open()
}

fn commit(subject: &str) -> String {
    format!(r#"role:tree-item label:"{subject}""#)
}

fn shift_click(fidele: &Fidele, subject: &str) -> Result<()> {
    fidele.click_with(&commit(subject), "mods=shift")
}

fn text_of(fidele: &Fidele, window: &str, label: &str) -> Result<String> {
    let lines = fidele.lines_of(window, label)?;
    Ok(lines.iter().map(|line| line.value()).collect::<Vec<_>>().join(","))
}

fn expect_count(fidele: &Fidele, subject: &str, count: &str) -> Result<()> {
    fidele.expect_of(&commit(subject), &Some(count.to_owned()), |row| row.value.clone())
}

#[test]
fn a_change_goes_through_the_branch_with_another_tab_open_too() -> Result<()> {
    let fidele = Fidele::open()?;
    fidele.click(&item(APPLE))?;
    fidele.expect_windows(&[APPLE])?;
    fidele.open_tab("Files")?;
    fidele.restart()?;
    fidele.expect_windows(&[APPLE])?;
    fidele.key("]")?;
    fidele.expect_windows(&[BLUEBERRY])
}

#[test]
fn in_the_list_a_commit_opens_once_and_brackets_go_through_the_commits() -> Result<()> {
    let fidele = listed()?;
    fidele.click_row(CHERRIES)?;
    fidele.expect_windows(&[CHERRIES])?;
    fidele.click_row(APPLES)?;
    fidele.expect_windows(&[CHERRIES, APPLES])?;
    fidele.click_row(CHERRIES)?;
    fidele.expect_windows(&[APPLES, CHERRIES])?;
    fidele.key("]")?;
    fidele.expect_windows(&[APPLES, BLUEBERRIES])?;
    fidele.restart()?;
    fidele.expect_windows(&[APPLES, BLUEBERRIES])?;
    fidele.key("[")?;
    fidele.expect_windows(&[APPLES, CHERRIES])
}

#[test]
fn in_the_list_shift_and_a_click_make_one_diff_of_neighbouring_commits() -> Result<()> {
    let fidele = listed()?;
    fidele.click_row(CHERRIES)?;
    fidele.expect_windows(&[CHERRIES])?;
    fidele.expect_chosen(&[CHERRIES])?;
    shift_click(&fidele, BLUEBERRIES)?;
    fidele.expect_windows(&["2 commits"])?;
    fidele.expect_chosen(&[CHERRIES, BLUEBERRIES])?;
    shift_click(&fidele, APPLES)?;
    fidele.expect_windows(&["3 commits"])?;
    fidele.expect_of(&commit(APPLES), &Some(false), |row| row.focused)?;
    shift_click(&fidele, BLUEBERRIES)?;
    fidele.expect_windows(&["2 commits"])?;

    fidele.restart()?;
    fidele.expect_windows(&["2 commits"])?;
    fidele.expect_chosen(&[CHERRIES, BLUEBERRIES])?;
    fidele.key("]")?;
    fidele.expect_windows(&[APPLES])?;
    shift_click(&fidele, BLUEBERRIES)?;
    fidele.expect_windows(&["2 commits"])?;
    fidele.key("[")?;
    fidele.expect_windows(&[CHERRIES])?;
    fidele.key("escape")?;
    fidele.expect_windows(&[])?;
    fidele.expect_chosen(&[CHERRIES])
}

#[test]
fn in_the_list_shift_and_an_arrow_extend_the_run_and_leave_the_keyboard_in_the_list() -> Result<()> {
    let fidele = listed()?;
    fidele.row(CHERRIES)?;
    fidele.open_tab("Commits")?;
    fidele.key("tab down")?;
    fidele.expect_focused(&commit(CHERRIES))?;
    fidele.key("shift-down")?;
    fidele.expect_windows(&["2 commits"])?;
    fidele.key("shift-down")?;
    fidele.expect_windows(&["3 commits"])?;
    fidele.expect_focused(&commit(APPLES))?;
    fidele.key("shift-up")?;
    fidele.expect_windows(&["2 commits"])?;
    fidele.expect_chosen(&[CHERRIES, BLUEBERRIES])
}

#[test]
fn in_the_list_the_files_of_the_commits_on_screen_are_under_it_and_lead_to_their_places_in_the_diff()
-> Result<()> {
    let fidele = listed()?;
    fidele.edit(APPLE, |text| text.replace(" = ", " = 1 + "))?;
    fidele.edit(BANANA, |text| text.replace("banana10 = 10", "banana10 = 11"))?;
    fidele.git(&["commit", "-qm", "Count again", APPLE, BANANA])?;
    fidele.click_row("Count again")?;
    fidele.expect_windows(&["Count again"])?;
    fidele.expect_counts(&[("src", "0/66"), (APPLE, "0/64"), (BANANA, "0/2")])?;
    let banana = || text_of(&fidele, "Count again", "Line 10");
    assert!(!banana()?.contains("banana"));
    fidele.click(&item(BANANA))?;
    expect_so("the diff is at the banana", || Ok(banana()?.contains("banana10")))?;

    fidele.mark(&item(BANANA), "read")?;
    fidele.expect_counts(&[("src", "2/66"), (BANANA, "2/2"), (APPLE, "0/64")])?;
    expect_count(&fidele, "Count again", "2/66")?;

    shift_click(&fidele, CHERRIES)?;
    fidele.expect_windows(&["2 commits"])?;
    fidele.expect_counts(&[("src", "2/71"), (CHERRY, "0/5")])?;
    fidele.key("escape")?;
    fidele.expect_windows(&[])?;
    fidele.click(&item(BANANA))?;
    fidele.expect_windows(&["2 commits"])?;
    expect(&1, || Ok(fidele.lines_of("2 commits", "Line 10")?.len()))?;
    fidele.open_tab("Changes")?;
    fidele.expect_rows(&["src", APPLE, BANANA, BLUEBERRY, CHERRY])
}

#[test]
fn in_the_list_the_branch_the_commits_left_is_at_their_end_and_a_click_shows_it() -> Result<()> {
    let fidele = listed()?;
    fidele.git(&["switch", "-qc", "team/fruit"])?;
    fidele.git(&["branch", "-f", "master", "origin/master"])?;
    fidele.expect_commits(&[UNCOMMITTED, CHERRIES, BLUEBERRIES, APPLES, "master"])?;
    fidele.click_row(CHERRIES)?;
    fidele.expect_windows(&[CHERRIES])?;
    fidele.click_row("master")?;
    fidele.one(r#"role:button label:"Branch master""#)?;
    fidele.expect_commits(&["Start"])?;
    fidele.expect_tab("Commits")?;
    fidele.expect_chosen(&[])?;
    fidele.expect_rows(&[])?;
    fidele.click(r#"role:button label:"Branch master""#)?;
    fidele.click(r#"role:list-box-option label:"team/fruit""#)?;
    fidele.expect_commits(&[UNCOMMITTED, CHERRIES, BLUEBERRIES, APPLES, "master"])
}

/// Shows what isn't committed, with a new file in it, and leaves it in front.
fn show_uncommitted(fidele: &Fidele) -> Result<()> {
    expect_count(fidele, UNCOMMITTED, "0/1")?;
    fidele.click_row(UNCOMMITTED)?;
    fidele.expect_windows(&[UNCOMMITTED])?;
    fidele.expect_counts(&[(CHERRY, "0/1")])?;
    fidele.expect_chosen(&[UNCOMMITTED])?;

    write(&fidele.root, DATE, "export const date = 1;\n")?;
    expect_count(fidele, UNCOMMITTED, "0/2")?;
    fidele.expect_counts(&[(DATE, "0/1")])?;
    fidele.click(&item(DATE))?;

    expect_so("the diff has the new file", || Ok(text_of(fidele, UNCOMMITTED, "Line 1")?.contains("date")))?;

    fidele.key("]")?;
    fidele.expect_windows(&[CHERRIES])?;
    fidele.key("[")?;
    fidele.expect_windows(&[UNCOMMITTED])
}

#[test]
fn in_the_list_what_isnt_committed_is_over_the_commits_and_goes_when_it_is() -> Result<()> {
    let fidele = listed()?;
    show_uncommitted(&fidele)?;
    fidele.git(&["commit", "-qm", "Eat a cherry", CHERRY])?;
    fidele.expect_gone(&item(CHERRY))?;
    fidele.expect_windows(&[UNCOMMITTED])?;
    fidele.click_number(UNCOMMITTED, "Line 1")?;
    let draft = "New comment on line 1";
    fidele.window(draft)?;
    fidele.type_text("half a thought")?;
    fidele.git(&["add", "."])?;
    fidele.git(&["commit", "-qm", "Eat dates"])?;
    fidele.expect_windows(&["Eat dates", draft])?;
    let fields = fidele.find("role:multiline-text-input")?;
    assert!(fields.iter().any(|field| field.value() == "half a thought"));
    fidele.expect_gone(&commit(UNCOMMITTED))?;
    fidele.expect_counts(&[(DATE, "0/1")])?;

    expect_so("the commit has the new file", || {
        Ok(text_of(&fidele, "Eat dates", "Line 1")?.contains("date"))
    })?;

    fidele.key("cmd-enter")?;
    fidele.expect_windows(&["Eat dates", THREAD])?;
    fidele.key("escape")?;
    fidele.key("escape")?;
    fidele.expect_commits(&["Eat dates", "Eat a cherry", CHERRIES, BLUEBERRIES, APPLES])
}
