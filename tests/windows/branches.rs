use crate::fidele::{Fidele, Setup};
use crate::repository::{APPLE, BLUEBERRY, CHERRY, commit_to};
use crate::sidebar::item;
use anyhow::Result;
use serde_json::json;

const FIG: &str = "src/fig.ts";
const OVEN: &str = "src/oven.ts";

const OTHER: &str = "team/ovens";

fn oven(minutes: u32) -> String {
    format!("export const oven = {minutes};\n")
}

fn open() -> Result<Fidele> {
    Setup::default().file(OVEN, &oven(10)).open()
}

fn own(fidele: &Fidele) -> Result<String> {
    fidele.git(&["branch", "--show-current"])
}

fn prepare(fidele: &Fidele) -> Result<()> {
    let files = [(OVEN, oven(12)), (FIG, "export const fig = 1;\n".to_owned())];
    let files = files.each_ref().map(|(path, text)| (*path, text.as_str()));
    commit_to(&fidele.root, OTHER, "Bake longer", &files)
}

fn button(name: &str) -> String {
    format!(r#"role:button label:"Branch {name}""#)
}

fn choose(fidele: &Fidele, from: &str, to: &str) -> Result<()> {
    fidele.click(&button(from))?;
    fidele.click(&format!(r#"role:list-box-option label:"{to}""#))?;
    fidele.one(&button(to))?;
    Ok(())
}

fn show_other(fidele: &Fidele) -> Result<()> {
    fidele.restart_with(&json!({ "view": { "branch": OTHER } }))
}

fn state(fidele: &Fidele) -> Result<[String; 3]> {
    Ok([
        fidele.git(&["status", "--porcelain"])?,
        fidele.git(&["reflog"])?,
        fidele.git(&["worktree", "list"])?,
    ])
}

#[test]
fn another_branch_is_chosen_by_name_shown_in_the_sidebar_and_kept() -> Result<()> {
    let fidele = open()?;
    prepare(&fidele)?;
    let mine = own(&fidele)?;
    let before = state(&fidele)?;
    fidele.one(&item(APPLE))?;
    fidele.click(&button(&mine))?;
    fidele.expect_options(&[&mine, OTHER])?;
    fidele.type_text("oven")?;
    fidele.expect_options(&[OTHER])?;
    fidele.key("enter")?;
    fidele.expect_focused(&button(OTHER))?;
    fidele.expect_rows(&["src", FIG, OVEN])?;
    fidele.expect_counts(&[(FIG, "0/1")])?;
    fidele.open_tab("Commits")?;
    fidele.expect_commits(&["Bake longer", &mine])?;
    fidele.open_tab("Files")?;
    fidele.one(&item(BLUEBERRY))?;
    fidele.open_tab("Changes")?;

    fidele.restart()?;
    fidele.one(&button(OTHER))?;
    fidele.expect_rows(&["src", FIG, OVEN])?;
    choose(&fidele, OTHER, &mine)?;
    fidele.one(&item(APPLE))?;
    assert_eq!(state(&fidele)?, before);
    Ok(())
}

#[test]
fn arrows_go_round_the_list_of_branches_and_enter_takes_the_one_they_are_at() -> Result<()> {
    let fidele = open()?;
    prepare(&fidele)?;
    let mine = own(&fidele)?;
    fidele.click(&button(&mine))?;
    fidele.expect_options(&[&mine, OTHER])?;
    fidele.key("down")?;
    fidele.key("down")?;
    fidele.key("up")?;
    fidele.key("enter")?;
    fidele.one(&button(OTHER))?;
    Ok(())
}

#[test]
fn files_of_another_branch_open_as_diffs_and_a_bracket_goes_through_them() -> Result<()> {
    let fidele = open()?;
    prepare(&fidele)?;
    show_other(&fidele)?;
    fidele.click(&item(FIG))?;
    fidele.expect_windows(&[&format!("{FIG} {OTHER}")])?;
    fidele.key("]")?;
    fidele.expect_windows(&[&format!("{OVEN} {OTHER}")])
}

#[test]
fn commits_made_on_the_shown_branch_elsewhere_appear() -> Result<()> {
    let fidele = open()?;
    prepare(&fidele)?;
    show_other(&fidele)?;
    fidele.expect_rows(&["src", FIG, OVEN])?;
    let files = [(OVEN, oven(99)), ("src/plum.ts", "plum;\n".to_owned())];
    let files = files.each_ref().map(|(path, text)| (*path, text.as_str()));
    commit_to(&fidele.root, OTHER, "Bake much longer", &files)?;
    fidele.expect_rows(&["src", FIG, OVEN, "src/plum.ts"])
}

#[test]
fn the_sidebar_follows_a_checkout_made_elsewhere_and_leaves_a_branch_that_is_gone() -> Result<()> {
    let fidele = open()?;
    let mine = own(&fidele)?;
    prepare(&fidele)?;
    fidele.git(&["branch", "short-lived", OTHER])?;
    fidele.restart_with(&json!({ "view": { "branch": "no-such-branch" } }))?;
    fidele.one(&button(&mine))?;
    fidele.one(&item(APPLE))?;
    choose(&fidele, &mine, "short-lived")?;
    fidele.one(&item(FIG))?;
    fidele.git(&["branch", "-D", "short-lived"])?;
    fidele.one(&button(&mine))?;
    fidele.one(&item(APPLE))?;

    fidele.edit(CHERRY, |text| text.replace("export const cherry206 = 206;\n", ""))?;
    fidele.git(&["switch", "-q", OTHER])?;
    fidele.one(&button(OTHER))?;
    fidele.one(&item(FIG))?;
    fidele.git(&["switch", "-q", "--detach"])?;
    let hash = fidele.git(&["rev-parse", "--short", "HEAD"])?;
    fidele.one(&button(&hash))?;
    fidele.one(&item(FIG))?;
    choose(&fidele, &hash, &mine)?;
    fidele.one(&item(APPLE))?;
    choose(&fidele, &mine, &hash)?;
    fidele.one(&item(FIG))?;
    Ok(())
}

#[test]
fn escape_closes_the_list_of_branches_and_leaves_the_windows() -> Result<()> {
    let fidele = open()?;
    fidele.click(&item(BLUEBERRY))?;
    fidele.expect_windows(&[BLUEBERRY])?;
    let mine = own(&fidele)?;
    fidele.click(&button(&mine))?;
    fidele.expect_options(&[&mine])?;
    fidele.type_text("m")?;
    fidele.key("escape")?;
    fidele.expect_gone("role:list-box-option")?;
    fidele.expect_windows(&[BLUEBERRY])?;
    fidele.expect_focused(&button(&mine))?;
    fidele.key("down")?;
    fidele.expect_options(&[&mine])?;
    fidele.key("enter")?;
    fidele.expect_gone("role:list-box-option")?;
    fidele.expect_focused(&button(&mine))
}
