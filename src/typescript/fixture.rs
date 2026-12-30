//! Checkouts of their own for tests that ask the installed TypeScript about them.

use super::TypeScript;
use crate::checkout::Checkout;
use crate::checkout::fixture::{repository, write};
use crate::files;
use anyhow::Result;
use std::path::PathBuf;
use tempfile::TempDir;

const CONFIG: &str = r#"{"compilerOptions": {"strict": true, "jsx": "preserve", "module": "ESNext", "moduleResolution": "bundler", "noEmit": true, "types": []}, "exclude": ["node_modules"]}"#;

pub struct TestCheckout {
    pub checkout: Checkout,
    pub typescript: TypeScript,
    _folder: TempDir,
}

/// The files are written over a `package.json` and a `tsconfig.json`.
pub fn checkout_of(files: &[(&str, &str)]) -> Result<TestCheckout> {
    let (folder, checkout) = repository()?;

    for (path, text) in [("package.json", "{}"), ("tsconfig.json", CONFIG)].iter().chain(files) {
        write(&checkout, path, text)?;
    }

    let typescript = TypeScript::of(checkout.clone(), files::files().typescript);
    Ok(TestCheckout { typescript, checkout, _folder: folder })
}

/// TypeScript's npm package, as `cargo xtask typescript` leaves it.
pub fn package() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("target/typescript/package")
}
