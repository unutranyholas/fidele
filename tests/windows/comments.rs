use crate::driver::bounds;
use crate::fidele::{Fidele, Setup, THREAD, code_windows};
use crate::repository::APPLE;
use anyhow::Result;
use serde_json::json;

const FIELD: &str = "role:multiline-text-input";

fn draft_on(line: usize) -> String {
    format!("New comment on line {line}")
}

fn open() -> Result<Fidele> {
    let windows = code_windows(&[(APPLE, bounds(300.0, 40.0, 500.0, 500.0))]);
    Setup::default().layout(json!({ "view": { "tab": "Files" }, "panels": windows })).open()
}

fn click_line(fidele: &Fidele, line: usize) -> Result<()> {
    fidele.click_beside_line(APPLE, line)
}

fn comment(fidele: &Fidele, line: usize, text: &str) -> Result<()> {
    click_line(fidele, line)?;
    fidele.window(&draft_on(line))?;
    fidele.type_text(text)?;
    fidele.key("cmd-enter")?;
    fidele.expect_message(text)
}

fn expect_typed(fidele: &Fidele, text: &str) -> Result<()> {
    fidele.expect_of(FIELD, &text.to_owned(), |field| field.value().to_owned())
}

#[test]
fn a_click_on_a_line_starts_a_comment_and_another_line_takes_its_place() -> Result<()> {
    let fidele = open()?;
    click_line(&fidele, 5)?;
    fidele.expect_windows(&[APPLE, &draft_on(5)])?;
    assert!(fidele.one(FIELD)?.is_focused());
    click_line(&fidele, 8)?;
    fidele.expect_windows(&[APPLE, &draft_on(8)])?;
    fidele.key("escape")?;
    fidele.expect_windows(&[APPLE])
}

#[test]
fn neither_escape_nor_a_bracket_takes_away_a_comment_that_isnt_sent() -> Result<()> {
    let fidele = open()?;
    click_line(&fidele, 5)?;
    fidele.expect_windows(&[APPLE, &draft_on(5)])?;
    fidele.type_text("why ]5?")?;
    fidele.key("escape")?;
    fidele.expect_windows(&[APPLE, &draft_on(5)])?;
    fidele.run("click 400 55")?;
    fidele.expect_windows(&[&draft_on(5), APPLE])?;
    fidele.key("]")?;
    fidele.expect_windows(&[APPLE, &draft_on(5)])?;
    assert!(fidele.one(FIELD)?.is_focused());
    expect_typed(&fidele, "why ]5?")
}

#[test]
fn a_sent_comment_becomes_a_thread_in_the_drafts_place_and_agents_see_it() -> Result<()> {
    let fidele = open()?;
    click_line(&fidele, 5)?;
    let draft = fidele.window(&draft_on(5))?.bounds;
    fidele.type_text("why five?")?;
    fidele.click(r#"role:button label:"Comment""#)?;
    fidele.expect_windows(&[APPLE, THREAD])?;
    let thread = fidele.window(THREAD)?.bounds;
    assert_eq!([thread.x, thread.y, thread.width], [draft.x, draft.y, draft.width]);
    assert!(fidele.cli(&["comments"])?.contains("why five?"));
    fidele.key("escape")?;
    fidele.expect_windows(&[APPLE])
}

#[test]
fn a_click_on_a_line_with_a_thread_opens_that_thread_once() -> Result<()> {
    let fidele = open()?;
    comment(&fidele, 5, "why five?")?;
    fidele.restart()?;
    fidele.expect_message("why five?")?;
    fidele.click(&format!(r#"label:"Close {THREAD}""#))?;
    fidele.expect_windows(&[APPLE])?;
    click_line(&fidele, 5)?;
    fidele.expect_windows(&[APPLE, THREAD])?;
    fidele.expect_message("why five?")?;
    click_line(&fidele, 5)?;
    fidele.expect_windows(&[APPLE, THREAD])
}

#[test]
fn a_second_click_on_the_same_line_opens_its_comment_again_with_what_is_typed() -> Result<()> {
    let fidele = open()?;
    click_line(&fidele, 5)?;
    fidele.expect_windows(&[APPLE, &draft_on(5)])?;
    fidele.key("escape")?;
    fidele.expect_windows(&[APPLE])?;
    click_line(&fidele, 5)?;
    fidele.expect_windows(&[APPLE, &draft_on(5)])?;
    fidele.type_text("why five?")?;
    click_line(&fidele, 5)?;
    fidele.expect_windows(&[APPLE, &draft_on(5)])?;
    expect_typed(&fidele, "why five?")
}

#[test]
fn notes_are_there_at_the_next_start_and_close_with_their_window() -> Result<()> {
    let fidele = open()?;
    comment(&fidele, 5, "why five?")?;
    click_line(&fidele, 12)?;
    fidele.expect_windows(&[THREAD, APPLE, &draft_on(12)])?;
    fidele.restart()?;
    fidele.expect_windows(&[THREAD, APPLE, &draft_on(12)])?;
    fidele.click(&format!(r#"label:"Close {APPLE}""#))?;
    fidele.expect_windows(&[])
}
