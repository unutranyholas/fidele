use crate::driver::bounds;
use crate::fidele::{Fidele, Setup, code_windows};
use crate::repository::{APPLE, BANANA, BLUEBERRY, CHERRY};
use crate::sidebar::{CIRCLE, TOTAL, item};
use anyhow::Result;
use serde_json::json;

const UNREAD: &str = r#"role:menu-item label:"Mark as unread""#;
const READ: &str = r#"role:menu-item label:"Mark as read""#;

fn files() -> Result<Fidele> {
    Setup::default().layout(json!({ "view": { "tab": "Files" } })).open()
}

fn with_a_window() -> Result<Fidele> {
    let panels = code_windows(&[(APPLE, bounds(400.0, 40.0, 500.0, 400.0))]);
    Setup::default().layout(json!({ "view": { "tab": "Files" }, "panels": panels })).open()
}

fn expect_disabled(fidele: &Fidele, selector: &str, is_disabled: bool) -> Result<()> {
    fidele.expect_of(selector, &is_disabled, |entry| entry.disabled == Some(true))
}

#[test]
fn the_menus_of_the_branch_mark_only_what_the_branch_changed() -> Result<()> {
    let fidele = Fidele::open()?;

    fidele.expect_counts(&[
        ("", "0/18"),
        ("src", "0/18"),
        (APPLE, "0/2"),
        (BLUEBERRY, "0/10"),
        (CHERRY, "0/6"),
    ])?;

    fidele.mark(&item(APPLE), "read")?;
    fidele.expect_counts(&[("", "2/18"), (APPLE, "2/2"), (CHERRY, "0/6")])?;
    fidele.mark(&item("src"), "read")?;
    fidele.expect_counts(&[("", "18/18"), ("src", "18/18"), (CHERRY, "6/6")])?;
    fidele.open_tab("Files")?;
    // A line is known by its neighbours: the two above a change are read with it.
    fidele.expect_counts(&[("", "22/279"), (APPLE, "4/32"), (BANANA, "0/30"), (CHERRY, "8/206")])?;
    fidele.open_tab("Changes")?;
    fidele.mark(TOTAL, "unread")?;
    fidele.expect_counts(&[("", "0/18"), (BLUEBERRY, "0/10")])
}

#[test]
fn in_the_files_tree_the_menu_of_a_file_a_folder_and_the_root_row_marks_the_files_under_it() -> Result<()> {
    let fidele = files()?;
    fidele.expect_counts(&[("", "0/279"), ("src", "0/278"), (APPLE, "0/32"), (CHERRY, "0/206")])?;
    fidele.click_with(&item(APPLE), "right")?;
    expect_disabled(&fidele, UNREAD, true)?;
    expect_disabled(&fidele, READ, false)?;
    fidele.key("escape")?;
    fidele.mark(&item(APPLE), "read")?;
    fidele.expect_counts(&[("", "32/279"), ("src", "32/278"), (APPLE, "32/32"), (BANANA, "0/30")])?;
    fidele.expect_share("11%")?;
    fidele.click_with(&item(APPLE), "right")?;
    expect_disabled(&fidele, READ, true)?;
    expect_disabled(&fidele, UNREAD, false)?;
    fidele.key("escape")?;
    fidele.mark(&item("src"), "read")?;
    fidele.expect_counts(&[("", "278/279"), ("src", "278/278"), ("tsconfig.json", "0/1")])?;
    fidele.expect_share("99%")?;
    fidele.mark(TOTAL, "read")?;
    fidele.expect_counts(&[("", "279/279"), ("tsconfig.json", "1/1")])?;
    fidele.expect_share("100%")?;
    fidele.mark(&item(BANANA), "unread")?;
    fidele.expect_counts(&[("", "249/279"), ("src", "248/278"), (BANANA, "0/30"), (APPLE, "32/32")])?;
    fidele.mark(TOTAL, "unread")?;
    fidele.expect_counts(&[("", "0/279"), ("src", "0/278"), (APPLE, "0/32")])
}

