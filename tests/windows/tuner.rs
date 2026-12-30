use crate::driver::{Bounds, bounds};
use crate::fidele::{Fidele, Setup, code_windows, design, expect, expect_so};
use crate::lines::{LINKED, OVEN};
use crate::repository::CHERRY;
use anyhow::{Context as _, Result};
use serde_json::json;
use std::fs;

const CODE_LINE: &str = r#"role:slider label:"Code line""#;
const FRAME: Bounds = bounds(300.0, 40.0, 600.0, 400.0);

fn open_tuner(fidele: &Fidele) -> Result<()> {
    fidele.key("cmd-,")?;
    expect_so("the tuner is open", || Ok(fidele.run(r#"target "Colours and Sizes""#).is_ok()))
}

/// Where an element is from the top of the panel, shown or not.
fn place_of(fidele: &Fidele, selector: &str) -> Result<f64> {
    Ok(fidele.find(selector)?.first().map_or(0.0, |found| found.bounds.y))
}

fn scroll_to(fidele: &Fidele, place: f64) -> Result<()> {
    fidele.run(&format!("scroll 200 400 0 {}", 400.0 - place))
}

/// Three quarters of its way: 27 pixels. It is further down than the panel is high.
fn raise_rows(fidele: &Fidele) -> Result<()> {
    scroll_to(fidele, place_of(fidele, CODE_LINE)?)?;
    let Bounds { x, y, width, height } = fidele.one(CODE_LINE)?.bounds;
    fidele.run(&format!("click {} {}", x + width * 0.75, y + height / 2.0))
}

fn written(fidele: &Fidele) -> Result<String> {
    Ok(fs::read_to_string(fidele.themes().join("design.json"))?)
}

fn expect_written(fidele: &Fidele, part: &str) -> Result<()> {
    expect_so(&format!("the design has {part}"), || Ok(written(fidele)?.contains(part)))
}

fn added(step: u8) -> String {
    format!(r#"role:button label:"Added lines {step}""#)
}

#[test]
fn a_hue_and_a_step_that_were_tried_are_there_at_the_next_start_until_they_are_reset() -> Result<()> {
    let fidele = Fidele::open()?;
    let place = || anyhow::Ok(fidele.one(r#"role:group label:"Unread""#)?.value);
    let expect_chosen = |step| fidele.expect_of(&added(step), &Some(true), |button| button.selected);

    open_tuner(&fidele)?;
    let own = place()?;
    // Its middle.
    let tried = Some(format!("180° {:.0}%", design("tints.Unread.intensity") * 100.0));
    fidele.click(r#"role:slider label:"Unread hue""#)?;
    expect(&tried, place)?;
    fidele.click(&added(5))?;
    expect_chosen(5)?;
    assert_eq!(fidele.one(&added(3))?.selected, Some(false));

    fidele.restart()?;
    open_tuner(&fidele)?;
    expect(&tried, place)?;
    expect_chosen(5)?;

    fidele.click(r#"role:button label:"Reset Unread hue""#)?;
    fidele.click(r#"role:button label:"Reset Added lines""#)?;
    expect(&own, place)?;
    expect_chosen(3)
}

#[test]
fn a_size_that_was_tried_is_saved_in_the_designs_file_which_stays_as_it_was_otherwise() -> Result<()> {
    let fidele = Fidele::open()?;
    let before = written(&fidele)?;
    open_tuner(&fidele)?;
    raise_rows(&fidele)?;
    let line = |height: f64| format!("\"line\": {height},\n    \"edge\"");
    let raised = before.replacen(&line(design("code.line")), &line(27.0), 1);
    expect(&raised, || written(&fidele))?;
    fidele.click(r#"role:button label:"Reset Code line""#)?;
    expect(&before, || written(&fidele))
}

#[test]
fn a_font_and_its_axis_that_were_tried_are_there_at_the_next_start_until_they_are_reset() -> Result<()> {
    let fidele = Fidele::open()?;
    let before = written(&fidele)?;
    let picker = r#"label:"Interface font""#;
    // Comes with macOS, and is variable.
    let font = "Skia";
    let field = r#"role:spin_button label:"Interface weight""#;

    open_tuner(&fidele)?;
    let place = place_of(&fidele, picker)?;
    scroll_to(&fidele, place)?;
    fidele.click(picker)?;
    fidele.type_text(font)?;
    fidele.click(&format!(r#"role:list-item label:"{font}""#))?;
    expect_written(&fidele, &format!(r#""interface": {{ "family": "{font}", "axes": {{}} }}"#))?;
    fidele.click(field)?;
    fidele.key("cmd-a")?;
    fidele.type_text("2.5")?;
    fidele.key("enter")?;
    expect_written(&fidele, &format!(r#""family": "{font}", "axes": {{ "wght": 2.5 }} }}"#))?;

    fidele.restart()?;
    open_tuner(&fidele)?;
    // It is there only for an axis that was moved.
    expect(&1, || Ok(fidele.find(r#"role:button label:"Reset Interface weight""#)?.len()))?;
    scroll_to(&fidele, place)?;
    fidele.click(r#"role:button label:"Reset Interface font""#)?;
    expect(&before, || written(&fidele))
}

#[test]
fn a_number_is_typed_and_stepped_and_what_isnt_one_is_put_back() -> Result<()> {
    let fidele = Fidele::open()?;
    let field = r#"role:spin_button label:"Text interface line""#;

    let interface_line = || {
        let file = written(&fidele)?;
        let (_, rest) = file.split_once(r#""interfaceLine": "#).context("no interfaceLine")?;
        let number: String = rest.chars().take_while(|c| c.is_ascii_digit() || *c == '.').collect();
        anyhow::Ok(number.parse::<f64>()?)
    };

    let enter = |text: &str| {
        fidele.click(field)?;
        fidele.fill(text)?;
        fidele.key("enter")
    };

    open_tuner(&fidele)?;
    scroll_to(&fidele, place_of(&fidele, field)?)?;

    enter("18")?;
    expect(&18.0, interface_line)?;
    fidele.key("up")?;
    expect(&19.0, interface_line)?;
    enter("400")?;
    expect(&32.0, interface_line)?;
    enter(".")?;
    fidele.key("down")?;
    expect(&31.0, interface_line)
}

fn linked() -> Result<Fidele> {
    let panels = code_windows(&[(CHERRY, FRAME)]);
    Setup::default().files(LINKED).layout(json!({ "panels": panels })).open()
}

fn top(fidele: &Fidele, line: usize) -> Result<f64> {
    Ok(fidele.line(CHERRY, line)?.bounds.y)
}

#[test]
fn a_higher_line_of_code_makes_the_rows_higher_and_the_first_one_stays_in_its_place() -> Result<()> {
    let fidele = linked()?;
    let first = fidele.line(CHERRY, 1)?.bounds;
    fidele.run(&format!("scroll {} {} 0 {}", first.x + 200.0, first.y + 100.0, -(first.height * 40.0)))?;
    let before = top(&fidele, 41)?;

    open_tuner(&fidele)?;
    raise_rows(&fidele)?;
    fidele.run("target repository")?;
    expect(&27.0, || Ok(fidele.line(CHERRY, 41)?.bounds.height))?;

    assert_eq!(top(&fidele, 41)?, before);
    assert_eq!(top(&fidele, 42)?, before + 27.0);
    Ok(())
}

#[test]
fn a_higher_line_of_code_leaves_a_diff_at_its_top() -> Result<()> {
    let fidele = linked()?;
    let subject = "Grow cherries";
    fidele.open_commits(subject, subject, FRAME)?;
    let heading = || anyhow::Ok(fidele.one("role:heading")?.bounds.y);
    let before = heading()?;

    open_tuner(&fidele)?;
    raise_rows(&fidele)?;
    fidele.run("target repository")?;
    expect(&27.0, || Ok(fidele.line(subject, 198)?.bounds.height))?;

    assert_eq!(heading()?, before);
    Ok(())
}

#[test]
fn a_higher_line_of_code_makes_the_window_of_a_change_as_high_as_its_rows_are_now() -> Result<()> {
    let fidele = linked()?;
    fidele.edit(OVEN, |text| text.replacen("bake(10)", "bake(12)\n    + 1\n    + 2", 1))?;
    open_tuner(&fidele)?;
    raise_rows(&fidele)?;
    fidele.run("target repository")?;
    fidele.open_tab("Changes")?;
    fidele.click_row("oven.ts")?;

    let under = || Ok(fidele.window(OVEN)?.bounds.bottom() - fidele.line(OVEN, 9)?.bounds.bottom());

    // The row of the lines left out after it and the margin, up to a whole cell of the grid.
    expect(&(27.0 + design("code.padding") + design("scrollbar.inset")), under)?;
    assert_eq!(fidele.find("role:heading")?.len(), 0);
    Ok(())
}
