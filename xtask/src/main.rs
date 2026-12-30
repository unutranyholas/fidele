//! What Cargo doesn't do itself: `cargo xtask typescript`, `cargo xtask package`, `cargo xtask release`.

mod bundle;
mod crates;
mod place;
mod release;
mod typescript;

use anyhow::{Context as _, Result, bail, ensure};
use std::path::Path;
use std::process::Command;

fn main() -> Result<()> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).parent().context("xtask lies in the repository")?;
    std::env::set_current_dir(root)?;
    let asked: Vec<String> = std::env::args().skip(1).collect();

    match asked.iter().map(String::as_str).collect::<Vec<_>>()[..] {
        ["typescript"] => typescript::fetch(),
        ["package"] => place::in_applications(),
        ["release"] => release::pack(),
        _ => bail!("cargo xtask typescript | package | release"),
    }
}

fn run(command: &mut Command) -> Result<()> {
    let status = command.status().with_context(|| format!("{command:?} doesn't start"))?;
    ensure!(status.success(), "{command:?} failed");
    Ok(())
}

fn output(command: &mut Command) -> Result<String> {
    let output = command.output().with_context(|| format!("{command:?} doesn't start"))?;
    ensure!(output.status.success(), "{command:?} failed: {}", String::from_utf8_lossy(&output.stderr));
    Ok(String::from_utf8(output.stdout)?)
}

/// The kind of computer this is, as npm and the names of releases have it.
fn machine() -> &'static str {
    match std::env::consts::ARCH {
        "aarch64" => "arm64",
        "x86_64" => "x64",
        other => other,
    }
}
