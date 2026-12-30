//! Asks for a window on a repository, whether the app runs or not.

use crate::files::bundle;
use anyhow::{Context as _, Result, bail};
use std::path::Path;
use std::process::{Command, Stdio};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Place {
    Front,
    /// The application in front stays there.
    Behind,
}

/// macOS knows whether the app runs: it gives the folder to the one that does, or starts it.
pub fn open_app(folder: &Path, place: Place) -> Result<()> {
    let Some(app) = bundle() else {
        return open_own(folder);
    };

    let mut open = Command::new("/usr/bin/open");

    if place == Place::Behind {
        open.arg("-g");
    }

    let opened = open.arg("-a").arg(app).arg(folder).output().context("Fidele can't be opened")?;

    if !opened.status.success() {
        bail!("Fidele can't be opened: {}", String::from_utf8_lossy(&opened.stderr).trim());
    }

    Ok(())
}

/// Only macOS has apps that are one program for all their windows, and a program built from the sources is none.
fn open_own(folder: &Path) -> Result<()> {
    let mut program = dunce::canonicalize(std::env::current_exe()?)?;

    // There the command line is a program of its own, beside the one with windows.
    if cfg!(windows) {
        program.set_file_name("fidele.exe");
    }

    let mut open = Command::new(program);

    // The terminal it is started from may close.
    #[cfg(unix)]
    std::os::unix::process::CommandExt::process_group(&mut open, 0);

    open.arg(folder).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn()?;
    Ok(())
}
