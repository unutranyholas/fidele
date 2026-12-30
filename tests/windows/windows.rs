use crate::driver::{Bounds, bounds};
use crate::fidele::{Fidele, Setup, code_windows, design};
use crate::repository::{APPLE, BANANA, BLUEBERRY, CHERRY};
use anyhow::Result;
use serde_json::json;

const HERE: Bounds = bounds(300.0, 100.0, 500.0, 400.0);
const LOWER: Bounds = bounds(500.0, 180.0, 500.0, 400.0);

fn whole(length: f64, cell: f64) -> f64 {
    (length / cell).round() * cell
}

fn tree() -> Result<Fidele> {
    Setup::default().layout(json!({ "view": { "tab": "Files" } })).open()
}

fn one_window() -> Result<Fidele> {
    let layout = json!({ "view": { "tab": "Files" }, "panels": code_windows(&[(BANANA, HERE)]) });
    Setup::default().layout(layout).open()
}

#[test]
fn a_row_of_the_tree_opens_a_window_and_a_second_click_brings_it_to_the_front() -> Result<()> {
    let fidele = tree()?;
    fidele.click_row("apple.ts")?;
    fidele.expect_windows(&[APPLE])?;
    fidele.click_row("cherry.ts")?;
    fidele.expect_windows(&[APPLE, CHERRY])?;
    fidele.click_row("apple.ts")?;
    fidele.expect_windows(&[CHERRY, APPLE])?;
    fidele.key("escape")?;
    fidele.expect_windows(&[CHERRY])
}

#[test]
fn back_forward_and_another_start_restore_the_windows() -> Result<()> {
    let fidele = tree()?;
    fidele.click_row("apple.ts")?;
    fidele.expect_windows(&[APPLE])?;
    fidele.click_row("cherry.ts")?;
    fidele.expect_windows(&[APPLE, CHERRY])?;
    fidele.key("cmd-[")?;
    fidele.expect_windows(&[APPLE])?;
    fidele.key("cmd-]")?;
    fidele.expect_windows(&[APPLE, CHERRY])?;
    let frame = fidele.window(CHERRY)?.bounds;
    fidele.restart()?;
    fidele.expect_windows(&[APPLE, CHERRY])?;
    fidele.expect_frame(CHERRY, frame)
}

#[test]
fn escape_closes_the_front_window_and_then_the_one_under_it() -> Result<()> {
    let windows = code_windows(&[(APPLE, HERE), (CHERRY, LOWER)]);
    let fidele = Setup::default().layout(json!({ "panels": windows })).open()?;
    fidele.expect_windows(&[APPLE, CHERRY])?;
    fidele.key("escape")?;
    fidele.expect_windows(&[APPLE])?;
    fidele.key("escape")?;
    fidele.expect_windows(&[])
}

#[test]
fn brackets_go_through_the_files_in_a_windows_place_and_stop_at_the_ends() -> Result<()> {
    let fidele = one_window()?;
    fidele.expect_windows(&[BANANA])?;
    fidele.row("banana.ts")?;
    fidele.key("]")?;
    fidele.expect_windows(&[BLUEBERRY])?;
    fidele.expect_frame(BLUEBERRY, HERE)?;
    fidele.key("х")?;
    fidele.expect_windows(&[BANANA])?;
    fidele.key("[")?;
    fidele.expect_windows(&[APPLE])?;
    fidele.key("[")?;
    fidele.key("ъ")?;
    fidele.expect_windows(&[BANANA])
}

#[test]
fn a_windows_title_moves_it_and_escape_in_the_middle_puts_it_back() -> Result<()> {
    let fidele = one_window()?;
    fidele.expect_windows(&[BANANA])?;
    fidele.run("drag 400 115 to 460 175")?;
    let moved = Bounds { x: 360.0, y: 160.0, ..HERE };
    fidele.expect_frame(BANANA, moved)?;
    fidele.run("down 460 175")?;
    fidele.run("move 520 235")?;
    fidele.expect_frame(BANANA, Bounds { x: 420.0, y: 220.0, ..moved })?;
    fidele.key("escape")?;
    fidele.run("up 520 235")?;
    fidele.expect_frame(BANANA, moved)?;
    fidele.expect_windows(&[BANANA])
}

#[test]
fn the_button_that_closes_a_window_is_as_far_from_its_top_as_from_its_side() -> Result<()> {
    let fidele = one_window()?;
    let window = fidele.window(BANANA)?.bounds;
    let close = fidele.one(&format!(r#"role:button label:"Close {BANANA}""#))?.bounds;
    let side = design("title.button");
    let around = (design("title.height") - side) / 2.0;
    let [x, y] = [window.right() - side - around, window.y + around];
    assert_eq!(close, bounds(x, y, side, side));
    Ok(())
}

#[test]
fn each_edge_and_corner_moves_only_its_own_sides_by_whole_cells_of_the_grid() -> Result<()> {
    let fidele = one_window()?;

    let drag =
        |x: f64, y: f64, dx: f64, dy: f64| fidele.run(&format!("drag {x} {y} to {} {}", x + dx, y + dy));

    let [across, down] = [2.0 * design("grid.cell"), design("grid.cell")];
    let [narrowest, lowest] = [design("window.narrowest"), design("window.lowest")];

    fidele.expect_windows(&[BANANA])?;
    drag(800.0, 500.0, 50.0, 30.0)?;
    let first = Bounds { width: whole(550.0, across), height: whole(430.0, down), ..HERE };
    fidele.expect_frame(BANANA, first)?;

    drag(300.0, 300.0, -20.0, 40.0)?;
    let width = whole(first.width + 20.0, across);
    let second = Bounds { x: 300.0 + first.width - width, width, ..first };
    fidele.expect_frame(BANANA, second)?;

    drag(500.0, 100.0, 40.0, 10.0)?;
    let height = whole(first.height - 10.0, down);
    let third = Bounds { y: 100.0 + first.height - height, height, ..second };
    fidele.expect_frame(BANANA, third)?;

    drag(third.x, third.y, 700.0, 600.0)?;
    let [x, y] = [third.x + width - narrowest, third.y + height - lowest];
    fidele.expect_frame(BANANA, bounds(x, y, narrowest, lowest))
}

#[test]
fn a_long_file_is_where_it_was_scrolled_to_at_the_next_start() -> Result<()> {
    let fidele = Setup::default().layout(json!({ "panels": code_windows(&[(CHERRY, HERE)]) })).open()?;
    fidele.line(CHERRY, 1)?;
    fidele.run(&format!("scroll 500 300 0 {}", -100.0 * design("code.line")))?;
    fidele.line(CHERRY, 105)?;
    fidele.restart()?;
    fidele.line(CHERRY, 105)?;
    assert!(fidele.find(r#"role:row label:"Line 1""#)?.is_empty());
    Ok(())
}
