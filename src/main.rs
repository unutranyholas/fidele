mod agents;
mod api;
mod app;
mod asked;
mod changes;
mod checkout;
mod choices;
mod cli;
mod code;
mod diffs;
mod doc_files;
mod docs;
mod events;
mod files;
mod local;
mod local_time;
mod look;
mod mark_menu;
#[cfg(feature = "measure")]
mod measure;
mod programs;
mod projects;
mod quick_open;
mod read_slider;
mod reading;
mod screen;
mod server;
mod sidebar;
mod state;
mod threads;
mod title;
mod tuner;
mod typescript;
mod windows;
mod workspace;

use futures::channel::mpsc::unbounded;
use gpui_kit::component::{Theme, ThemeRegistry};
use gpui_kit::*;
use std::process::ExitCode;

/// `fidele [folder]`; under the name `fide` it is the command line.
fn main() -> ExitCode {
    if let Some(code) = cli::run_as_named() {
        return code;
    }

    let folder = std::env::args().nth(1).map(|folder| {
        dunce::canonicalize(&folder).unwrap_or_else(|error| {
            eprintln!("{folder}: {error}");
            folder.into()
        })
    });

    #[cfg(target_os = "macos")]
    draw_thin_letters();
    let mut application = application().with_assets(assets::AllAssets);

    if app::IS_DRIVEN {
        // Without an icon in the Dock; it can have windows all the same.
        application = application.with_windowing(WindowingRequest::Headless);
    }

    application.on_reopen(app::reopen);
    let (asked, folders) = unbounded();

    application.on_open_urls(move |urls| {
        for folder in urls.iter().filter_map(|url| url::Url::parse(url).ok()?.to_file_path().ok()) {
            _ = asked.unbounded_send(folder);
        }
    });

    application.run(move |cx| {
        init(cx);
        workspace::init(cx);
        code::init(cx);
        watch_themes(cx);
        app::start(folder, folders, cx);

        // macOS brings an app it starts to the front, unless an agent asked for it.
        if files::bundle().is_none() && !app::IS_DRIVEN {
            cx.activate(true);
        }
    });

    ExitCode::SUCCESS
}

/// GPUI thickens letters unless this setting is off, and reads it once.
#[cfg(target_os = "macos")]
fn draw_thin_letters() {
    use objc2_foundation::{NSUserDefaults, ns_string};

    NSUserDefaults::standardUserDefaults().setInteger_forKey(0, ns_string!("AppleFontSmoothing"));
}

/// The window takes a saved change to `themes/` at once, without a build.
fn watch_themes(cx: &mut App) {
    // The kit says only that it has read them for the first time.
    cx.observe_global::<ThemeRegistry>(take_themes).detach();

    if let Err(error) = ThemeRegistry::watch_dir(files::files().themes, cx, take_themes) {
        eprintln!("The themes can't be read: {error:#}");
    }
}

fn take_themes(cx: &mut App) {
    look::reload_design();
    look::put_themes(cx);
    Theme::sync_system_appearance(None, cx);
}
