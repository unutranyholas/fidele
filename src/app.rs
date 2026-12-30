//! The app around the windows: its menu, and a window for each repository.

use crate::checkout::Checkout;
use crate::local::answers::Answers;
use crate::local::{self, LocalServer};
use crate::look::tuner::WINDOW;
use crate::look::{title_bar_options, toggle_grid};
use crate::projects::{Project, frame_of, remembered};
use crate::screen::{Layout, Tab, View};
use crate::server::Server;
use crate::state::{Kept, State};
use crate::tuner::Tuner;
use crate::windows::placement::Frame;
use crate::workspace::{Back, Forward, LAYOUT, Workspace, shortcut};
use anyhow::{Context as _, Result};
use futures::StreamExt as _;
use futures::channel::mpsc::UnboundedReceiver;
use gpui_kit::component::{Theme, input};
use gpui_kit::*;
use std::collections::HashSet;
use std::path::{Path, PathBuf};

/// By tests, which see and click windows that aren't on the screen of whoever works at it.
pub const IS_DRIVEN: bool = cfg!(feature = "driver");

actions!(
    fidele,
    [
        OpenFolder,
        CloseWindow,
        Minimize,
        Zoom,
        FullScreen,
        Hide,
        HideOthers,
        ShowAll,
        Quit,
        TuneLook,
        ToggleGrid
    ]
);

#[derive(Clone, PartialEq, Action)]
#[action(namespace = fidele, no_json)]
struct OpenRecent(PathBuf);

const PROJECTS: &str = "projects";
const NEW_WINDOW: Size<Pixels> = size(px(1440.), px(900.));
const ERROR_WINDOW: Size<Pixels> = size(px(480.), px(240.));

/// What a window needs, learnt before it opens.
struct Ready {
    server: Server,
    root: String,
    landing: View,
    local: LocalServer,
}

/// The repository a folder is in.
struct Found {
    root: PathBuf,
    /// The folder from there, with its slash; empty for the root itself.
    under: String,
}

struct Opened {
    /// As it was asked for, maybe one inside the repository.
    folder: PathBuf,
    root: PathBuf,
    window: AnyWindowHandle,
    workspace: Entity<Workspace>,
    /// Stops with the window.
    _local: LocalServer,
}

struct Shell {
    kept: Kept,
    projects: Vec<Project>,
    /// Repositories whose windows are loading.
    opening: HashSet<PathBuf>,
    opened: Vec<Opened>,
    tuner: Option<AnyWindowHandle>,
}

impl Global for Shell {}

/// `folders` are those other programs open the app with, also while it runs.
pub fn start(folder: Option<PathBuf>, mut folders: UnboundedReceiver<PathBuf>, cx: &mut App) {
    let kept = Kept::named("app");
    let projects = kept.get(PROJECTS).unwrap_or_default();
    cx.set_global(Shell { kept, projects, opening: HashSet::new(), opened: Vec::new(), tuner: None });
    bind(cx);
    set_menus(cx);

    cx.on_window_closed(|cx, id| {
        let shell = cx.global_mut::<Shell>();
        shell.opened.retain(|each| each.window.window_id() != id);
        shell.tuner = shell.tuner.filter(|tuner| tuner.window_id() != id);

        // Alone it has nothing to show colours on.
        if shell.opened.is_empty()
            && let Some(tuner) = shell.tuner
        {
            _ = tuner.update(cx, |_, window, _| window.remove_window());
        }
    })
    .detach();

    cx.on_app_quit(|cx| {
        for window in cx.windows() {
            keep_frame(window, cx);
        }

        cx.global_mut::<Shell>().opened.clear();
        async {}
    })
    .detach();

    // What the app is started with is there before it runs.
    let first = folders.try_recv().ok();

    match (folder, first) {
        (Some(folder), _) => open(folder, Focus::Taken, cx),
        (None, Some(folder)) => open(folder, Focus::OfNobody, cx),
        (None, None) => reopen(cx),
    }

    cx.spawn(async move |cx| {
        while let Some(folder) = folders.next().await {
            cx.update(|cx| open(folder, Focus::OfNobody, cx));
        }
    })
    .detach();
}

/// Shows the last project, or asks which one to show.
pub fn reopen(cx: &mut App) {
    if !cx.windows().is_empty() || !cx.global::<Shell>().opening.is_empty() {
        return;
    }

    match cx.global::<Shell>().projects.first() {
        Some(last) if last.folder.exists() => {
            open(last.folder.clone(), Focus::Taken, cx);
        }
        _ => choose_folder(cx),
    }
}

/// Whether a new window takes the keyboard.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Focus {
    Taken,
    /// Only when no window of the app has it: an agent may have asked while the reader types in another one.
    OfNobody,
}

