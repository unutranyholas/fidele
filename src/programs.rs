//! Other programs that Fidele starts.

use std::ffi::OsStr;
use std::process::Command;

/// One that works out of sight: Windows opens a console for each program an app without one starts.
pub fn quiet(program: impl AsRef<OsStr>) -> Command {
    #[cfg(windows)]
    {
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        let mut command = Command::new(program);
        std::os::windows::process::CommandExt::creation_flags(&mut command, CREATE_NO_WINDOW);
        command
    }

    #[cfg(not(windows))]
    Command::new(program)
}
