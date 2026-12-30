//! A window on a repository of the test's own, and what a reader does with it.

use crate::driver::{App, Bounds, Element, pause};
use crate::repository::{git, write_repository};
use anyhow::{Context as _, Result, ensure};
use serde_json::{Value, json};
use std::cell::{Ref, RefCell};
use std::ffi::OsString;
use std::fmt::Debug;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::LazyLock;
use std::time::{Duration, Instant};
use tempfile::TempDir;

/// Of the agent that runs the command line, and never that of one that runs the tests.
pub const SESSION: &str = "e2e-session";

/// All that macOS tells an app it starts of where programs are.
pub const PATH: &str = "/usr/bin:/bin:/usr/sbin:/sbin";

pub const THREAD: &str = "Comment thread";

const THEMES: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/themes");

/// The numbers behind how it looks, which the program reads too.
static DESIGN: LazyLock<Value> = LazyLock::new(|| {
    let text = fs::read_to_string(Path::new(THEMES).join("design.json")).expect("themes has a design");
    serde_json::from_str(&text).expect("the design is JSON")
});

/// A copy of the numbers behind how it looks.
pub fn whole_design() -> Value {
    DESIGN.clone()
}

/// One of them by its group and name: `code.line`.
pub fn design(name: &str) -> f64 {
    let place = format!("/{}", name.replace('.', "/"));
    DESIGN.pointer(&place).and_then(Value::as_f64).unwrap_or_else(|| panic!("the design has no {name}"))
}

/// How high a window with one file is that shows so many lines of it.
pub fn high_for(lines: u16) -> f64 {
    design("title.height") + 2.0 * design("code.padding") + f64::from(lines) * design("code.line")
}

/// Waits until it gives what is expected, and fails with what it gave last. What it can't do yet, it may do later.
pub fn expect<T: PartialEq + Debug>(expected: &T, read: impl Fn() -> Result<T>) -> Result<()> {
    within(Duration::from_secs(8), expected, read)
}

pub fn within<T: PartialEq + Debug>(
    patience: Duration,
    expected: &T,
    read: impl Fn() -> Result<T>,
) -> Result<()> {
    let start = Instant::now();

    loop {
        let found = read();

        if found.as_ref().is_ok_and(|found| found == expected) {
            return Ok(());
        }

        if start.elapsed() > patience {
            let found = found.with_context(|| format!("expected {expected:?}"))?;
            anyhow::bail!("expected {expected:?}, found {found:?}");
        }

        pause();
    }
}

/// Waits until it is so.
pub fn expect_so(what: &str, read: impl Fn() -> Result<bool>) -> Result<()> {
    expect(&true, read).with_context(|| what.to_owned())
}

/// Windows of code, the first of them behind, as the program keeps them.
pub fn code_windows(windows: &[(&str, Bounds)]) -> Value {
    let kept = |(index, (path, frame)): (usize, &(&str, Bounds))| {
        let content = json!({ "Code": { "path": path, "lines": null } });
        json!({ "id": index + 1, "content": content, "frame": frame_json(*frame), "top": null })
    };

    windows.iter().enumerate().map(kept).collect()
}

pub fn frame_json(Bounds { x, y, width, height }: Bounds) -> Value {
    json!({ "x": x, "y": y, "width": width, "height": height })
}

/// What is there before the window opens.
#[derive(Default)]
pub struct Setup {
    files: Vec<(String, String)>,
    env: Vec<(String, String)>,
    layout: Value,
}

impl Setup {
    /// One more file of the repository.
    pub fn file(mut self, path: &str, text: &str) -> Self {
        self.files.push((path.to_owned(), text.to_owned()));
        self
    }

    pub fn files(self, files: &[(&str, &str)]) -> Self {
        files.iter().fold(self, |setup, (path, text)| setup.file(path, text))
    }

    /// `FIDELE_READS` makes it a reader's window.
    pub fn env(mut self, name: &str, value: &str) -> Self {
        self.env.push((name.to_owned(), value.to_owned()));
        self
    }

    /// On screen from the start, as the program itself keeps it (`src/screen.rs`): `view` with `tab`, `branch`,
    /// `scope` and `doc`, of which any may be left out, and `panels`, back to front.
    pub fn layout(mut self, layout: Value) -> Self {
        self.layout = layout;
        self
    }

    pub fn open(self) -> Result<Fidele> {
        let folder = tempfile::tempdir()?;
        // As the program itself names it: macOS keeps such folders behind a link.
        let place = dunce::canonicalize(folder.path())?;
        let root = place.join("repository");
        write_repository(&root, &self.files)?;

        for name in ["data", "themes"] {
            fs::create_dir(place.join(name))?;
        }

        for name in ["design.json", "fidele.json"] {
            fs::copy(Path::new(THEMES).join(name), place.join("themes").join(name))?;
        }

        let fide = place.join("fide");
        std::os::unix::fs::symlink(env!("CARGO_BIN_EXE_fidele"), &fide)?;
        keep(&place, &root, &self.layout)?;
        let app = start(&place, &root, &self.env)?;
        Ok(Fidele { root, fide, app: RefCell::new(app), env: self.env, place, _folder: folder })
    }
}

