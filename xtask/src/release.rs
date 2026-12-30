//! Packs the app for the system this runs on into one file in `out/release`.

use crate::{bundle, crates, machine, run, typescript};
use anyhow::{Context as _, Result};
use std::fs;
use std::path::Path;
use std::process::Command;

pub fn pack() -> Result<()> {
    let app = bundle::lay_out(Path::new("out/app"))?;

    let (Some(folder), Some(name)) = (app.parent(), app.file_name()) else {
        anyhow::bail!("{} lies in no folder", app.display());
    };

    fs::create_dir_all("out/release")?;
    let version = crates::version()?;

    let packed = |system: &str, ending: &str| {
        std::path::absolute(format!("out/release/Fidele-{version}-{system}-{}.{ending}", machine()))
            .context("out/release has no path")
    };

    match std::env::consts::OS {
        "macos" => {
            #[cfg(unix)]
            std::os::unix::fs::symlink("/Applications", folder.join("Applications"))?;
            let options = ["create", "-volname", "Fidele", "-ov", "-format", "UDZO", "-srcfolder"];
            run(Command::new("hdiutil").args(options).arg(folder).arg(packed("mac", "dmg")?))
        }
        // This one writes zip files too.
        "windows" => {
            let file = packed("windows", "zip")?;

            run(Command::new(typescript::tar())
                .args(["-a", "-c", "-f"])
                .arg(file)
                .arg("-C")
                .arg(folder)
                .arg(name))
        }
        _ => {
            let file = packed("linux", "tar.gz")?;
            run(Command::new("tar").arg("-czf").arg(file).arg("-C").arg(folder).arg(name))
        }
    }
}
