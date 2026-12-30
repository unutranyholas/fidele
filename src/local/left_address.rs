//! The window's address in the notes of its checkout, for as long as the window is open.

use super::client::Http;
use crate::checkout::Checkout;
use crate::checkout::address::{address_at, address_file, keep_address};
use anyhow::Result;
use std::path::{Path, PathBuf};

pub struct LeftAddress {
    root: PathBuf,
    url: String,
}

/// Nothing is left when another window of the same checkout answers at its own address.
pub fn leave_address(checkout: &Checkout, url: &str) -> Result<Option<LeftAddress>> {
    if window_of(checkout.root()).is_some() {
        return Ok(None);
    }

    let root = checkout.root().to_owned();
    keep_address(checkout, url)?;
    Ok(Some(LeftAddress { root, url: url.to_owned() }))
}

/// The window that is open on the checkout with this root.
pub fn window_of(root: &Path) -> Option<Http> {
    let window = Http::at(&address_at(root)?);
    let about = window.about().ok()?;
    (Path::new(&about.root) == root).then_some(window)
}

impl LeftAddress {
    fn take_back(&self) -> std::io::Result<()> {
        if address_at(&self.root).as_ref() != Some(&self.url) {
            return Ok(());
        }

        std::fs::remove_file(address_file(&self.root))
    }
}

impl Drop for LeftAddress {
    fn drop(&mut self) {
        if let Err(error) = self.take_back() {
            eprintln!("The address of a closed window stays in {}: {error}", self.root.display());
        }
    }
}