/// The window of a folder's repository, a new one if it has none.
pub fn show_folder(folder: PathBuf, cx: &mut App) {
    open(folder, Focus::Taken, cx);
}

/// Folders shown lately, the last one first.
pub fn projects(cx: &App) -> Vec<PathBuf> {
    cx.try_global::<Shell>()
        .map(|shell| shell.projects.iter().map(|each| each.folder.clone()).collect())
        .unwrap_or_default()
}

fn open(folder: PathBuf, focus: Focus, cx: &mut App) {
    let asked = folder.clone();
    let found = cx.background_spawn(async move { repository_at(&asked) });

    cx.spawn(async move |cx| {
        let found = found.await;

        cx.update(|cx| match found {
            Ok(found) => open_found(folder, found, focus, cx),
            Err(error) => fail(&folder, &error, cx),
        });
    })
    .detach();
}

/// A repository has one window: two would keep what is on screen over each other, and agents reach only one.
fn open_found(folder: PathBuf, Found { root, under }: Found, focus: Focus, cx: &mut App) {
    let shell = cx.global_mut::<Shell>();
    let shown = shell.opened.iter().find(|each| each.root == root);

    let Some((window, workspace)) = shown.map(|each| (each.window, each.workspace.clone())) else {
        if shell.opening.insert(root.clone()) {
            load(folder, Found { root, under }, focus, cx);
        }

        return;
    };

    if !under.is_empty() {
        workspace.update(cx, |workspace, cx| {
            let view = workspace.screen.now().view.clone();
            workspace.show_view(View { tab: Tab::Files, scope: under, ..view }, cx);
        });
    }

    _ = window.update(cx, |_, window, _| window.activate_window());
}

fn load(folder: PathBuf, found: Found, focus: Focus, cx: &mut App) {
    let root = found.root.clone();
    let ready = cx.background_spawn(async move { ready(&found) });

    cx.spawn(async move |cx| {
        let ready = ready.await;

        cx.update(|cx| match ready {
            Ok(ready) => show(folder, ready, focus, cx),
            Err(error) => {
                cx.global_mut::<Shell>().opening.remove(&root);
                fail(&folder, &error, cx);
            }
        });
    })
    .detach();
}

fn repository_at(folder: &Path) -> Result<Found> {
    let told = Checkout::at(folder).git(&["rev-parse", "--show-toplevel", "--show-prefix"]);
    let told = told.with_context(|| format!("{} is not a git repository", folder.display()))?;
    let (root, under) = told.split_once('\n').context("git doesn't tell where the repository is")?;
    Ok(Found { root: root.into(), under: under.trim_end_matches('\n').to_owned() })
}

fn ready(Found { root, under }: &Found) -> Result<Ready> {
    let server = Server::of(Answers::of(Checkout::at(root))?)?;

    Ok(Ready {
        root: server.root(),
        landing: landing(&server, under),
        local: local::serve(server.answers())?,
        server,
    })
}

/// What is shown first in a window that remembers nothing.
fn landing(server: &Server, under: &str) -> View {
    let is_remembered = Kept::of(&server.root()).get::<Layout>(LAYOUT).is_some();

    // A branch that changed nothing has an empty tab.
    let is_on_branch =
        is_remembered || (under.is_empty() && server.branch(None).is_ok_and(|changed| !changed.is_empty()));

    let tab = if is_on_branch { Tab::Changes } else { Tab::Files };
    View { tab, scope: under.to_owned(), ..View::default() }
}

fn show(folder: PathBuf, ready: Ready, focus: Focus, cx: &mut App) {
    let Ready { server, root, landing, local } = ready;
    let frame = frame_of(&cx.global::<Shell>().projects, &folder);
    let title: SharedString = name_of(Path::new(&root)).into();

    let options = WindowOptions {
        window_bounds: Some(match frame {
            Some(frame) => WindowBounds::Windowed(bounds_of(frame)),
            None => WindowBounds::centered(None, NEW_WINDOW, cx),
        }),
        focus: focus == Focus::Taken || cx.active_window().is_none(),
        show: !IS_DRIVEN,
        titlebar: Some(title_bar_options(title)),
        app_owns_titlebar_drag: true,
        app_id: Some("fidele".into()),
        // Scrolling at 30 frames a second, the default on low battery, reads as a slow app.
        low_power_frame_interval: None,
        #[cfg(feature = "measure")]
        inactive_frame_interval: None,
        ..WindowOptions::default()
    };

    let state = State::new(server, Kept::of(&root), cx);

    let opening = open_window(options, cx, move |window, cx| {
        window
            .observe_window_appearance(|window, cx| Theme::sync_system_appearance(Some(window), cx))
            .detach();

        window.on_window_should_close(cx, |window, cx| {
            let handle = window.window_handle();
            // The window is being updated now, and is asked for its frame after that.
            keep_frame_of(handle, window.window_bounds().get_bounds(), cx);
            true
        });

        let workspace = cx.new(|cx| Workspace::new(state, landing, window, cx));
        #[cfg(feature = "measure")]
        crate::measure::start(workspace.clone(), window, cx);
        workspace
    });

    cx.spawn(async move |cx| {
        let opened = opening.await;

        cx.update(|cx| {
            let root = PathBuf::from(root);
            cx.global_mut::<Shell>().opening.remove(&root);
            let (window, workspace) = opened?;

            keep(Project { folder: folder.clone(), frame: None }, cx);

            cx.global_mut::<Shell>().opened.push(Opened { folder, root, window, workspace, _local: local });

            anyhow::Ok(())
        })
    })
    .detach_and_log_err(cx);
}

