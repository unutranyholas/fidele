use crate::driver::{Bounds, bounds};
use crate::fidele::{Fidele, Setup, code_windows, design, expect, expect_so};
use crate::repository::{APPLE, BANANA, BLUEBERRY, CHERRY, write};
use crate::sidebar::{TOTAL, UNCOMMITTED, item};
use anyhow::Result;
use serde_json::json;
use std::fs;

const FILES: &[&str] = &["src", APPLE, BANANA, BLUEBERRY, CHERRY, "tsconfig.json"];
const CHANGED: &[&str] = &["src", APPLE, BLUEBERRY, CHERRY];
const FOLDER: &str = r#"role:navigation label:"Folder""#;
const DIALOG: &str = r#"role:dialog label:"Open a file""#;
const LEFT: Bounds = bounds(300.0, 40.0, 500.0, 400.0);
const RIGHT: Bounds = bounds(500.0, 80.0, 500.0, 400.0);
const DAY: &str = "src/view/day/date.ts";
const WEEK: &str = "src/view/week.ts";
const DATE: (&str, &str) = ("src/date.ts", "export const date = 1;\n");

fn expect_folder(fidele: &Fidele, folder: &str) -> Result<()> {
    fidele.expect_of(FOLDER, &folder.to_owned(), |navigation| navigation.value().to_owned())
}

/// The rows of these, with all the files after them.
fn and_files<'a>(first: &[&'a str]) -> Vec<&'a str> {
    [first, FILES].concat()
}

