//! Puts the app into this Mac's `/Applications`.

use crate::bundle;
use anyhow::{Result, ensure};
use std::path::Path;
use std::process::Command;
use std::thread::sleep;
use std::time::Duration;
use std::{fs, io};

const PLACE: &str = "/Applications/Fidele.app";

fn is_open() -> io::Result<bool> {
    let program = format!("{PLACE}/Contents/MacOS/Fidele$");
    Ok(Command::new("pgrep").args(["-f", &program]).output()?.status.success())
}

#[expect(clippy::print_stdout, reason = "it may wait for long, and says why")]
pub fn in_applications() -> Result<()> {
    ensure!(
        cfg!(target_os = "macos"),
        "only a Mac has /Applications: cargo xtask release packs the app here"
    );
    let next = Path::new("out/next");
    let bundle = bundle::lay_out(next)?;

    // An open app reads its files as it needs them: other ones under it would break it.
    if is_open()? {
        println!("Built. It takes its place when the open app is closed.");
    }

    while is_open()? {
        #[expect(clippy::disallowed_methods, reason = "nothing tells when another program ends")]
        sleep(Duration::from_secs(1));
    }

    if Path::new(PLACE).exists() {
        fs::remove_dir_all(PLACE)?;
    }

    fs::rename(bundle, PLACE)?;
    fs::remove_dir_all(next)?;
    println!("{PLACE}");
    Ok(())
}
