//! A window of Fidele that GPUI Kit's driver looks at and works with.

use anyhow::{Context as _, Result, bail, ensure};
use serde::Deserialize;
use std::cell::RefCell;
use std::ffi::OsStr;
use std::io::{BufRead as _, BufReader, Write as _};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc::{Receiver, RecvTimeoutError, channel};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

/// What the driver tells of an element on screen.
#[derive(Clone, Debug, Deserialize)]
pub struct Element {
    #[serde(default)]
    pub label: Option<String>,
    #[serde(default)]
    pub value: Option<String>,
    pub bounds: Bounds,
    pub visible: bool,
    #[serde(default)]
    pub focused: Option<bool>,
    #[serde(default)]
    pub disabled: Option<bool>,
    /// Ids of the elements it is in, and its own last.
    pub path: Vec<String>,
    #[serde(default)]
    pub checked: Option<bool>,
    #[serde(default)]
    pub selected: Option<bool>,
    #[serde(default)]
    pub expanded: Option<bool>,
}

impl Element {
    pub fn id(&self) -> &str {
        self.path.last().map_or("", String::as_str)
    }

    pub fn label(&self) -> &str {
        self.label.as_deref().unwrap_or_default()
    }

    pub fn value(&self) -> &str {
        self.value.as_deref().unwrap_or_default()
    }

    pub fn is_selected(&self) -> bool {
        self.selected == Some(true)
    }

    pub fn is_focused(&self) -> bool {
        self.focused == Some(true)
    }

    pub fn is_in(&self, outer: &Self) -> bool {
        self.path.starts_with(&outer.path)
    }
}

/// In pixels of the window.
#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
pub struct Bounds {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

pub const fn bounds(x: f64, y: f64, width: f64, height: f64) -> Bounds {
    Bounds { x, y, width, height }
}

impl Bounds {
    pub fn right(self) -> f64 {
        self.x + self.width
    }

    pub fn bottom(self) -> f64 {
        self.y + self.height
    }

    /// As commands take a place.
    pub fn center(self) -> String {
        format!("{} {}", self.x + self.width / 2.0, self.y + self.height / 2.0)
    }
}

#[derive(Deserialize)]
struct Answer {
    ok: bool,
    #[serde(default)]
    error: Option<String>,
    #[serde(default)]
    elements: Vec<Element>,
}

/// How long the window may think about one command, or about closing.
const PATIENCE: Duration = Duration::from_secs(30);

/// Closes its window when it is dropped.
pub struct App {
    program: RefCell<Child>,
    commands: RefCell<Option<ChildStdin>>,
    answers: Receiver<String>,
    reader: RefCell<Option<JoinHandle<()>>>,
}

impl App {
    pub fn start<K: AsRef<OsStr>, V: AsRef<OsStr>>(
        args: &[&OsStr],
        env: impl IntoIterator<Item = (K, V)>,
    ) -> Result<Self> {
        let mut program = Command::new(env!("CARGO_BIN_EXE_fidele"))
            .args(args)
            .env("GPUI_KIT_DRIVER", "stdin")
            .env("GPUI_KIT_DRIVER_SIZE", "1400x800")
            .envs(env)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()?;

        let commands = program.stdin.take();
        let printed = program.stdout.take().context("its output is piped")?;
        let (sender, answers) = channel();

        // It ends with the program, whose output it reads.
        let reader = thread::spawn(move || {
            for line in BufReader::new(printed).lines().map_while(Result::ok) {
                // The program may print something of its own.
                if line.starts_with(r#"{"ok""#) && sender.send(line).is_err() {
                    break;
                }
            }
        });

        Ok(Self {
            program: RefCell::new(program),
            commands: RefCell::new(commands),
            answers,
            reader: RefCell::new(Some(reader)),
        })
    }

    fn ask(&self, command: &str) -> Result<Answer> {
        let mut commands = self.commands.borrow_mut();
        writeln!(commands.as_mut().context("the window is closed")?, "{command}")?;

        match self.answers.recv_timeout(PATIENCE) {
            Ok(answer) => Ok(serde_json::from_str(&answer)?),
            Err(RecvTimeoutError::Timeout) => bail!("no answer to: {command}"),
            Err(RecvTimeoutError::Disconnected) => bail!("the window closed at: {command}"),
        }
    }

    /// Fails when the driver couldn't do it.
    pub fn run(&self, command: &str) -> Result<()> {
        let answer = self.ask(command)?;
        ensure!(answer.ok, "{command}: {}", answer.error.unwrap_or_default());
        Ok(())
    }

    /// Those that match, of what is on screen.
    pub fn find(&self, selector: &str) -> Result<Vec<Element>> {
        Ok(self.ask(&format!("find {selector}"))?.elements)
    }

    pub fn quit(&self) -> Result<()> {
        drop(self.commands.take());
        let mut program = self.program.borrow_mut();
        let start = Instant::now();

        while program.try_wait()?.is_none() {
            if start.elapsed() > PATIENCE {
                program.kill()?;
                program.wait()?;
                bail!("the window doesn't close");
            }

            pause();
        }

        if let Some(reader) = self.reader.take() {
            ensure!(reader.join().is_ok(), "the reader of answers panicked");
        }

        Ok(())
    }
}

impl Drop for App {
    fn drop(&mut self) {
        if let Err(error) = self.quit() {
            eprintln!("{error}");
        }
    }
}

#[expect(clippy::disallowed_methods, reason = "a window on screen is only seen by looking again")]
pub fn pause() {
    thread::sleep(Duration::from_millis(20));
}
