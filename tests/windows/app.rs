use crate::driver::App;
use crate::fidele::{PATH, address_in, expect, expect_so};
use crate::repository::write_repository;
use anyhow::Result;
use std::ffi::{OsStr, OsString};
use std::process::Command;

#[test]
fn a_folder_is_answered_for_while_its_window_is_open_and_is_shown_again_at_the_next_start() -> Result<()> {
    let folder = tempfile::tempdir()?;
    let place = dunce::canonicalize(folder.path())?;
    let root = place.join("repository");
    write_repository(&root, &[])?;

    let env: [(&str, OsString); 3] = [
        ("PATH", PATH.into()),
        ("FIDELE_DATA", place.join("data").into()),
        ("HARNESS_READ", place.join("read").into()),
    ];

    let is_served = || {
        let Some(address) = address_in(&root) else {
            return Ok(false);
        };

        let options = ["--silent", "--fail", "--output", "/dev/null"];
        Ok(Command::new("curl").args(options).arg(format!("{address}/api/about")).status()?.success())
    };

    // TypeScript's own program, by its command.
    let reads_code = || {
        let command = format!("tsc --api --cwd {}", root.display());
        Ok(Command::new("pgrep").args(["-f", &command]).output()?.status.success())
    };

    for is_first in [true, false] {
        let inside = root.join("src");
        let args: &[&OsStr] = if is_first { &[inside.as_os_str()] } else { &[] };
        let app = App::start(args, env.clone())?;
        expect(&1, || Ok(app.find("role:tree-item label:apple.ts")?.len()))?;
        expect_so("the folder is served", is_served)?;

        if is_first {
            // Names in code lead to definitions, which only TypeScript knows.
            assert!(!reads_code()?);
            app.run("click role:tree-item label:apple.ts")?;
        }

        expect_so("TypeScript reads the code", reads_code)?;
        app.quit()?;
        assert_eq!(address_in(&root), None);
        expect(&false, reads_code)?;
    }

    Ok(())
}
