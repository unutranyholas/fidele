//! Git repositories of their own for tests.

use super::Checkout;
use anyhow::Result;
use tempfile::TempDir;

/// The folder is gone when the first value is dropped.
pub fn repository() -> Result<(TempDir, Checkout)> {
    let folder = tempfile::tempdir()?;
    // Git names a repository by the real path, and a folder for temporary files is behind a link on macOS.
    let checkout = Checkout::at(dunce::canonicalize(folder.path())?);
    checkout.git(&["init", "-q"])?;
    Ok((folder, checkout))
}

pub fn write(checkout: &Checkout, path: &str, text: &str) -> Result<()> {
    let file = checkout.root().join(path);

    if let Some(folder) = file.parent() {
        std::fs::create_dir_all(folder)?;
    }

    Ok(std::fs::write(file, text)?)
}

/// Commits everything in the checkout, and gives the hash.
pub fn commit(checkout: &Checkout, message: &str) -> Result<String> {
    commit_with(checkout, message, &[])
}

pub fn commit_with(checkout: &Checkout, message: &str, flags: &[&str]) -> Result<String> {
    let who = ["-c", "user.name=t", "-c", "user.email=t@t", "-c", "commit.gpgsign=false"];
    checkout.git(&["add", "."])?;
    checkout.git(&[&who, ["commit", "-qm", message].as_slice(), flags].concat())?;
    checkout.hash(&["rev-parse", "HEAD"])
}