fn fail(folder: &Path, error: &anyhow::Error, cx: &mut App) {
    let shell = cx.global_mut::<Shell>();
    shell.projects.retain(|each| each.folder != *folder);
    shell.kept.set(PROJECTS, &shell.projects);
    set_menus(cx);

    let message = format!("{} can’t be opened", name_of(folder));
    let detail = format!("{error:#}");
    eprintln!("{message}: {detail}");

    let options = WindowOptions {
        window_bounds: Some(WindowBounds::centered(None, ERROR_WINDOW, cx)),
        show: !IS_DRIVEN,
        ..WindowOptions::default()
    };

    cx.open_window(options, move |window, cx| {
        let answer = window.prompt(PromptLevel::Critical, &message, Some(&detail), &["OK"], cx);

        window
            .spawn(cx, async move |cx| {
                // korsai-ignore[silent-error]: pressed or gone, the window closes after it
                _ = answer.await;
                cx.update(|window, _| window.remove_window())
            })
            .detach_and_log_err(cx);

        cx.new(|_| EmptyView)
    })
    .detach_and_log_err(cx);
}

/// Beside the right edge of the window in front.
fn tune_look(cx: &mut App) {
    if let Some(tuner) = cx.global::<Shell>().tuner {
        _ = tuner.update(cx, |_, window, _| window.activate_window());
        return;
    }

    let Some(front) = cx.active_window().or(cx.global::<Shell>().opened.first().map(|each| each.window))
    else {
        return;
    };

    let Ok(front) = front.update(cx, |_, window, _| window.bounds()) else {
        return;
    };

    let origin = point(front.right() - WINDOW.width - px(24.), front.top() + px(48.));

    let options = WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(Bounds::new(origin, WINDOW))),
        kind: WindowKind::Floating,
        show: !IS_DRIVEN,
        titlebar: Some(TitlebarOptions {
            title: Some("Colours and Sizes".into()),
            ..TitlebarOptions::default()
        }),
        ..WindowOptions::default()
    };

    let opening = open_window(options, cx, |window, cx| cx.new(|cx| Tuner::new(window, cx)));

    cx.spawn(async move |cx| {
        let (window, _) = opening.await?;
        cx.update(|cx| cx.global_mut::<Shell>().tuner = Some(window));
        anyhow::Ok(())
    })
    .detach_and_log_err(cx);
}

fn name_of(folder: &Path) -> String {
    folder.file_name().unwrap_or(folder.as_os_str()).to_string_lossy().into_owned()
}

fn bounds_of(frame: Frame) -> Bounds<Pixels> {
    Bounds { origin: point(px(frame.x), px(frame.y)), size: size(px(frame.width), px(frame.height)) }
}

/// Remembers where a window is.
fn keep_frame(window: AnyWindowHandle, cx: &mut App) {
    if let Ok(bounds) = window.update(cx, |_, window, _| window.window_bounds().get_bounds()) {
        keep_frame_of(window, bounds, cx);
    }
}

fn keep_frame_of(window: AnyWindowHandle, bounds: Bounds<Pixels>, cx: &mut App) {
    let opened = cx.global::<Shell>().opened.iter().find(|each| each.window == window);

    if let Some(folder) = opened.map(|each| each.folder.clone()) {
        let frame = crate::windows::threads::frame_of(bounds);
        keep(Project { folder, frame: Some(frame) }, cx);
    }
}

fn keep(project: Project, cx: &mut App) {
    let shell = cx.global_mut::<Shell>();
    shell.projects = remembered(&shell.projects, project);
    shell.kept.set(PROJECTS, &shell.projects);
    set_menus(cx);
}

