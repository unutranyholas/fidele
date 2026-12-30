//! What is known of the Rust packages in the program.

use crate::output;
use anyhow::{Context as _, Result};
use regex::Regex;
use serde::Deserialize;
use std::fmt::Write as _;
use std::fs;
use std::path::PathBuf;
use std::process::Command;

#[derive(Deserialize)]
struct Metadata {
    packages: Vec<Crate>,
}

#[derive(Deserialize)]
struct Crate {
    name: String,
    version: String,
    license: Option<String>,
    repository: Option<String>,
    manifest_path: PathBuf,
}

const OWN: &str = "fidele";

fn packages(more: &[&str]) -> Result<Vec<Crate>> {
    let asked = ["metadata", "--format-version", "1", "--locked"];
    let told = output(Command::new("cargo").args(asked).args(more))?;
    Ok(serde_json::from_str::<Metadata>(&told)?.packages)
}

/// The version of Fidele itself: `Cargo.toml` alone has it.
pub fn version() -> Result<String> {
    let own = packages(&["--no-deps"])?.into_iter().find(|package| package.name == OWN);
    Ok(own.context("Cargo doesn't know the package fidele")?.version)
}

impl Crate {
    fn texts(&self) -> Result<Vec<String>> {
        let is_license = Regex::new("(?i)^(licen[cs]e|copying|notice|unlicense)")?;
        let folder = self.manifest_path.parent().context("a manifest lies in a folder")?;
        let mut files: Vec<_> = fs::read_dir(folder)?.collect::<Result<_, _>>()?;

        files
            .retain(|file| is_license.is_match(&file.file_name().to_string_lossy()) && file.path().is_file());

        files.sort_by_key(fs::DirEntry::file_name);

        files
            .iter()
            .map(|file| Ok(fs::read_to_string(file.path())?.replace("\r\n", "\n").trim().to_owned()))
            .collect()
    }
}

/// The licences of all crates for this system, which ask to go with the program; each text once, under who has it.
pub fn licenses() -> Result<String> {
    let compiler = output(Command::new("rustc").arg("-vV"))?;
    let system = compiler.lines().find_map(|line| line.strip_prefix("host: "));
    let system = system.context("rustc doesn't tell what it builds for")?;
    let mut crates = packages(&["--filter-platform", system])?;
    crates.retain(|package| package.name != OWN && package.name != "xtask");
    let mut holders: Vec<(String, Vec<String>)> = Vec::new();
    let mut written = String::new();

    for package in &crates {
        let name = format!("{} {}", package.name, package.version);
        let license = package.license.as_deref().unwrap_or("see below");
        writeln!(written, "{name}: {license} {}", package.repository.as_deref().unwrap_or_default())?;

        for text in package.texts()? {
            match holders.iter_mut().find(|(known, _)| *known == text) {
                Some((_, names)) => names.push(name.clone()),
                None => holders.push((text, vec![name.clone()])),
            }
        }
    }

    for (text, names) in holders {
        writeln!(written, "{}\n{}\n\n{text}", "=".repeat(80), names.join(", "))?;
    }

    Ok(written)
}