fn label(name: &str) -> String {
    format!(r#"role:tree-item label:"{name}""#)
}

#[test]
fn another_start_keeps_the_sidebars_tab() -> Result<()> {
    let fidele = Fidele::open()?;
    fidele.expect_tab("Changes")?;
    fidele.expect_rows(CHANGED)?;
    fidele.open_tab("Files")?;
    fidele.restart()?;
    fidele.expect_tab("Files")?;
    fidele.expect_rows(FILES)?;
    fidele.open_tab("Commits")?;
    fidele.restart()?;
    fidele.expect_tab("Commits")?;
    fidele.expect_commits(&[UNCOMMITTED, "Grow cherries", "Plant blueberries", "Grow apples"])
}

#[test]
fn arrows_go_through_the_tabs_from_the_last_to_the_first() -> Result<()> {
    let fidele = Fidele::open()?;
    fidele.open_tab("Files")?;
    fidele.key("left")?;
    fidele.expect_tab("Docs")?;
    fidele.key("right")?;
    fidele.expect_tab("Files")?;
    fidele.expect_rows(FILES)?;
    fidele.key("right")?;
    fidele.expect_tab("Changes")?;
    fidele.key("right")?;
    fidele.expect_tab("Commits")?;
    fidele.expect_focused("role:tab label:Commits")
}

#[test]
fn a_folder_stays_folded_after_a_restart_in_its_own_tab_only() -> Result<()> {
    let fidele = Fidele::open()?;
    fidele.open_tab("Files")?;
    fidele.click(&item("src"))?;
    fidele.expect_rows(&["src", "tsconfig.json"])?;
    fidele.restart()?;
    fidele.expect_rows(&["src", "tsconfig.json"])?;
    fidele.open_tab("Changes")?;
    fidele.expect_rows(CHANGED)?;
    fidele.click(&item("src"))?;
    fidele.expect_rows(&["src"])?;
    fidele.open_tab("Files")?;
    fidele.click(&item("src"))?;
    fidele.restart()?;
    fidele.expect_rows(FILES)?;
    fidele.open_tab("Changes")?;
    fidele.expect_rows(&["src"])
}

#[test]
fn arrows_enter_and_typing_a_name_work_in_a_tree() -> Result<()> {
    let fidele = Fidele::open()?;
    fidele.open_tab("Files")?;
    fidele.focus_row(&item("src"))?;
    fidele.key("down")?;
    fidele.expect_focused(&item(APPLE))?;
    fidele.key("left")?;
    fidele.expect_focused(&item("src"))?;
    fidele.key("left")?;
    fidele.expect_gone(&item(APPLE))?;
    fidele.key("enter")?;
    fidele.one(&item(APPLE))?;
    fidele.key("left right")?;
    fidele.one(&item(APPLE))?;
    fidele.key("c h e")?;
    fidele.expect_focused(&item(CHERRY))?;
    fidele.key("enter")?;
    fidele.expect_windows(&[CHERRY])?;
    fidele.expect_of(&item(CHERRY), &Some(false), |row| row.focused)
}

#[test]
fn arrows_enter_and_typing_a_subject_work_in_the_list_of_commits() -> Result<()> {
    let fidele = Fidele::open()?;
    fidele.open_tab("Commits")?;
    fidele.row("Grow cherries")?;
    fidele.key("tab down down")?;
    fidele.expect_focused(&label("Plant blueberries"))?;
    fidele.key("g r o w space a")?;
    fidele.expect_focused(&label("Grow apples"))?;
    fidele.key("up enter")?;
    fidele.expect_windows(&["Plant blueberries"])?;
    fidele.expect_chosen(&["Plant blueberries"])
}

#[test]
fn with_two_windows_the_tree_shows_which_file_is_in_front_on_its_folders_row_when_that_is_folded()
-> Result<()> {
    let panels = code_windows(&[(APPLE, LEFT), (BLUEBERRY, RIGHT)]);
    let fidele = Setup::default().layout(json!({ "view": { "tab": "Files" }, "panels": panels })).open()?;
    fidele.expect_front(&[BLUEBERRY])?;
    fidele.key("escape")?;
    fidele.expect_front(&[APPLE])?;
    fidele.click(&item("src"))?;
    fidele.expect_front(&["src"])?;
    fidele.open_tab("Changes")?;
    fidele.expect_front(&[APPLE])?;
    fidele.key("escape")?;
    fidele.expect_windows(&[])?;
    fidele.expect_front(&[])
}

#[test]
fn a_folder_shown_alone_has_the_way_to_it_over_the_tree_and_each_step_leads_there() -> Result<()> {
    let fidele = Setup::default()
        .files(&[(DAY, "export const date = 1;\n"), (WEEK, "export const week = 7;\n")])
        .layout(json!({ "view": { "tab": "Files", "scope": "src/view/day/" } }))
        .open()?;

    expect_folder(&fidele, "src/view/day/")?;
    fidele.expect_rows(&[DAY])?;
    fidele.expect_gone(r#"role:button label:"day""#)?;
    fidele.click(r#"role:button label:"view""#)?;
    expect_folder(&fidele, "src/view/")?;
    fidele.expect_rows(&["src/view/day", DAY, WEEK])?;
    fidele.restart()?;
    expect_folder(&fidele, "src/view/")?;
    fidele.click(r#"role:button label:"All files""#)?;
    fidele.expect_gone(FOLDER)?;
    fidele.one(&item("tsconfig.json"))?;
    fidele.key("cmd-[")?;
    expect_folder(&fidele, "src/view/")?;
    fidele.expect_rows(&["src/view/day", DAY, WEEK])
}

#[test]
fn a_folder_that_isnt_there_leads_back_to_all_files() -> Result<()> {
    let fidele = Fidele::open()?;
    fidele.restart_with(&json!({ "view": { "tab": "Files", "scope": "nowhere/" } }))?;
    expect_folder(&fidele, "nowhere/")?;
    fidele.expect_rows(&[])?;
    fidele.click(r#"role:button label:"All files""#)?;
    fidele.expect_rows(FILES)
}

#[test]
fn the_window_follows_what_is_written_removed_and_committed_on_the_branch() -> Result<()> {
    let fidele = Fidele::open()?;
    fidele.expect_counts(&[(APPLE, "0/2")])?;
    write(&fidele.root, DATE.0, DATE.1)?;
    fidele.expect_counts(&[(DATE.0, "0/1")])?;
    fs::remove_file(fidele.root.join(BANANA))?;
    fidele.expect_counts(&[(BANANA, "0/30")])?;
    fidele.edit(APPLE, |text| format!("{text}export const core = 1;\n"))?;
    fidele.expect_counts(&[(APPLE, "0/3")])?;
    fs::remove_file(fidele.root.join(DATE.0))?;
    fidele.expect_gone(&item(DATE.0))?;
    fidele.open_tab("Commits")?;
    fidele.expect_commits(&[UNCOMMITTED, "Grow cherries", "Plant blueberries", "Grow apples"])?;
    fidele.git(&["add", "."])?;
    fidele.git(&["commit", "-qm", "Eat bananas"])?;
    fidele.expect_of(&label("Eat bananas"), &Some("0/32".to_owned()), |row| row.value.clone())?;
    fidele.expect_commits(&["Eat bananas", "Grow cherries", "Plant blueberries", "Grow apples"])
}

#[test]
fn a_new_file_is_in_the_files_tree_before_git_knows_it() -> Result<()> {
    let fidele = Fidele::open()?;
    fidele.open_tab("Files")?;
    fidele.expect_rows(FILES)?;
    write(&fidele.root, DATE.0, DATE.1)?;
    fidele.expect_counts(&[(DATE.0, "0/1")])
}

#[test]
fn a_removed_file_leaves_the_files_tree_and_stays_out_of_it_after_a_commit() -> Result<()> {
    let fidele = Fidele::open()?;
    fidele.open_tab("Files")?;
    fidele.one(&item(BANANA))?;
    fs::remove_file(fidele.root.join(BANANA))?;
    fidele.expect_gone(&item(BANANA))?;
    fidele.open_tab("Commits")?;
    fidele.git(&["add", "."])?;
    fidele.git(&["commit", "-qm", "Eat bananas"])?;
    fidele.row("Eat bananas")?;
    fidele.open_tab("Files")?;
    let left: Vec<_> = FILES.iter().copied().filter(|path| *path != BANANA).collect();
    fidele.expect_rows(&left)
}

#[test]
fn the_menu_of_a_folder_shows_it_alone_in_the_files_tab() -> Result<()> {
    let fidele = Fidele::open()?;
    let focus = r#"role:menu-item label:"Focus on the folder""#;
    fidele.click_with(&item(APPLE), "right")?;
    fidele.one(r#"role:menu-item label:"Mark as read""#)?;
    fidele.expect_gone(focus)?;
    fidele.key("escape")?;
    fidele.click_with(&item("src"), "right")?;
    fidele.click(focus)?;
    fidele.expect_tab("Files")?;
    fidele.expect_rows(&[APPLE, BANANA, BLUEBERRY, CHERRY])?;
    expect_folder(&fidele, "src/")?;
    fidele.key("cmd-[")?;
    fidele.expect_tab("Changes")?;
    fidele.expect_rows(CHANGED)
}

#[test]
fn a_renamed_folder_and_one_that_is_taken_away_change_the_files_tree() -> Result<()> {
    let fidele = Fidele::open()?;
    let fruit = fidele.root.join("fruit");
    fidele.open_tab("Files")?;
    fidele.one(&item(BANANA))?;
    fs::rename(fidele.root.join("src"), &fruit)?;

    fidele.expect_rows(&[
        "fruit",
        "fruit/apple.ts",
        "fruit/banana.ts",
        "fruit/blueberry.ts",
        "fruit/cherry.ts",
        "tsconfig.json",
    ])?;

    fs::rename(&fruit, fidele.root.with_file_name("fruit"))?;
    fidele.expect_rows(&["tsconfig.json"])
}

fn with_an_ignored_file() -> Result<Fidele> {
    Setup::default()
        .files(&[(".gitignore", "date.ts\n"), DATE])
        .layout(json!({ "view": { "tab": "Files" } }))
        .open()
}

#[test]
fn an_ignored_file_comes_into_the_files_tree_with_the_commit_that_has_it() -> Result<()> {
    let fidele = with_an_ignored_file()?;
    fidele.one(&item(BANANA))?;
    fidele.expect_gone(&item(DATE.0))?;
    fidele.git(&["add", "--force", DATE.0])?;
    fidele.git(&["commit", "-qm", "Plant dates"])?;
    fidele.expect_counts(&[(DATE.0, "0/1")])
}

#[test]
fn an_ignored_file_comes_into_the_files_tree_when_it_isnt_ignored_any_more() -> Result<()> {
    let fidele = with_an_ignored_file()?;
    fidele.one(&item(BANANA))?;
    fidele.expect_gone(&item(DATE.0))?;
    write(&fidele.root, ".gitignore", "")?;
    fidele.expect_counts(&[(DATE.0, "0/1")])
}

#[test]
fn a_branch_that_changed_nothing_has_no_files_and_no_commits() -> Result<()> {
    let fidele = Fidele::open()?;
    fidele.git(&["switch", "-qc", "team/fruit"])?;
    fidele.git(&["checkout", "-q", "."])?;
    fidele.git(&["update-ref", "refs/remotes/origin/master", "HEAD"])?;
    fidele.restart_with(&json!({ "view": { "tab": "Files" } }))?;
    fidele.one(&item(BANANA))?;
    fidele.open_tab("Changes")?;
    fidele.expect_counts(&[("", "0/0")])?;
    fidele.expect_share("0%")?;
    fidele.expect_rows(&[])?;
    fidele.open_tab("Commits")?;
    fidele.expect_commits(&["master"])
}

#[test]
fn the_sidebar_keeps_the_width_it_was_given() -> Result<()> {
    let fidele = Fidele::open()?;
    let width = || anyhow::Ok(fidele.one("id:sidebar")?.bounds.width);
    let chosen = design("sidebar.width");
    expect_so("the sidebar has the design's width", || Ok((width()? - chosen).abs() < 0.5))?;
    fidele.run(&format!("drag {chosen} 500 to 400 500"))?;
    expect_so("the sidebar is wider", || Ok(width()? > 390.0))?;
    let wide = width()?;
    fidele.restart()?;
    expect(&wide, || Ok(fidele.one("id:sidebar")?.bounds.width))
}

#[test]
fn cmd_p_lists_the_files_that_were_in_front_lately_and_escape_gives_the_keyboard_back() -> Result<()> {
    let fidele = Fidele::open()?;
    fidele.open_tab("Files")?;

    for path in [APPLE, BANANA, CHERRY] {
        fidele.click(&item(path))?;
        fidele.expect_front(&[path])?;
    }

    fidele.key("cmd-p")?;
    fidele.expect_options(&[BANANA, APPLE])?;
    fidele.key("escape")?;
    fidele.expect_gone(DIALOG)?;
    fidele.expect_windows(&[APPLE, BANANA, CHERRY])?;
    fidele.key("escape")?;
    fidele.expect_windows(&[APPLE, BANANA])?;
    fidele.restart()?;
    fidele.expect_windows(&[APPLE, BANANA])?;
    fidele.key("cmd-p")?;
    fidele.expect_options(&[CHERRY, APPLE])?;
    fidele.key("down enter")?;
    fidele.expect_windows(&[BANANA, APPLE])
}

#[test]
fn escape_in_cmd_p_takes_back_what_is_typed_first() -> Result<()> {
    let fidele = Fidele::open()?;
    fidele.one(&item(APPLE))?;
    fidele.key("cmd-p")?;
    fidele.type_text("cher")?;
    fidele.expect_options(&[CHERRY])?;
    fidele.key("escape")?;
    fidele.expect_options(&[])?;
    fidele.one(DIALOG)?;
    fidele.key("escape")?;
    fidele.expect_gone(DIALOG)
}

fn with_pieces_of_a_path() -> Result<Fidele> {
    Setup::default()
        .files(&[
            ("garden/pear/core.ts", "export const core = 1;\n"),
            ("garden/pear.ts", "export const pear = 1;\n"),
            ("shed/tool-box.ts", "export const box = 1;\n"),
        ])
        .open()
}

#[test]
fn cmd_p_finds_files_by_pieces_of_the_path_those_named_so_first() -> Result<()> {
    let fidele = with_pieces_of_a_path()?;
    fidele.one(&item(APPLE))?;
    fidele.key("cmd-p")?;
    fidele.type_text("pear")?;
    fidele.expect_options(&["garden/pear.ts", "garden/pear/core.ts"])?;
    fidele.fill("shedbox")?;
    fidele.expect_options(&["shed/tool-box.ts"])?;
    fidele.fill("nosuchthing")?;
    fidele.expect_options(&[])?;
    fidele.one(r#"role:label label:"No such file""#)?;
    Ok(())
}

#[test]
fn alt_with_an_arrow_and_an_asterisk_fold_and_open_several_folders_at_once() -> Result<()> {
    let fidele = with_pieces_of_a_path()?;
    let garden = ["garden", "garden/pear", "garden/pear/core.ts", "garden/pear.ts"];
    let inner = "garden/pear";
    let shed = ["shed", "shed/tool-box.ts"];
    fidele.open_tab("Files")?;
    fidele.focus_row(&item("garden"))?;
    fidele.key("alt-left")?;
    fidele.expect_rows(&and_files(&["garden", "shed", "shed/tool-box.ts"]))?;
    fidele.key("right")?;
    fidele.expect_rows(&and_files(&["garden", inner, "garden/pear.ts", "shed", "shed/tool-box.ts"]))?;
    fidele.key("alt-right")?;
    fidele.expect_rows(&and_files(&[garden.as_slice(), &shed].concat()))?;
    fidele.click(&item("shed"))?;
    fidele.click(&item("src"))?;
    fidele.expect_rows(&[garden.as_slice(), &["shed", "src", "tsconfig.json"]].concat())?;
    fidele.key("*")?;
    fidele.expect_rows(&and_files(&[garden.as_slice(), &shed].concat()))
}

fn folder(index: usize) -> String {
    format!("grove/row{index:02}")
}

fn plant(row: usize, index: usize) -> String {
    format!("{}/tree{index:02}.ts", folder(row))
}

/// More than a thousand files.
fn grove() -> Setup {
    (0..1100).fold(Setup::default(), |setup, index| {
        let (row, place) = (index / 50, index % 50);
        setup.file(&plant(row, place), &format!("export const tree{row}x{place} = 1;\n"))
    })
}

#[test]
fn with_more_than_a_thousand_files_folders_are_folded_at_first_and_only_the_rows_on_screen_are_drawn()
-> Result<()> {
    let fidele = grove().layout(json!({ "view": { "tab": "Files" } })).open()?;
    let count = || anyhow::Ok(fidele.find("role:tree-item")?.len());
    fidele.expect_rows(&["grove", "src", "tsconfig.json"])?;
    fidele.click(&item("grove"))?;
    fidele.click(&item(&folder(1)))?;
    fidele.click(&item(&folder(0)))?;
    fidele.one(&item(&plant(0, 0)))?;
    fidele.expect_gone(&item(&plant(1, 40)))?;
    assert!(count()? < 80);
    fidele.run("scroll 100 400 0 -5000")?;
    fidele.one(&item("tsconfig.json"))?;
    fidele.expect_gone(&item(&plant(0, 0)))?;
    assert!(count()? < 80);
    fidele.restart()?;
    fidele.one(&item(&plant(0, 0)))?;
    Ok(())
}

#[test]
fn with_one_of_more_than_a_thousand_files_open_the_way_to_it_is_open_and_a_bracket_scrolls_to_the_next_one()
-> Result<()> {
    let open = plant(20, 48);
    let panels = code_windows(&[(&open, RIGHT)]);
    let fidele = grove().layout(json!({ "view": { "tab": "Files" }, "panels": panels })).open()?;
    fidele.expect_windows(&[&open])?;
    fidele.expect_of(&item(&folder(20)), &Some(true), |row| row.expanded)?;
    assert_eq!(fidele.one(&item(&folder(2)))?.expanded, Some(false));
    fidele.expect_gone(&item(&open))?;

    for next in [plant(20, 49), plant(21, 0)] {
        fidele.key("]")?;
        fidele.expect_windows(&[&next])?;
        fidele.expect_front(&[&next])?;
    }

    fidele.run("scroll 100 400 0 5000")?;
    fidele.expect_of(&item(&folder(20)), &Some(false), |row| row.expanded)
}

#[test]
fn what_a_tree_adds_up_to_stays_under_it_with_the_slider_beside_it() -> Result<()> {
    let fidele = Fidele::open()?;
    let sidebar = fidele.one("id:sidebar")?.bounds;
    let total = fidele.one(TOTAL)?.bounds;
    assert_eq!(total.bottom(), sidebar.bottom());

    let slider = fidele.one(r#"role:slider label:"At most""#)?.bounds;
    assert!(slider.y > total.y);
    assert!(slider.bottom() < total.bottom());
    Ok(())
}
