//! The agent's side of Fidele: show code in its window, read and answer comments, check docs.
//!
//! It is the app's own program under another name, so that there is one file to install and both are always of one
//! version: a link called `fide` to it is the command line.

mod app;
mod command;
mod inspected;

use crate::api::{AGENT, BrokenLink, Status, Thread, ToShow};
use crate::checkout::Checkout;
use crate::checkout::address::address_at;
use crate::doc_files::Docs;
use crate::docs::pictures::print_pictures;
use crate::local::client::{About, Http};
use crate::local::found::{Found, find};
use crate::local::window_of;
use anyhow::{Context as _, Result, bail, ensure};
use app::{Place, open_app};
use command::{Asked, Command, Misuse, help, parse};
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::time::Duration;

const NAME: &str = "fide";

/// Between questions whether a window listens yet.
const PAUSE: Duration = Duration::from_millis(200);

/// Half a minute of pauses: the app starts and reads a large repository.
const TRIES: usize = 150;

/// What the command line knows besides its arguments.
struct Setting {
    folder: PathBuf,
    /// Instead of the address in the folder.
    address: Option<String>,
    /// Of the agent that runs it, empty for anyone else.
    session: String,
    open: fn(&Path, Place) -> Result<()>,
}

#[derive(Deserialize)]
struct Shown {
    shown: usize,
}

/// Nothing when the program was started as the app.
pub fn run_as_named() -> Option<ExitCode> {
    let mut args = std::env::args();
    let is_cli = args.next().is_some_and(|program| Path::new(&program).file_stem() == Some(NAME.as_ref()));

    is_cli.then(|| {
        let args: Vec<_> = args.collect();
        let mut problems = std::io::stderr().lock();

        let done =
            setting().and_then(|setting| run(&args, &setting, &mut std::io::stdout().lock(), &mut problems));

        done.unwrap_or_else(|error| {
            _ = writeln!(problems, "{error:#}");
            ExitCode::FAILURE
        })
    })
}

fn setting() -> Result<Setting> {
    Ok(Setting {
        folder: std::env::current_dir()?,
        address: std::env::var("HARNESS_URL").ok(),
        session: std::env::var("CLAUDE_CODE_SESSION_ID").unwrap_or_else(|_| String::new()),
        open: open_app,
    })
}

fn run(
    args: &[String],
    setting: &Setting,
    out: &mut dyn Write,
    problems: &mut dyn Write,
) -> Result<ExitCode> {
    match parse(args) {
        Ok(Asked::Help(usage)) => writeln!(out, "{}", help(usage))?,
        Ok(Asked::Version) => writeln!(out, "{NAME} {}", env!("CARGO_PKG_VERSION"))?,
        Ok(Asked::Run(command)) => answer(command, setting, out)?,
        Err(Misuse { usage, problem }) => {
            writeln!(out, "{}", help(usage))?;
            writeln!(problems, "\nERROR\n  {problem}")?;
            return Ok(ExitCode::FAILURE);
        }
    }

    Ok(ExitCode::SUCCESS)
}

fn answer(command: Command, setting: &Setting, out: &mut dyn Write) -> Result<()> {
    let changed: Thread = match command {
        Command::Open(folder) => return open(&setting.folder.join(folder), setting, out),
        Command::Show(what) => {
            let name = show(&what, setting)?;
            return Ok(writeln!(out, "Shown: {name}")?);
        }
        Command::Comments { all, wait } => {
            let listed = if wait { unanswered(setting) } else { fidele(setting)?.get("comments", &[])? };

            return print_all(listed.iter().filter(|thread| all || thread.status == Status::Open), out);
        }
        Command::Reply { id, text } => {
            fidele(setting)?.post("comments/reply", &json!({ "id": id, "text": text, "author": AGENT }))?
        }
        Command::SetStatus { id, status } => {
            fidele(setting)?.post("comments/status", &json!({ "id": id, "status": status }))?
        }
        Command::Move { id, path, lines } => {
            fidele(setting)?.post("comments/move", &json!({ "id": id, "path": path, "lines": lines }))?
        }
        Command::Docs => return print_broken(&broken(setting)?, out),
        Command::Pictures(doc) => {
            let root = root_of(&setting.folder)?;
            print_pictures(Docs::of(Checkout::at(root)), doc);
            return Ok(());
        }
    };

    Ok(writeln!(out, "{}", inspected::thread(&changed))?)
}

