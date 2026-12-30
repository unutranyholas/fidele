//! Where the files lie that Fidele reads while it runs: inside the packaged app, or in the sources it was built from.

use crate::app::IS_DRIVEN;
use std::path::{Path, PathBuf};

const TSC: &str = if cfg!(windows) { "tsc.exe" } else { "tsc" };

pub struct Files {
    /// Colours, fonts and sizes.
    pub themes: PathBuf,
    /// TypeScript's own program, with its `lib.*.d.ts` files beside it. `cargo xtask typescript` fetches it.
    pub typescript: PathBuf,
}

/// The app reads its look from the sources too, where they are, so that what is chosen in it stays after the next build.
/// `FIDELE_THEMES` puts the look elsewhere, for tests.
pub fn files() -> Files {
    let sources = own_themes();

    let mut files =
        std::env::current_exe().ok().and_then(|program| packaged(&program)).unwrap_or_else(|| Files {
            themes: sources.clone(),
            typescript: Path::new(env!("CARGO_MANIFEST_DIR")).join("target/typescript/lib").join(TSC),
        });

    if let Some(elsewhere) = std::env::var_os("FIDELE_THEMES") {
        files.themes = elsewhere.into();
    } else if sources.is_dir() {
        files.themes = sources;
    }

    files
}

fn own_themes() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("themes")
}

/// Not inside an app without its sources, whose signature a change would break, nor by a test that forgot its own copy.
pub fn can_save_look() -> bool {
    std::env::var_os("FIDELE_THEMES").is_some() || (!IS_DRIVEN && files().themes == own_themes())
}

/// The Mac app this program is in, also under another name of it; nothing for one built from the sources.
pub fn bundle() -> Option<PathBuf> {
    if !cfg!(target_os = "macos") {
        return None;
    }

    let program = std::env::current_exe().and_then(dunce::canonicalize).ok()?;
    let app = program.ancestors().nth(3)?;
    packaged(&program).map(|_| app.to_owned())
}

/// Laid out by `xtask/src/bundle.rs`.
fn packaged(program: &Path) -> Option<Files> {
    let folder = program.parent()?;

    let resources =
        if cfg!(target_os = "macos") { folder.parent()?.join("Resources") } else { folder.join("resources") };

    let typescript = resources.join("typescript/lib").join(TSC);
    typescript.is_file().then(|| Files { themes: resources.join("themes"), typescript })
}