#[test]
fn in_the_files_tree_the_menu_opens_from_the_keyboard_with_its_first_item_chosen_and_gives_it_back()
-> Result<()> {
    let fidele = files()?;
    fidele.focus_row(&item(BANANA))?;
    fidele.key("shift-f10")?;
    fidele.one("role:menu")?;
    fidele.key("enter")?;
    fidele.expect_counts(&[(BANANA, "30/30")])?;
    fidele.expect_gone("role:menu")?;
    fidele.key("up shift-f10")?;
    fidele.one("role:menu")?;
    fidele.key("enter")?;
    fidele.expect_counts(&[(APPLE, "32/32")])
}

#[test]
fn in_the_files_tree_cmd_z_takes_marks_back_one_by_one_each_with_only_what_it_changed() -> Result<()> {
    let fidele = files()?;
    fidele.click(&item(APPLE))?;
    fidele.expect_windows(&[APPLE])?;
    fidele.key("r")?;
    fidele.expect_counts(&[(APPLE, "32/32")])?;
    fidele.mark(&item("src"), "read")?;
    fidele.expect_counts(&[("src", "278/278")])?;
    fidele.mark(&item(BANANA), "unread")?;
    fidele.expect_counts(&[("src", "248/278")])?;
    fidele.key("cmd-z")?;
    fidele.expect_counts(&[("src", "278/278"), (BANANA, "30/30")])?;
    fidele.key("cmd-z")?;
    fidele.expect_counts(&[("src", "32/278"), (APPLE, "32/32"), (BANANA, "0/30")])?;
    fidele.key("cmd-z")?;
    fidele.expect_counts(&[("src", "0/278"), (APPLE, "0/32")])
}

