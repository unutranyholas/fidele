use crate::driver::bounds;
use crate::fidele::{Fidele, SESSION, Setup, THREAD, code_windows, expect, expect_so, within};
use crate::repository::{APPLE, BANANA};
use anyhow::{Context as _, Result, ensure};
use regex::Regex;
use serde_json::{Value, json};
use std::cell::RefCell;
use std::fs;
use std::io::{Read as _, Write as _};
use std::process::{Child, Command, Stdio};
use std::time::Duration;

const TELL: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/plugin/hooks/tell.sh");
const NOBODY: &str = "Sent. Claude isn’t listening now and will see it later.";
const HAS_IT: &str = "Claude · Has your comment";

fn layout(path: &str) -> Value {
    let windows = code_windows(&[(path, bounds(300.0, 40.0, 500.0, 500.0))]);
    json!({ "view": { "tab": "Files" }, "panels": windows })
}

fn open() -> Result<Fidele> {
    Setup::default().layout(layout(APPLE)).open()
}

/// A command that is still running, killed if the test ends before it does.
struct Running(RefCell<Child>);

impl Drop for Running {
    fn drop(&mut self) {
        let child = self.0.get_mut();

        if let Err(error) = child.kill().and_then(|()| child.wait()) {
            eprintln!("{error}");
        }
    }
}

/// An agent's session listens for comments; gives what it was told of them.
fn listen(fidele: &Fidele) -> Result<String> {
    let mut command = fidele.command(&["comments", "--wait"])?;
    let running = Running(RefCell::new(command.stdout(Stdio::piped()).stderr(Stdio::null()).spawn()?));

    within(Duration::from_secs(30), &true, || Ok(running.0.borrow_mut().try_wait()?.is_some()))
        .context("comments --wait ends")?;

    let mut told = String::new();
    running.0.borrow_mut().stdout.take().context("its output is piped")?.read_to_string(&mut told)?;
    Ok(told)
}

/// The agent's hooks tell what its session does.
fn hook(fidele: &Fidele, name: &str, mut more: Value) -> Result<()> {
    let told = more.as_object_mut().context("it is an object")?;
    told.insert("session_id".to_owned(), json!(SESSION));
    told.insert("hook_event_name".to_owned(), json!(name));

    let mut command = Command::new(TELL);
    command.env("CLAUDE_PROJECT_DIR", &fidele.root).stdin(Stdio::piped()).stdout(Stdio::piped());
    let mut child = command.spawn()?;
    child.stdin.take().context("its input is piped")?.write_all(more.to_string().as_bytes())?;
    ensure!(child.wait_with_output()?.status.success(), "the hook {name} failed");
    Ok(())
}

fn edit() -> Value {
    json!({ "tool_name": "Edit", "tool_input": { "file_path": format!("/repo/{APPLE}") } })
}

/// Comments on a line of the open apples, and gives the thread's id.
fn comment(fidele: &Fidele, line: usize, text: &str) -> Result<String> {
    fidele.click_beside_line(APPLE, line)?;
    fidele.window(&format!("New comment on line {line}"))?;
    fidele.type_text(text)?;
    fidele.key("cmd-enter")?;
    fidele.expect_message(text)?;

    let heading = Regex::new(&format!(r"# (\S+) \[open\] {}:{line}-", regex::escape(APPLE)))?;
    let listed = fidele.cli(&["comments"])?;
    let id = heading.captures(&listed).and_then(|found| found.get(1));
    Ok(id.context("the comment is listed")?.as_str().to_owned())
}

fn status(fidele: &Fidele) -> Result<Option<String>> {
    Ok(fidele.find("role:status")?.first().map(|status| status.label().to_owned()))
}

fn expect_status(fidele: &Fidele, text: &str) -> Result<()> {
    expect(&Some(text.to_owned()), || status(fidele))
}

fn expect_no_status(fidele: &Fidele) -> Result<()> {
    expect(&None, || status(fidele))
}

/// The server gives an agent five seconds before it calls it quiet.
fn expect_status_later(fidele: &Fidele, text: &str) -> Result<()> {
    within(Duration::from_secs(9), &Some(text.to_owned()), || status(fidele))
}

