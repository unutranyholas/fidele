//! Where a checkout is served: the command line and the agents' hooks read it from its notes.

use super::Checkout;
use crate::programs::quiet;
use anyhow::{Context as _, Result, bail};
use std::fs::OpenOptions;
use std::io::Write as _;
use std::path::{Path, PathBuf};

const ADDRESS: &str = ".reading/address";

/// Where the checkout was served last, when a folder is the root of one that was. The file may have come with someone
/// else's repository: only an address of this computer is taken from it.
pub fn address_at(root: &Path) -> Option<String> {
    let address = std::fs::read_to_string(address_file(root)).ok()?;
    let port = address.trim().strip_prefix("http://localhost:")?;
    let is_port = !port.is_empty() && port.bytes().all(|digit| digit.is_ascii_digit());
    is_port.then(|| address.trim().to_owned())
}

pub fn address_file(root: &Path) -> PathBuf {
    root.join(ADDRESS)
}

/// Leaves the address in the checkout's notes, which git is told to ignore before they are there.
pub fn keep_address(checkout: &Checkout, url: &str) -> Result<()> {
    if !is_ignored(checkout)? {
        ignore(checkout)?;
    }

    std::fs::create_dir_all(checkout.notes())?;
    std::fs::write(address_file(checkout.root()), format!("{url}\n"))?;
    Ok(())
}

fn ignore(checkout: &Checkout) -> Result<()> {
    let told = checkout.git(&["rev-parse", "--path-format=absolute", "--git-path", "info/exclude"])?;
    let file = Path::new(told.trim());
    std::fs::create_dir_all(file.parent().context("git keeps no list of its own")?)?;
    OpenOptions::new().append(true).create(true).open(file)?.write_all(b"\n/.reading/\n")?;
    Ok(())
}

fn is_ignored(checkout: &Checkout) -> Result<bool> {
    let asked = quiet("git")
        .args(["check-ignore", "--quiet", ".reading/"])
        .current_dir(checkout.root())
        .output()
        .context("git can't be started")?;

    match asked.status.code() {
        Some(0) => Ok(true),
        Some(1) => Ok(false),
        _ => bail!("{}", String::from_utf8_lossy(&asked.stderr).trim()),
    }
}

#[cfg(test)]
mod tests {
    use super::{address_at, keep_address};
    use crate::checkout::fixture::{repository, write};

    #[test]
    fn leaves_the_address_where_the_cli_looks_out_of_gits_sight_and_once() -> anyhow::Result<()> {
        let (folder, checkout) = repository()?;
        let exclude = folder.path().join(".git/info/exclude");
        let before = std::fs::read_to_string(&exclude)?;
        keep_address(&checkout, "http://localhost:1")?;
        keep_address(&checkout, "http://localhost:2")?;

        assert_eq!(std::fs::read_to_string(folder.path().join(".reading/address"))?, "http://localhost:2\n");
        assert_eq!(address_at(folder.path()).as_deref(), Some("http://localhost:2"));
        assert_eq!(checkout.git(&["status", "--porcelain", "--", ".reading"])?, "");
        assert_eq!(std::fs::read_to_string(exclude)?, format!("{before}\n/.reading/\n"));
        Ok(())
    }

    #[test]
    fn an_address_that_came_with_the_repository_leads_to_no_other_computer() -> anyhow::Result<()> {
        let (folder, checkout) = repository()?;

        for elsewhere in ["http://example.com:80", "http://localhost:1@example.com", "http://localhost:", ""]
        {
            write(&checkout, ".reading/address", elsewhere)?;
            assert_eq!(address_at(folder.path()), None, "{elsewhere}");
        }

        Ok(())
    }

    #[test]
    fn leaves_gits_own_list_alone_when_the_repository_ignores_the_notes_itself() -> anyhow::Result<()> {
        let (folder, checkout) = repository()?;
        let exclude = folder.path().join(".git/info/exclude");
        let before = std::fs::read_to_string(&exclude)?;
        write(&checkout, ".gitignore", ".reading\n")?;
        keep_address(&checkout, "http://localhost:1")?;

        assert_eq!(std::fs::read_to_string(exclude)?, before);
        Ok(())
    }
}
