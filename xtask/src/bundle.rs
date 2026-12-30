//! Lays out the app: the program with what it reads while it runs, as `src/files.rs` looks for it.

use crate::{crates, run, typescript};
use anyhow::{Context as _, Result};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

/// Builds the app in a folder, and gives where it is.
pub fn lay_out(folder: &Path) -> Result<PathBuf> {
    typescript::fetch()?;
    run(Command::new("cargo").args(["build", "--release", "--locked"]))?;

    if folder.exists() {
        fs::remove_dir_all(folder)?;
    }

    if cfg!(target_os = "macos") { mac_app(folder) } else { plain_folder(folder) }
}

fn mac_app(folder: &Path) -> Result<PathBuf> {
    let bundle = folder.join("Fidele.app");
    let programs = bundle.join("Contents/MacOS");
    let resources = bundle.join("Contents/Resources");
    fs::create_dir_all(&programs)?;
    lay_out_resources(&resources)?;
    let about = fs::read_to_string("packaging/Info.plist")?.replace("VERSION", &crates::version()?);
    fs::write(bundle.join("Contents/Info.plist"), about)?;
    fs::copy("target/release/fidele", programs.join("Fidele"))?;
    link_command_line("Fidele", &programs)?;
    fs::copy("LICENSE", resources.join("licenses/fidele.txt"))?;

    for name in ["icon.icns", "fide.sh"] {
        fs::copy(Path::new("packaging").join(name), resources.join(name))?;
    }

    // Signed for this computer only; macOS doesn't start a changed app without any signature.
    run(Command::new("codesign").args(["--force", "--sign", "-"]).arg(&bundle))?;
    Ok(bundle)
}

fn plain_folder(folder: &Path) -> Result<PathBuf> {
    let app = folder.join("Fidele");
    lay_out_resources(&app.join("resources"))?;
    fs::copy("LICENSE", app.join("LICENSE.txt"))?;

    if cfg!(windows) {
        let built = fs::read("target/release/fidele.exe")?;
        fs::write(app.join("fidele.exe"), with_subsystem(&built, WINDOW)?)?;
        fs::write(app.join("fide.exe"), with_subsystem(&built, CONSOLE)?)?;
    } else {
        fs::copy("target/release/fidele", app.join("fidele"))?;
        link_command_line("fidele", &app)?;
        fs::copy("packaging/icon.png", app.join("fidele.png"))?;
    }

    Ok(app)
}

/// Under the name `fide` the program is the command line.
#[cfg(unix)]
fn link_command_line(program: &str, folder: &Path) -> Result<()> {
    Ok(std::os::unix::fs::symlink(program, folder.join("fide"))?)
}

#[cfg(windows)]
fn link_command_line(_: &str, _: &Path) -> Result<()> {
    anyhow::bail!("Windows has a copy instead")
}

/// Who opens a console for a Windows program, by the numbers its header has for that.
const WINDOW: u16 = 2;
const CONSOLE: u16 = 3;

/// A copy of a Windows program that has a console of its own, or none.
fn with_subsystem(program: &[u8], subsystem: u16) -> Result<Vec<u8>> {
    let header = program.get(0x3c..).and_then(<[u8]>::first_chunk).context("no header of a program")?;
    let place = u32::from_le_bytes(*header) as usize + 0x5c;
    let mut copy = program.to_vec();
    let kept = copy.get_mut(place..place + 2).context("the header is cut off")?;
    kept.copy_from_slice(&subsystem.to_le_bytes());
    Ok(copy)
}

/// What the program reads, and the licences of what is in it.
fn lay_out_resources(resources: &Path) -> Result<()> {
    let licenses = resources.join("licenses");
    fs::create_dir_all(&licenses)?;
    copy_folder(Path::new("themes"), &resources.join("themes"))?;

    for (from, to) in [
        ("vendor/pele/LICENSE", "pele.txt"),
        // The icons of files are from Trees by Pierre.
        ("src/look/icons/files/LICENSE.md", "pierre-trees.txt"),
        ("fonts/inter/LICENSE.txt", "inter.txt"),
        ("fonts/jetbrains-mono/LICENSE.txt", "jetbrains-mono.txt"),
    ] {
        fs::copy(from, licenses.join(to)).with_context(|| from.to_owned())?;
    }

    fs::write(licenses.join("rust.txt"), crates::licenses()?)?;

    let typescript = Path::new(typescript::FOLDER);
    copy_folder(&typescript.join("lib"), &resources.join("typescript/lib"))?;

    for name in ["LICENSE", "NOTICE.txt"] {
        fs::copy(typescript.join(name), resources.join("typescript").join(name))?;
    }

    Ok(())
}

fn copy_folder(from: &Path, to: &Path) -> Result<()> {
    fs::create_dir_all(to)?;

    for entry in fs::read_dir(from)? {
        let entry = entry?;
        let place = to.join(entry.file_name());

        if entry.path().is_dir() {
            copy_folder(&entry.path(), &place)?;
        } else {
            fs::copy(entry.path(), place)?;
        }
    }

    Ok(())
}