/// Without a window this program reads the docs itself.
fn broken(setting: &Setting) -> Result<Vec<BrokenLink>> {
    if setting.address.is_some() {
        return fidele(setting)?.get("docs/broken", &[]);
    }

    let root = root_of(&setting.folder)?;

    if let Some(window) = window_of(&root) {
        return window.get("docs/broken", &[]);
    }

    Docs::of(Checkout::at(root)).broken()
}

/// The window of the checkout around the current folder.
fn fidele(setting: &Setting) -> Result<Http> {
    let address = setting.address.clone().or_else(|| setting.folder.ancestors().find_map(address_at));
    let address = address.context("Fidele isn't open on this repository: `fide open` opens it")?;
    Ok(Http::at(address.trim_end_matches('/')))
}

fn open(folder: &Path, setting: &Setting, out: &mut dyn Write) -> Result<()> {
    let root = root_of(folder)?;
    (setting.open)(&dunce::canonicalize(folder)?, Place::Front)?;
    tell_window(&root, "front", &json!({}))?;
    Ok(writeln!(out, "Opened: {}", root.display())?)
}

/// Gives how to name what was shown. What there isn't is refused before the app is started for it.
fn show(asked: &ToShow, setting: &Setting) -> Result<String> {
    if setting.address.is_some() {
        return show_there(&fidele(setting)?, asked);
    }

    let root = root_of(&setting.folder)?;
    let Found { what, name } = find(&Checkout::at(&root), asked)?;

    if window_of(&root).is_none() {
        (setting.open)(&root, Place::Behind)?;
    }

    tell_window(&root, "show", &what)?;
    Ok(name)
}

/// At an address that was given: nothing else is opened instead.
fn show_there(there: &Http, asked: &ToShow) -> Result<String> {
    let About { root } = there.about()?;
    let Found { what, name } = find(&Checkout::at(root), asked)?;
    let Shown { shown } = there.post("show", &what)?;
    ensure!(shown > 0, "No window is open there");
    Ok(name)
}

/// Waits for the window: the app may be starting, or the window loading.
fn tell_window(root: &Path, what: &str, body: &impl Serialize) -> Result<()> {
    for _ in 0..TRIES {
        if let Some(window) = window_of(root)
            && window.post::<Shown>(what, body)?.shown > 0
        {
            return Ok(());
        }

        std::thread::park_timeout(PAUSE);
    }

    bail!("Fidele was asked to open {}, and no window opened", root.display())
}

fn root_of(folder: &Path) -> Result<PathBuf> {
    let root = Checkout::at(folder).hash(&["rev-parse", "--show-toplevel"]);
    Ok(root.with_context(|| format!("{} is not in a git repository", folder.display()))?.into())
}

fn print_broken(links: &[BrokenLink], out: &mut dyn Write) -> Result<()> {
    for BrokenLink { doc, line, problem } in links {
        writeln!(out, "{doc}.md:{line} {problem}")?;
    }

    if links.is_empty() {
        writeln!(out, "All code links and facts resolve.")?;
    }

    Ok(())
}

/// Open threads whose last word isn't the agent's, once there are any.
fn unanswered(setting: &Setting) -> Vec<Thread> {
    let session = json!({ "session": setting.session });

    loop {
        // Fidele may be closed or starting again, and has another address each time: keep waiting.
        if let Ok(waiting) =
            fidele(setting).and_then(|fidele| fidele.post::<Vec<Thread>>("agents/listen", &session))
            && !waiting.is_empty()
        {
            return waiting;
        }

        std::thread::park_timeout(Duration::from_secs(1));
    }
}

fn print_all<'a>(threads: impl Iterator<Item = &'a Thread>, out: &mut dyn Write) -> Result<()> {
    for Thread { id, path, lines: (first, last), status, lost, messages, .. } in threads {
        let status = match status {
            Status::Open => "open",
            Status::Resolved => "resolved",
        };

        writeln!(
            out,
            "\n# {id} [{status}] {path}:{first}-{last}{}",
            if *lost { " (code gone)" } else { "" }
        )?;

        for message in messages {
            writeln!(out, "- {} ({}): {}", message.author, message.at, message.text)?;
        }
    }

    Ok(())
}

#[cfg(test)]
mod tests;