#[test]
fn in_the_files_tree_cmd_z_in_a_field_is_about_its_text_not_about_marks() -> Result<()> {
    let fidele = files()?;
    fidele.mark(&item(BANANA), "read")?;
    fidele.expect_counts(&[(BANANA, "30/30")])?;
    let branch = fidele.git(&["branch", "--show-current"])?;
    fidele.click(&format!(r#"role:button label:"Branch {branch}""#))?;
    fidele.key("cmd-z escape")?;
    fidele.mark(&item(APPLE), "read")?;
    fidele.expect_counts(&[("src", "62/278")])?;
    fidele.focus_row(&item(APPLE))?;
    fidele.key("cmd-z")?;
    fidele.expect_counts(&[("src", "30/278"), (BANANA, "30/30"), (APPLE, "0/32")])
}

#[test]
fn in_the_files_tree_the_slider_leaves_files_by_how_much_is_unread_and_counts_and_menus_follow() -> Result<()>
{
    let fidele = files()?;
    fidele.mark(&item(APPLE), "read")?;
    fidele.expect_counts(&[("", "32/279")])?;
    fidele.narrow("At least")?;
    fidele.expect_gone(&item(APPLE))?;
    fidele.expect_counts(&[("", "0/247"), ("src", "0/246")])?;
    fidele.restart()?;
    fidele.expect_percent("At least", "1")?;
    fidele.one(&item(BANANA))?;
    fidele.expect_gone(&item(APPLE))?;
    fidele.open_tab("Changes")?;
    fidele.expect_percent("At least", "0")?;
    fidele.open_tab("Files")?;
    fidele.widen("At least")?;
    fidele.one(&item(APPLE))?;
    fidele.narrow("At most")?;
    fidele.expect_gone(&item(BANANA))?;
    fidele.expect_counts(&[("", "32/32"), ("src", "32/32"), (APPLE, "32/32")])?;
    fidele.mark(TOTAL, "unread")?;
    fidele.expect_gone(&item(APPLE))?;
    fidele.widen("At most")?;
    fidele.expect_counts(&[("", "0/279"), (APPLE, "0/32"), (BANANA, "0/30")])
}

#[test]
fn in_the_files_tree_the_sliders_ends_are_moved_by_hand_too_and_not_past_each_other() -> Result<()> {
    let fidele = files()?;
    let most = fidele.one(r#"role:slider label:"At most""#)?.bounds;
    let (at_x, at_y) = (most.x + most.width / 2.0, most.y + most.height / 2.0);
    let half = (most.x - fidele.one(r#"role:slider label:"At least""#)?.bounds.x) / 2.0;
    fidele.run(&format!("drag {at_x} {at_y} to {} {at_y}", at_x - half))?;
    fidele.expect_percent("At most", "50")?;
    fidele.expect_percent("At least", "0")?;
    fidele.click(r#"role:button label:"From 0""#)?;
    fidele.key("tab end")?;
    fidele.expect_percent("At least", "50")?;
    fidele.key("left pagedown shift-left")?;
    fidele.expect_percent("At least", "29")
}

#[test]
fn in_the_files_tree_a_folders_menu_leaves_alone_the_files_the_slider_hides() -> Result<()> {
    let fidele = files()?;
    fidele.mark(&item(APPLE), "read")?;
    fidele.expect_counts(&[(APPLE, "32/32")])?;
    fidele.open_tab("Changes")?;
    fidele.mark(&item(CHERRY), "read")?;
    fidele.expect_counts(&[(CHERRY, "6/6")])?;
    fidele.open_tab("Files")?;
    fidele.narrow("At least")?;
    fidele.expect_gone(&item(APPLE))?;
    fidele.mark(&item("src"), "unread")?;
    fidele.expect_counts(&[("src", "0/246")])?;
    fidele.widen("At least")?;
    fidele.expect_counts(&[("src", "32/278"), (APPLE, "32/32"), (CHERRY, "0/206")])
}

#[test]
fn in_the_files_tree_brackets_skip_what_the_slider_hides_and_the_front_file_stays_until_another_comes()
-> Result<()> {
    let fidele = files()?;
    fidele.mark(&item(BLUEBERRY), "read")?;
    fidele.expect_counts(&[(BLUEBERRY, "10/10")])?;
    fidele.narrow("At least")?;
    fidele.expect_gone(&item(BLUEBERRY))?;
    fidele.click(&item(BANANA))?;
    fidele.expect_windows(&[BANANA])?;
    fidele.key("r")?;
    fidele.expect_counts(&[(BANANA, "30/30")])?;
    fidele.key("]")?;
    fidele.expect_windows(&[CHERRY])?;
    fidele.expect_gone(&item(BANANA))?;
    fidele.key("[")?;
    fidele.expect_windows(&[APPLE])
}

#[test]
fn with_a_window_open_r_typed_in_a_tree_looks_for_a_name_and_marks_nothing() -> Result<()> {
    let fidele = with_a_window()?;
    fidele.expect_windows(&[APPLE])?;
    fidele.focus_row(&item(BANANA))?;
    fidele.key("r к")?;
    fidele.mark(&item(BANANA), "read")?;
    fidele.expect_counts(&[("src", "30/278"), (APPLE, "0/32")])
}

#[test]
fn with_a_window_open_brackets_go_through_the_files_from_a_tree_and_from_the_slider() -> Result<()> {
    let fidele = with_a_window()?;
    fidele.expect_windows(&[APPLE])?;
    fidele.focus_row(&item(CHERRY))?;
    fidele.key("]")?;
    fidele.expect_windows(&[BANANA])?;
    fidele.click(r#"role:button label:"To 100""#)?;
    fidele.key("]")?;
    fidele.expect_windows(&[BLUEBERRY])
}

fn mark_and_take_back(fidele: &Fidele, row: &str, lines: u16) -> Result<()> {
    let expect_count =
        |read: u16| fidele.expect_of(row, &Some(format!("{read}/{lines}")), |row| row.value.clone());

    fidele.expect_offered(CIRCLE, true, false)?;
    fidele.mark_under(CIRCLE, "read")?;
    expect_count(lines)?;
    fidele.expect_offered(CIRCLE, false, true)?;
    fidele.mark_under(CIRCLE, "unread")?;
    expect_count(0)?;
    fidele.expect_offered(CIRCLE, true, false)?;
    fidele.key("escape")?;
    fidele.expect_windows(&[])
}

#[test]
fn the_circle_in_a_title_marks_the_file_the_change_or_the_commit() -> Result<()> {
    let fidele = Fidele::open()?;
    fidele.open_tab("Files")?;
    fidele.click(&item(APPLE))?;
    mark_and_take_back(&fidele, &item(APPLE), 32)?;
    fidele.open_tab("Changes")?;
    fidele.click(&item(APPLE))?;
    mark_and_take_back(&fidele, &item(APPLE), 2)?;
    fidele.open_tab("Commits")?;
    fidele.click_row("Grow cherries")?;
    mark_and_take_back(&fidele, r#"role:tree-item label:"Grow cherries""#, 5)
}