/// Where a program started by a test keeps what it has.
fn own(place: &Path) -> [(&'static str, OsString); 3] {
    [
        ("FIDELE_DATA", place.join("data").into()),
        ("FIDELE_THEMES", place.join("themes").into()),
        ("HARNESS_READ", place.join("read").into()),
    ]
}

fn start(place: &Path, root: &Path, env: &[(String, String)]) -> Result<App> {
    let given = env.iter().map(|(name, value)| (name.as_str(), OsString::from(value)));
    App::start(&[root.as_os_str()], own(place).into_iter().chain([("PATH", PATH.into())]).chain(given))
}

fn keep(place: &Path, root: &Path, layout: &Value) -> Result<()> {
    let mut view = json!({ "tab": "Changes", "branch": null, "scope": "", "doc": null });

    if let Some(given) = layout.get("view").and_then(Value::as_object) {
        view.as_object_mut().context("it is an object")?.extend(given.clone());
    }

    let panels = layout.get("panels").cloned().unwrap_or_else(|| json!([]));
    let name = format!("{}.json", root.to_string_lossy().replace('/', "%"));
    let kept = json!({ "layout": { "view": view, "panels": panels } });
    Ok(fs::write(place.join("data").join(name), kept.to_string())?)
}

/// Where programs reach what serves a repository.
pub fn address_in(root: &Path) -> Option<String> {
    fs::read_to_string(root.join(".reading/address")).ok().map(|address| address.trim().to_owned())
}

pub struct Fidele {
    // Closed first, before its folder goes.
    app: RefCell<App>,
    /// The repository's folder.
    pub root: PathBuf,
    /// The command line, as an agent runs it in the repository.
    pub fide: PathBuf,
    env: Vec<(String, String)>,
    place: PathBuf,
    _folder: TempDir,
}

impl Fidele {
    pub fn open() -> Result<Self> {
        Setup::default().open()
    }

    pub fn app(&self) -> Ref<'_, App> {
        self.app.borrow()
    }

    /// The copy of the look that this window reads.
    pub fn themes(&self) -> PathBuf {
        self.place.join("themes")
    }

    /// Closes the window and opens it again with what was on screen.
    pub fn restart(&self) -> Result<()> {
        self.app().quit()?;
        self.start_again()
    }

    /// Closes the window and opens it again with this on screen.
    pub fn restart_with(&self, layout: &Value) -> Result<()> {
        self.app().quit()?;
        keep(&self.place, &self.root, layout)?;
        self.start_again()
    }

    fn start_again(&self) -> Result<()> {
        self.app.replace(start(&self.place, &self.root, &self.env)?);
        Ok(())
    }

    /// A command of the command line, not started yet. A window it would open itself, had this one gone, would not be
    /// on the reader's screen and would close at once.
    pub fn command(&self, args: &[&str]) -> Result<Command> {
        // A window leaves its address once it answers, and takes it back when it closes.
        expect_so("the window answers", || Ok(address_in(&self.root).is_some()))?;
        let mut command = Command::new(&self.fide);
        command.args(args).current_dir(&self.root).envs(own(&self.place));
        command.env("GPUI_KIT_DRIVER", "stdin").env("CLAUDE_CODE_SESSION_ID", SESSION);
        Ok(command)
    }

    /// What it prints; its complaint is the error.
    pub fn cli(&self, args: &[&str]) -> Result<String> {
        let output = self.command(args)?.output()?;
        ensure!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
        Ok(String::from_utf8(output.stdout)?)
    }

    pub fn git(&self, args: &[&str]) -> Result<String> {
        git(&self.root, args)
    }

    pub fn edit(&self, path: &str, change: impl FnOnce(&str) -> String) -> Result<()> {
        let file = self.root.join(path);
        let text = fs::read_to_string(&file)?;
        Ok(fs::write(file, change(&text))?)
    }

    pub fn run(&self, command: &str) -> Result<()> {
        self.app().run(command)
    }

    pub fn find(&self, selector: &str) -> Result<Vec<Element>> {
        self.app().find(selector)
    }

    /// One key or several, with spaces between them.
    pub fn key(&self, keys: &str) -> Result<()> {
        self.run(&format!("key {keys}"))
    }

    pub fn type_text(&self, text: &str) -> Result<()> {
        self.run(&format!("type {}", json!(text)))
    }

    /// Types into a field instead of what is there.
    pub fn fill(&self, text: &str) -> Result<()> {
        self.key("cmd-a")?;
        self.type_text(text)
    }

    /// Waits until there is exactly one such element in sight.
    pub fn one(&self, selector: &str) -> Result<Element> {
        let found = RefCell::new(None);

        expect(&1, || {
            let mut seen = self.find(selector)?;
            seen.retain(|element| element.visible);
            let count = seen.len();
            // The one it waited for, which may be on its way to another place.
            found.replace(seen.pop());
            Ok(count)
        })
        .with_context(|| format!("one {selector}"))?;

        found.take().with_context(|| format!("{selector} went away"))
    }

    /// Waits until none is in sight.
    pub fn expect_gone(&self, selector: &str) -> Result<()> {
        expect(&0, || Ok(self.find(selector)?.iter().filter(|element| element.visible).count()))
            .with_context(|| format!("no {selector}"))
    }

    /// Waits until the only such element in sight answers so.
    pub fn expect_of<T: PartialEq + Debug>(
        &self,
        selector: &str,
        expected: &T,
        read: impl Fn(&Element) -> T,
    ) -> Result<()> {
        expect(expected, || Ok(read(&self.one(selector)?))).with_context(|| selector.to_owned())
    }

    pub fn expect_focused(&self, selector: &str) -> Result<()> {
        self.expect_of(selector, &true, Element::is_focused)
    }

    pub fn click(&self, selector: &str) -> Result<()> {
        self.click_with(selector, "")
    }

    /// `right`, or keys that are held.
    pub fn click_with(&self, selector: &str, more: &str) -> Result<()> {
        let place = self.one(selector)?.bounds.center();
        self.run(format!("click {place} {more}").trim_end())
    }

    /// A row of the sidebar's open tab, by its file, folder or commit's subject.
    pub fn row(&self, label: &str) -> Result<Element> {
        self.one(&format!(r#"role:tree-item label:"{label}""#))
    }

    pub fn click_row(&self, label: &str) -> Result<()> {
        self.click(&format!(r#"role:tree-item label:"{label}""#))
    }

    pub fn window(&self, name: &str) -> Result<Element> {
        self.one(&window_of(name))
    }

    /// Waits until a window is there.
    pub fn expect_frame(&self, name: &str, frame: Bounds) -> Result<()> {
        self.expect_of(&window_of(name), &frame, |window| window.bounds)
    }

    /// The number of a line in a window.
    pub fn line(&self, name: &str, line: usize) -> Result<Element> {
        let outer = self.window(name)?;
        let found = RefCell::new(None);

        expect_so(&format!("line {line} of {name}"), || {
            let rows = self.find(&format!(r#"role:row label:"Line {line}""#))?;
            found.replace(rows.into_iter().find(|row| row.is_in(&outer)));
            Ok(found.borrow().is_some())
        })?;

        found.take().with_context(|| format!("line {line} of {name} went away"))
    }

    /// Clicks a letter of a line of code, counted from 0.
    pub fn click_code(&self, name: &str, line: usize, letter: u16) -> Result<()> {
        let Bounds { x, y, width, height } = self.line(name, line)?.bounds;
        // JetBrains Mono has a letter's width at three fifths of its size.
        let wide = design("code.font") * 0.6;
        let across = x + width + design("code.edge") + (f64::from(letter) + 0.5) * wide;
        let place = format!("{across} {}", y + height / 2.0);
        self.run(&format!("move {place}"))?;
        self.run(&format!("click {place}"))
    }

    /// Clicks left of the number of a line, which is left of the line's marker.
    pub fn click_beside_line(&self, name: &str, line: usize) -> Result<()> {
        let Bounds { x, y, width, height } = self.line(name, line)?.bounds;
        self.run(&format!("click {} {}", x - width / 2.0, y + height / 2.0))
    }

    /// Waits until a thread on screen ends with these words.
    pub fn expect_message(&self, text: &str) -> Result<()> {
        expect_so(&format!("a message {text}"), || {
            Ok(self.find("role:list-item")?.last().is_some_and(|message| message.label().ends_with(text)))
        })
    }

    /// Waits until exactly these windows are open, the last of them in front.
    pub fn expect_windows(&self, names: &[&str]) -> Result<()> {
        let mut sorted: Vec<_> = names.iter().map(ToString::to_string).collect();
        sorted.sort();
        let front = names.last().map(ToString::to_string);

        expect(&(sorted, front), || {
            let mut open = self.find("role:group")?;

            open.retain(|group| {
                group.id().strip_prefix("window-").is_some_and(|id| id.parse::<u64>().is_ok())
            });

            let front =
                open.iter().find(|window| window.is_selected()).map(|window| window.label().to_owned());

            let mut names: Vec<_> = open.iter().map(|window| window.label().to_owned()).collect();
            names.sort();
            Ok((names, front))
        })
    }
}

pub fn window_of(name: &str) -> String {
    format!(r#"role:group label:"{name}""#)
}
