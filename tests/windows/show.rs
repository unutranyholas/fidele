use crate::driver::bounds;
use crate::fidele::{Fidele, Setup, THREAD, code_windows, expect, expect_so};
use crate::repository::{APPLE, BANANA, BLUEBERRY, CHERRY, commit_to, write_repository};
use crate::sidebar::{UNCOMMITTED, item};
use anyhow::{Context as _, Result, ensure};
use serde_json::{Value, json};
use std::fs;
use std::io::Write as _;
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

const FIG: &str = "src/fig.ts";
const OVEN: &str = "src/oven.ts";
const SHOP: &str = "web/shop.tsx";
const OTHER: &str = "team/ovens";
const FIELD: &str = "role:multiline-text-input";
const LONG: &str = ".reading/docs/01-long.md";

fn setup() -> Setup {
    Setup::default().files(&[
        (OVEN, "export const oven = 10;\n"),
        (SHOP, "const Shelf = () => <i />;\n\nexport const Shop = () => <Shelf />;\n"),
        ("web/tsconfig.json", "{\"compilerOptions\": {\"jsx\": \"preserve\", \"types\": []}}\n"),
    ])
}

fn open() -> Result<Fidele> {
    setup().open()
}

fn text(words: &str) -> String {
    format!(r#"role:paragraph label:"{words}""#)
}

fn close(window: &str) -> String {
    format!(r#"label:"Close {window}""#)
}

fn write_doc(root: &Path, path: &str, words: &str) -> Result<()> {
    fs::create_dir_all(root.join(".reading/docs"))?;
    Ok(fs::write(root.join(path), words)?)
}

fn paragraphs() -> String {
    (1..=60).map(|at| format!("Paragraph {at}\n")).collect::<Vec<_>>().join("\n")
}

/// Waits until a paragraph is the first one of the doc on screen.
fn expect_at_top(fidele: &Fidele, words: &str) -> Result<()> {
    expect_so(&format!("{words} is at the top"), || {
        let y = fidele.one(&text(words))?.bounds.y;
        Ok(y > 32.0 && y < 70.0)
    })
}

/// Waits until a command failed with these words alone.
fn expect_refused(fidele: &Fidele, args: &[&str], stderr: &str) -> Result<()> {
    let Output { status, stdout, stderr: said } = fidele.command(args)?.output()?;
    let found = (status.code(), String::from_utf8(stdout)?, String::from_utf8(said)?);
    assert_eq!(found, (Some(1), String::new(), format!("{stderr}\n")), "{args:?}");
    Ok(())
}

fn prepare(fidele: &Fidele) -> Result<()> {
    let files = [(OVEN, "export const oven = 12;\n"), (FIG, "export const fig = 1;\n")];
    commit_to(&fidele.root, OTHER, "Bake longer", &files)
}

fn state(fidele: &Fidele) -> Result<Vec<String>> {
    let asked: [&[&str]; 3] = [&["status", "--porcelain"], &["reflog"], &["branch", "--show-current"]];
    asked.into_iter().map(|args| fidele.git(args)).collect()
}

#[test]
fn lines_of_a_file_are_shown_in_a_window_of_their_own() -> Result<()> {
    let fidele = open()?;
    assert_eq!(fidele.cli(&["show", &format!("{CHERRY}:150-152")])?, format!("Shown: {CHERRY}:150-152\n"));
    fidele.expect_windows(&[CHERRY])?;
    fidele.line(CHERRY, 150)?;
    Ok(())
}

#[test]
fn what_an_agent_shows_while_a_comment_is_typed_doesnt_take_the_keyboard() -> Result<()> {
    let windows = code_windows(&[(APPLE, bounds(300.0, 40.0, 500.0, 500.0))]);
    let fidele = setup().layout(json!({ "view": { "tab": "Files" }, "panels": windows })).open()?;
    prepare(&fidele)?;
    fidele.click_beside_line(APPLE, 5)?;
    fidele.window("New comment on line 5")?;
    fidele.type_text("why")?;
    write_doc(&fidele.root, ".reading/docs/01-first.md", "First text\n")?;
    let cherries = fidele.git(&["log", "--format=%h", "-1"])?;

    let shown: [&[&str]; 5] = [
        &[BANANA],
        &["--commit", &cherries],
        &["--branch", OTHER, FIG],
        &["--branch", OTHER],
        &[".reading/docs/01-first.md"],
    ];

    for args in shown {
        fidele.cli(&[&["show"], args].concat())?;
    }

    fidele.window("Grow cherries")?;
    fidele.window(&format!("{FIG} {OTHER}"))?;
    fidele.one(&format!(r#"role:button label:"Branch {OTHER}""#))?;
    fidele.one(&text("First text"))?;
    fidele.type_text(" five?")?;
    let fields = fidele.find(FIELD)?;
    let field = fields.first().context("the field is there")?;
    assert_eq!(field.value(), "why five?");
    assert!(field.is_focused());
    Ok(())
}

#[test]
fn commits_are_shown_by_short_hashes_one_or_a_run_and_once() -> Result<()> {
    let fidele = open()?;
    let log = fidele.git(&["log", "--format=%h"])?;
    let mut hashes = log.lines();
    let cherries = hashes.next().context("a commit")?;
    let apples = hashes.nth(1).context("a third commit")?;
    assert!(fidele.cli(&["show", "--commit", cherries])?.contains("Grow cherries\n"));
    fidele.expect_windows(&["Grow cherries"])?;
    let run = fidele.cli(&["show", "--commit", &format!("{apples}-{cherries}")])?;
    assert!(run.starts_with("Shown: 3 commits, "), "{run:?}");
    fidele.expect_windows(&["Grow cherries", "3 commits"])?;
    fidele.cli(&["show", "--commit", cherries])?;
    fidele.expect_windows(&["3 commits", "Grow cherries"])
}

#[test]
fn a_branch_is_shown_in_the_sidebar_and_the_repository_stays_as_it_is() -> Result<()> {
    let fidele = open()?;
    prepare(&fidele)?;
    let before = state(&fidele)?;
    let mine = fidele.git(&["branch", "--show-current"])?;
    fidele.open_tab("Files")?;
    let shown = fidele.cli(&["show", "--branch", OTHER])?;
    assert_eq!(shown, format!("Shown: branch {OTHER} in the sidebar\n"));
    fidele.one(&format!(r#"role:button label:"Branch {OTHER}""#))?;
    fidele.expect_rows(&["src", FIG, OVEN])?;
    fidele.cli(&["show", "--branch", &mine])?;
    fidele.one(&format!(r#"role:button label:"Branch {mine}""#))?;
    fidele.expect_gone(&item(FIG))?;
    fidele.one(&item(APPLE))?;
    assert_eq!(state(&fidele)?, before);
    Ok(())
}

#[test]
fn what_a_branch_did_to_a_file_is_shown_as_its_tab_shows_it() -> Result<()> {
    let fidele = open()?;
    prepare(&fidele)?;
    let mine = fidele.git(&["branch", "--show-current"])?;
    let shown = fidele.cli(&["show", "--branch", OTHER, OVEN])?;
    assert_eq!(shown, format!("Shown: the change to {OVEN} in {OTHER}\n"));
    let theirs = format!("{OVEN} {OTHER}");
    fidele.expect_windows(&[&theirs])?;
    fidele.cli(&["show", "--branch", &mine, BLUEBERRY])?;
    fidele.expect_windows(&[&theirs, BLUEBERRY])
}

#[test]
fn a_doc_is_shown_in_the_middle_also_one_that_was_just_written() -> Result<()> {
    let fidele = open()?;
    let [first, second] = [".reading/docs/01-first.md", ".reading/docs/02-second.md"];
    write_doc(&fidele.root, first, "First text\n")?;
    fidele.one(&text("First text"))?;
    write_doc(&fidele.root, second, "Second text\n")?;
    assert_eq!(fidele.cli(&["show", second])?, "Shown: the doc 02-second\n");
    fidele.one(&text("Second text"))?;
    fidele.cli(&["show", first])?;
    fidele.one(&text("First text"))?;
    fidele.expect_windows(&[])
}

#[test]
fn a_doc_is_scrolled_to_a_line_also_under_a_diagram_that_is_still_being_drawn() -> Result<()> {
    let fidele = open()?;
    let doc = format!("```mermaid\nflowchart TD\n  a --> b --> c --> d --> e\n```\n\n{}", paragraphs());
    write_doc(&fidele.root, LONG, &doc)?;
    let line = doc.lines().position(|line| line == "Paragraph 30").context("the line is there")? + 1;
    let shown = fidele.cli(&["show", &format!("{LONG}:{line}")])?;
    assert_eq!(shown, format!("Shown: the doc 01-long:{line}-{line}\n"));
    expect_at_top(&fidele, "Paragraph 30")?;
    fidele.run("scroll 700 400 0 300")?;
    expect_so("the doc is scrolled", || Ok(fidele.one(&text("Paragraph 30"))?.bounds.y > 200.0))?;
    fidele.cli(&["show", &format!("{LONG}:{}", line + 10)])?;
    expect_at_top(&fidele, "Paragraph 35")
}

/// Leaves a thread on a line of a window of its own, and gives its id.
fn comment_on(fidele: &Fidele, line: usize) -> Result<String> {
    fidele.cli(&["show", &format!("{CHERRY}:{line}")])?;
    fidele.click_number(CHERRY, &format!("Line {line}"))?;
    fidele.type_text("why?")?;
    fidele.key("cmd-enter")?;
    fidele.expect_message("why?")?;
    let listed = fidele.cli(&["comments"])?;
    let heading = listed.lines().find_map(|line| line.strip_prefix("# "));
    let id = heading.and_then(|rest| rest.split_whitespace().next()).context("the comment is listed")?;
    fidele.click(&close(THREAD))?;
    fidele.expect_windows(&[CHERRY])?;
    Ok(id.to_owned())
}

#[test]
fn a_thread_is_shown_beside_its_lines_in_the_window_that_has_them_or_a_new_one_and_once() -> Result<()> {
    let fidele = open()?;
    let id = comment_on(&fidele, 150)?;
    let shown = fidele.cli(&["show", "--thread", &id])?;
    assert_eq!(shown, format!("Shown: the thread on {CHERRY}:150-150\n"));
    fidele.expect_windows(&[CHERRY, THREAD])?;
    fidele.cli(&["show", "--thread", &id])?;
    fidele.expect_windows(&[CHERRY, THREAD])?;
    fidele.click(&close(THREAD))?;
    fidele.click(&close(CHERRY))?;
    fidele.expect_windows(&[])?;

    fidele.cli(&["show", "--thread", &id])?;
    fidele.expect_windows(&[CHERRY, THREAD])?;
    fidele.expect_message("why?")?;
    let line = fidele.line(CHERRY, 150)?.bounds;
    assert!((fidele.window(THREAD)?.bounds.y - line.y).abs() < 12.0);
    Ok(())
}

#[test]
fn a_thread_on_a_doc_is_shown_with_the_doc_at_its_lines() -> Result<()> {
    let fidele = open()?;
    let id = comment_on(&fidele, 150)?;
    write_doc(&fidele.root, LONG, &paragraphs())?;
    fidele.cli(&["move", &id, &format!("{LONG}:59")])?;
    fidele.click(&close(CHERRY))?;
    fidele.expect_windows(&[])?;
    fidele.cli(&["show", "--thread", &id])?;
    fidele.expect_windows(&[THREAD])?;
    expect_at_top(&fidele, "Paragraph 30")
}

#[test]
fn a_folder_the_tabs_and_what_isnt_committed_are_shown() -> Result<()> {
    let fidele = open()?;
    assert_eq!(fidele.cli(&["show", "web"])?, "Shown: web in the Files tab\n");
    fidele.expect_tab("Files")?;
    fidele.one(&item(SHOP))?;
    fidele.expect_gone(&item(APPLE))?;
    fidele.cli(&["show", "."])?;
    fidele.one(&item(APPLE))?;

    for tab in ["Changes", "Commits", "Docs", "Files"] {
        let shown = fidele.cli(&["show", "--tab", &tab.to_lowercase()])?;
        assert_eq!(shown, format!("Shown: the {tab} tab\n"));
        fidele.expect_tab(tab)?;
    }

    fidele.edit(APPLE, |text| text.replacen("apple10 = 10", "apple10 = 11", 1))?;
    assert_eq!(fidele.cli(&["show", "--uncommitted"])?, "Shown: what isn't committed\n");
    fidele.expect_windows(&[UNCOMMITTED])
}

#[test]
fn what_there_isnt_is_refused_and_nothing_opens() -> Result<()> {
    let fidele = open()?;
    prepare(&fidele)?;
    expect_refused(&fidele, &["show", "src/nope.ts"], "There is no file src/nope.ts")?;
    expect_refused(&fidele, &["show", ".reading/docs/nope.md"], "There is no doc nope")?;
    expect_refused(&fidele, &["show", "--thread", "nope"], "There is no thread nope")?;
    expect_refused(&fidele, &["show", &format!("{APPLE}:900")], &format!("{APPLE} has no lines 900-900"))?;
    expect_refused(&fidele, &["show", "--commit", "0123abc"], "0123abc is not the hash of one commit here")?;
    expect_refused(&fidele, &["show", "--branch", "nope"], "There is no branch nope")?;
    let unchanged = format!("There is no change to {BANANA} in {OTHER}");
    expect_refused(&fidele, &["show", "--branch", OTHER, BANANA], &unchanged)?;
    fidele.expect_windows(&[])
}

/// The window that the command line started by itself, which is told to quit also when the test fails.
struct Started {
    socket: PathBuf,
    command: String,
}

impl Started {
    fn is_running(&self) -> Result<bool> {
        Ok(Command::new("pgrep").args(["-f", &self.command]).output()?.status.success())
    }

    fn quit(&self) -> Result<()> {
        // The connection stays until the program is gone, or it may not read the command.
        let driver = UnixStream::connect(&self.socket).and_then(|mut driver| {
            driver.write_all(b"quit\n")?;
            Ok(driver)
        });

        expect(&false, || self.is_running())?;
        drop(driver);
        Ok(())
    }
}

impl Drop for Started {
    fn drop(&mut self) {
        if self.is_running().is_ok_and(|is_running| is_running)
            && let Err(error) = self.quit()
        {
            eprintln!("{error}");
        }
    }
}

#[test]
fn a_closed_fidele_opens_on_the_repository_of_the_current_folder_and_shows_what_was_asked() -> Result<()> {
    let folder = tempfile::tempdir()?;
    let place = dunce::canonicalize(folder.path())?;
    let root = place.join("repository");
    let fide = place.join("fide");
    // The path of a socket can't be long.
    let short = tempfile::Builder::new().prefix("f-").tempdir()?;
    let socket = dunce::canonicalize(short.path())?.join("s");
    write_repository(&root, &[])?;
    let program = dunce::canonicalize(env!("CARGO_BIN_EXE_fidele"))?;
    std::os::unix::fs::symlink(env!("CARGO_BIN_EXE_fidele"), &fide)?;

    let env: [(&str, Value); 4] = [
        ("FIDELE_DATA", json!(place.join("data"))),
        ("HARNESS_READ", json!(place.join("read"))),
        ("GPUI_KIT_DRIVER", json!(format!("socket:{}", socket.display()))),
        ("GPUI_KIT_DRIVER_SIZE", json!("1400x800")),
    ];

    let run = |args: &[&str]| {
        let env = env.iter().filter_map(|(name, value)| Some((name, value.as_str()?)));
        let output = Command::new(&fide).args(args).current_dir(root.join("src")).envs(env).output()?;
        ensure!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
        Ok(String::from_utf8(output.stdout)?)
    };

    let started = Started { socket, command: format!("{} {}", program.display(), root.display()) };
    let refused = run(&["show", "src/nope.ts"]).err().context("there is no such file")?;
    assert!(refused.to_string().contains("There is no file src/nope.ts"), "{refused}");
    assert!(!started.is_running()?);

    assert_eq!(run(&["show", &format!("{APPLE}:5")])?, format!("Shown: {APPLE}:5-5\n"));
    assert!(started.is_running()?);
    assert_eq!(run(&["comments"])?, "");
    started.quit()
}