#[test]
fn a_comment_says_who_has_it_and_what_they_do_about_it_until_the_answer() -> Result<()> {
    let fidele = open()?;
    let id = comment(&fidele, 5, "why five?")?;
    expect_status(&fidele, NOBODY)?;
    let told = listen(&fidele)?;
    let expected = Regex::new(r"^\n# \S+ \[open\] src/apple\.ts:5-5\n- .*: why five\?\n$")?;
    assert!(expected.is_match(&told), "{told:?}");
    expect_status(&fidele, HAS_IT)?;
    hook(&fidele, "PreToolUse", edit())?;
    expect_status(&fidele, "Claude · Editing apple.ts")?;
    hook(&fidele, "PermissionRequest", edit())?;
    expect_status(&fidele, "Claude · Needs your permission in the terminal")?;
    hook(&fidele, "PostToolUse", edit())?;
    expect_status(&fidele, "Claude · Editing apple.ts")?;
    fidele.cli(&["reply", &id, "because of four"])?;
    fidele.expect_message("because of four")?;
    expect_no_status(&fidele)
}

#[test]
fn words_an_agent_that_listens_has_not_taken_yet_are_sent_until_it_stops_listening() -> Result<()> {
    let fidele = open()?;
    comment(&fidele, 5, "why five?")?;
    listen(&fidele)?;
    expect_status(&fidele, HAS_IT)?;
    fidele.click("role:multiline-text-input")?;
    fidele.type_text("but why?")?;
    fidele.click(r#"role:button label:"Reply""#)?;
    expect_status(&fidele, "Sent")?;
    expect_status_later(&fidele, NOBODY)
}

#[test]
fn an_agent_that_has_two_comments_and_stops_has_dropped_them() -> Result<()> {
    let fidele = open()?;
    comment(&fidele, 5, "why five?")?;
    fidele.key("escape")?;
    fidele.expect_windows(&[APPLE])?;
    comment(&fidele, 9, "why nine?")?;
    listen(&fidele)?;
    expect_status(&fidele, "Claude · Has your comment (2 comments)")?;
    hook(&fidele, "Stop", json!({}))?;
    hook(&fidele, "Stop", json!({ "stop_hook_active": true }))?;
    expect_status_later(&fidele, "Claude stopped without an answer")
}

#[test]
fn a_thread_is_resolved_and_opened_again_from_either_side() -> Result<()> {
    let fidele = open()?;
    let id = comment(&fidele, 5, "why five?")?;
    let reopen = r#"role:button label:"Reopen""#;
    fidele.cli(&["resolve", &id])?;
    fidele.one(reopen)?;
    expect_no_status(&fidele)?;
    fidele.cli(&["reopen", &id])?;
    fidele.click(r#"role:button label:"Resolve""#)?;
    fidele.one(reopen)?;
    fidele.cli(&["reply", &id, "done"])?;
    fidele.expect_message("done")?;
    fidele.one(reopen)?;
    fidele.click("role:multiline-text-input")?;
    fidele.type_text("not yet")?;
    fidele.key("cmd-enter")?;
    fidele.one(r#"role:button label:"Resolve""#)?;
    fidele.expect_of("role:multiline-text-input", &String::new(), |field| field.value().to_owned())?;
    let listed = fidele.cli(&["comments"])?;
    assert!(Regex::new(r"why five\?\n.*done\n.*not yet")?.is_match(&listed), "{listed:?}");
    Ok(())
}

#[test]
fn a_thread_goes_where_the_agent_moves_it() -> Result<()> {
    let fidele = open()?;
    let id = comment(&fidele, 5, "why five?")?;
    fs::write(fidele.root.join(APPLE), "// one\n")?;
    expect_so("its code is gone", || Ok(fidele.cli(&["comments"])?.contains("(code gone)")))?;
    fidele.cli(&["move", &id, &format!("{BANANA}:7-8")])?;
    fidele.restart_with(&layout(BANANA))?;
    fidele.one(r#"label:"Comment on line 7""#)?;
    fidele.click_beside_line(BANANA, 7)?;
    fidele.expect_windows(&[BANANA, THREAD])?;
    fidele.expect_message("why five?")
}