pub fn choose_folder(cx: &mut App) {
    let chosen = cx.prompt_for_paths(PathPromptOptions {
        files: false,
        directories: true,
        multiple: false,
        prompt: Some("Choose a folder with a git repository".into()),
    });

    cx.spawn(async move |cx| {
        if let Some(folders) = chosen.await?? {
            cx.update(|cx| {
                for folder in folders {
                    open(folder, Focus::Taken, cx);
                }
            });
        }

        anyhow::Ok(())
    })
    .detach_and_log_err(cx);
}

fn bind(cx: &mut App) {
    let full_screen = if cx.platform_info().is_mac() { "ctrl-cmd-f" } else { "f11" };

    cx.bind_keys([
        shortcut("secondary-o", OpenFolder, None, cx),
        shortcut("secondary-w", CloseWindow, None, cx),
        shortcut("secondary-q", Quit, None, cx),
        shortcut("secondary-m", Minimize, None, cx),
        shortcut("secondary-h", Hide, None, cx),
        shortcut("alt-secondary-h", HideOthers, None, cx),
        shortcut(full_screen, FullScreen, None, cx),
        shortcut("secondary-,", TuneLook, None, cx),
        shortcut("secondary-б", TuneLook, None, cx),
        shortcut("secondary-'", ToggleGrid, None, cx),
        shortcut("secondary-э", ToggleGrid, None, cx),
    ]);

    cx.on_action(|_: &OpenFolder, cx| choose_folder(cx));
    // The window that the key was pressed in can be asked for its place only after that.
    cx.on_action(|_: &TuneLook, cx| cx.defer(tune_look));
    cx.on_action(|_: &ToggleGrid, cx| toggle_grid(cx));

    cx.on_action(|OpenRecent(folder): &OpenRecent, cx| {
        open(folder.clone(), Focus::Taken, cx);
    });

    cx.on_action(|_: &CloseWindow, cx| {
        if let Some(window) = cx.active_window() {
            keep_frame(window, cx);
            _ = window.update(cx, |_, window, _| window.remove_window());
        }
    });

    cx.on_action(|_: &Minimize, cx| in_front(cx, |window| window.minimize_window()));
    cx.on_action(|_: &Zoom, cx| in_front(cx, |window| window.zoom_window()));
    cx.on_action(|_: &FullScreen, cx| in_front(cx, |window| window.toggle_fullscreen()));
    cx.on_action(|_: &Hide, cx| cx.hide());
    cx.on_action(|_: &HideOthers, cx| cx.hide_other_apps());
    cx.on_action(|_: &ShowAll, cx| cx.unhide_other_apps());
    cx.on_action(|_: &Quit, cx| cx.quit());
}

fn in_front(cx: &mut App, act: fn(&Window)) {
    if let Some(window) = cx.active_window() {
        _ = window.update(cx, |_, window, _| act(window));
    }
}

fn set_menus(cx: &App) {
    let recent = cx.global::<Shell>().projects.iter().map(|Project { folder, .. }| {
        MenuItem::action(folder.to_string_lossy().into_owned(), OpenRecent(folder.clone()))
    });

    let recent = Menu::new("Open Recent").items(recent);
    let is_empty = recent.items.is_empty();

    cx.set_menus([
        Menu::new("Fidele").items([
            MenuItem::os_submenu("Services", SystemMenuType::Services),
            MenuItem::separator(),
            MenuItem::action("Hide Fidele", Hide),
            MenuItem::action("Hide Others", HideOthers),
            MenuItem::action("Show All", ShowAll),
            MenuItem::separator(),
            MenuItem::action("Quit Fidele", Quit),
        ]),
        Menu::new("File").items([
            MenuItem::action("Open Folder…", OpenFolder),
            MenuItem::submenu(recent.disabled(is_empty)),
            MenuItem::separator(),
            MenuItem::action("Close Window", CloseWindow),
        ]),
        Menu::new("Edit").items([
            MenuItem::os_action("Undo", input::Undo, OsAction::Undo),
            MenuItem::os_action("Redo", input::Redo, OsAction::Redo),
            MenuItem::separator(),
            MenuItem::os_action("Cut", input::Cut, OsAction::Cut),
            MenuItem::os_action("Copy", input::Copy, OsAction::Copy),
            MenuItem::os_action("Paste", input::Paste, OsAction::Paste),
            MenuItem::os_action("Select All", input::SelectAll, OsAction::SelectAll),
        ]),
        Menu::new("View").items([
            MenuItem::action("Back", Back),
            MenuItem::action("Forward", Forward),
            MenuItem::separator(),
            MenuItem::action("Colours and Sizes…", TuneLook),
            MenuItem::action("Grid of 8 Pixels", ToggleGrid),
            MenuItem::separator(),
            MenuItem::action("Toggle Full Screen", FullScreen),
        ]),
        Menu::new("Window").items([MenuItem::action("Minimize", Minimize), MenuItem::action("Zoom", Zoom)]),
    ]);
}
