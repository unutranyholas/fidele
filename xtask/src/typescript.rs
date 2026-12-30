//! TypeScript's own program, taken from npm's registry into `target/typescript`, where `src/files.rs` looks for it.

use crate::{machine, output, run};
use anyhow::{Context as _, Result, ensure};
use base64::Engine as _;
use base64::prelude::BASE64_STANDARD;
use sha2::{Digest as _, Sha512};
use std::fs;
use std::path::Path;
use std::process::Command;

pub const FOLDER: &str = "target/typescript";

const VERSION: &str = "7.1.2";

/// The packages of that version, each with npm's own digest of it.
const PACKAGES: &[(&str, &str)] = &[
    (
        "typescript",
        "cdQgy9zeZD9/O33DgeCRmRCC2Krndfwy28I/iE3smiIe94nXIxVHOHTWDa/uVFOXVjsUlc6IWAgtn7cGAVIEog==",
    ),
    (
        "typescript-darwin-arm64",
        "ROVgh8dtipoZEPF/9iT0KXjmSYYqEvJkE0lZ04hCOXuJM7aaZk/cqorkjTTxTg5flNNmgTkinIMKLso7xsqQAA==",
    ),
    (
        "typescript-darwin-x64",
        "M6lYqP/RRk/R7qhC1/1w529Ta9j+xPmPC07VVqJffPRDcSeV6gapFu3z6kpjv8pt5D3ukjjonG7OZ+6laa4A9Q==",
    ),
    (
        "typescript-linux-arm64",
        "zq0kYEeJC23DfgGqh8muxOJEAhNxbWpsHpjz1iSex7sO7mX5tGZsLPmIGQO7IkJPQYNLxSQRX4FHpvH094uT1w==",
    ),
    (
        "typescript-linux-x64",
        "LSv/JtN5OWFCbptROBUlqgGaYF1f7oF8jDCvrZiGIUQJZZEfCWI6QPVzV3L/o8at0PavPSzrjVhfUPdpJvg0cg==",
    ),
    (
        "typescript-win32-arm64",
        "rX04yghyJ/j+MHeTZ4tF+UEGxJd5ou3vN8/MhEP1HyiGwxDx+di6AWv7jfQppBW5L31d9eIraIgkI64SDwYiFA==",
    ),
    (
        "typescript-win32-x64",
        "SNVdGaIOq1Ju3DwgbFp6ZgO3mLjR2Glav8VZkTVcfl3yrVVnU5XXKHLHzSNuuQzh/eB72A/+ekqeJ3vr8ofvgQ==",
    ),
];

/// Does nothing when this version is there already.
pub fn fetch() -> Result<()> {
    let folder = Path::new(FOLDER);

    if fs::read_to_string(folder.join("version")).is_ok_and(|version| version == VERSION) {
        return Ok(());
    }

    let system = match std::env::consts::OS {
        "macos" => "darwin",
        "windows" => "win32",
        other => other,
    };

    if folder.exists() {
        fs::remove_dir_all(folder)?;
    }

    unpack(&format!("typescript-{system}-{}", machine()), folder)?;
    // A test compares the numbers of syntax kinds with what is in this one.
    unpack("typescript", &folder.join("package"))?;
    Ok(fs::write(folder.join("version"), VERSION)?)
}

fn unpack(name: &str, folder: &Path) -> Result<()> {
    let (_, digest) = PACKAGES
        .iter()
        .find(|(package, _)| *package == name)
        .with_context(|| format!("TypeScript has no program for this computer: {name}"))?;

    let scope = if name == "typescript" { "" } else { "@typescript/" };
    let address = format!("https://registry.npmjs.org/{scope}{name}/-/{name}-{VERSION}.tgz");
    fs::create_dir_all(folder)?;
    let archive = folder.join("package.tgz");

    output(
        Command::new("curl")
            .args(["--fail", "--location", "--retry", "3", "--output"])
            .arg(&archive)
            .arg(&address),
    )?;

    let found = BASE64_STANDARD.encode(Sha512::digest(fs::read(&archive)?));
    ensure!(found == *digest, "{address} isn't what it was: {found}");

    run(Command::new(tar()).arg("-xzf").arg(&archive).args(["--strip-components", "1", "-C"]).arg(folder))?;
    Ok(fs::remove_file(archive)?)
}

/// The system's own: Git's shell on Windows has another one before it, which takes `C:` for a computer.
pub fn tar() -> &'static str {
    if cfg!(windows) { r"C:\Windows\System32\tar.exe" } else { "tar" }
}
