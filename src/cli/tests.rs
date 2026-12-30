use super::app::Place;
use super::{Setting, run};
use crate::api::{Event, Run, ToShow};
use crate::checkout::Checkout;
use crate::checkout::address::address_at;
use crate::checkout::fixture::{commit, repository, write};
use crate::local::answers::Answers;
use crate::local::found::short;
use crate::local::{LocalServer, serve};
use futures::channel::mpsc::{UnboundedReceiver, unbounded};
use std::path::Path;
use std::process::ExitCode;
use std::sync::Arc;
use tempfile::TempDir;

struct Printed {
    is_success: bool,
    out: String,
    problems: String,
}

fn fide(folder: &Path, args: &[&str]) -> anyhow::Result<Printed> {
    fide_with(folder, args, |folder, _| anyhow::bail!("nothing opens {}", folder.display()))
}

/// `open` stands for macOS, which would start the app in earnest.
fn fide_with(
    folder: &Path,
    args: &[&str],
    open: fn(&Path, Place) -> anyhow::Result<()>,
) -> anyhow::Result<Printed> {
    let args: Vec<_> = args.iter().map(|&arg| arg.to_owned()).collect();
    let setting = Setting { folder: folder.to_owned(), address: None, session: "s".into(), open };
    let (mut out, mut problems) = (Vec::new(), Vec::new());

    let code = match run(&args, &setting, &mut out, &mut problems) {
        Ok(code) => code,
        Err(error) => {
            problems = format!("{error:#}").into_bytes();
            ExitCode::FAILURE
        }
    };

    Ok(Printed {
        is_success: code == ExitCode::SUCCESS,
        out: String::from_utf8(out)?,
        problems: String::from_utf8(problems)?,
    })
}

/// A window without its screen: what it answers, and what it is told.
struct Window {
    answers: Arc<Answers>,
    events: UnboundedReceiver<Event>,
    _server: LocalServer,
}

impl Window {
    fn on(checkout: &Checkout) -> anyhow::Result<Self> {
        let answers = Arc::new(Answers::of(checkout.clone())?);
        let (sender, events) = unbounded();
        answers.events.tell_to(sender);
        Ok(Self { _server: serve(&answers)?, answers, events })
    }

    fn told(&mut self) -> Vec<Event> {
        let events = std::iter::from_fn(|| self.events.try_recv().ok());
        events.filter(|event| matches!(event, Event::Show(_) | Event::Front)).collect()
    }
}

fn setup() -> anyhow::Result<(TempDir, Checkout, Window)> {
    let (folder, checkout) = repository()?;
    checkout.git(&["config", "user.name", "Ihar T"])?;
    write(&checkout, "src/a.ts", "a\nb\nc")?;
    let window = Window::on(&checkout)?;
    Ok((folder, checkout, window))
}

#[test]
fn an_agent_reads_a_thread_answers_it_moves_it_and_closes_it() -> anyhow::Result<()> {
    let (folder, _, window) = setup()?;
    // The address is found from a folder inside the checkout too.
    let folder = folder.path().join("src");
    let id = window.answers.start_thread("src/a.ts", (2, 2), "Why?")?.id;
    let listed = fide(&folder, &["comments"])?.out;
    assert!(listed.starts_with(&format!("\n# {id} [open] src/a.ts:2-2\n- Ihar (")), "{listed}");
    assert!(listed.ends_with("): Why?\n"), "{listed}");

    let answered = fide(&folder, &["reply", &id, "- because", "--so"])?.out;
    assert!(
        answered.contains("author: 'Claude'") && answered.contains("text: '- because --so'"),
        "{answered}"
    );
    assert!(fide(&folder, &["move", &id, "src/a.ts:3"])?.out.contains("lines: [ 3, 3 ]"));
    assert!(fide(&folder, &["resolve", &id])?.out.contains("status: 'resolved'"));
    assert_eq!(fide(&folder, &["comments"])?.out, "");
    assert!(fide(&folder, &["comments", "--all"])?.out.contains("[resolved] src/a.ts:3-3"));
    assert!(fide(&folder, &["reopen", &id])?.out.contains("status: 'open'"));

    let refused = fide(&folder, &["move", &id, "src/a.ts:9"])?;
    assert_eq!((refused.is_success, refused.problems.as_str()), (false, "src/a.ts has no lines 9-9"));
    Ok(())
}

#[test]
fn waiting_ends_with_the_first_comment_without_an_answer() -> anyhow::Result<()> {
    let (folder, _, window) = setup()?;

    std::thread::scope(|scope| {
        let waiting = scope.spawn(|| fide(folder.path(), &["comments", "--wait"]));
        let id = window.answers.start_thread("src/a.ts", (1, 1), "Why?")?.id;
        let printed = waiting.join().expect("waiting doesn't panic")?;
        assert!(printed.out.starts_with(&format!("\n# {id} [open]")), "{}", printed.out);
        Ok(())
    })
}

#[test]
fn a_wrong_command_fails_with_its_usage_and_a_closed_fidele_with_its_address() -> anyhow::Result<()> {
    let folder = tempfile::tempdir()?;
    let wrong = fide(folder.path(), &["resolve"])?;
    assert!(!wrong.is_success);
    assert!(wrong.out.contains("USAGE\n  fide resolve [flags] <id>\n"), "{}", wrong.out);
    assert_eq!(wrong.problems, "\nERROR\n  Missing required argument: id\n");

    std::fs::create_dir(folder.path().join(".reading"))?;
    std::fs::write(folder.path().join(".reading/address"), "http://localhost:1\n")?;
    let closed = fide(folder.path(), &["comments"])?;
    let address = "Fidele doesn't answer at http://localhost:1";
    assert!(!closed.is_success && closed.problems.starts_with(address), "{}", closed.problems);

    std::fs::remove_file(folder.path().join(".reading/address"))?;
    let closed = fide(folder.path(), &["comments"])?;
    assert_eq!(closed.problems, "Fidele isn't open on this repository: `fide open` opens it");
    Ok(())
}

#[test]
fn a_window_is_told_what_to_show_and_the_agent_what_was_shown() -> anyhow::Result<()> {
    let (folder, checkout, mut window) = setup()?;
    let hash = commit(&checkout, "Add a")?;
    let folder = folder.path().join("src");

    let code = fide(&folder, &["show", "src/a.ts:2"])?;
    assert_eq!((code.is_success, code.out.as_str()), (true, "Shown: src/a.ts:2-2\n"));
    let one = fide(&folder, &["show", "--commit", short(&hash)])?;
    assert_eq!(one.out, format!("Shown: commit {} Add a\n", short(&hash)));

    assert_eq!(
        window.told(),
        [
            Event::Show(ToShow::Code { path: "src/a.ts".into(), lines: Some((2, 2)) }),
            Event::Show(ToShow::Commits(Run::of_one(&hash))),
        ]
    );

    let refused = fide(&folder, &["show", "--branch", "nope"])?;
    assert_eq!((refused.is_success, refused.problems.as_str()), (false, "There is no branch nope"));
    assert_eq!(window.told(), []);
    Ok(())
}

#[test]
fn a_closed_fidele_opens_behind_for_show_and_in_front_for_open() -> anyhow::Result<()> {
    let (folder, checkout) = repository()?;
    write(&checkout, "src/a.ts", "a")?;

    // What isn't there is refused without starting anything.
    let refused = fide(folder.path(), &["show", "b.ts"])?;
    assert_eq!((refused.is_success, refused.problems.as_str()), (false, "There is no file b.ts"));

    let asked = |place: Place| format!("{place:?}");

    for (args, place) in [(["show", "src/a.ts"], Place::Behind), (["open", "src"], Place::Front)] {
        std::thread::scope(|scope| {
            let running = scope.spawn(|| {
                fide_with(folder.path(), &args, |folder, place| {
                    Ok(std::fs::write(folder.join("asked"), format!("{place:?}"))?)
                })
            });

            let folder =
                if place == Place::Front { checkout.root().join("src") } else { checkout.root().into() };

            while std::fs::read_to_string(folder.join("asked")).ok() != Some(asked(place)) {
                std::thread::yield_now();
            }

            let mut window = Window::on(&checkout)?;
            let printed = running.join().expect("the command doesn't panic")?;
            assert!(printed.is_success, "{}", printed.problems);
            assert_eq!(window.told().len(), 1);
            anyhow::Ok(())
        })?;
    }

    Ok(())
}

#[test]
fn waiting_finds_a_window_that_opens_later_at_another_address() -> anyhow::Result<()> {
    let (folder, checkout, first) = setup()?;
    let address = address_at(checkout.root());

    std::thread::scope(|scope| {
        let waiting = scope.spawn(|| fide(folder.path(), &["comments", "--wait"]));
        drop(first);
        assert_eq!(address_at(checkout.root()), None);
        let window = Window::on(&checkout)?;
        assert_ne!(address_at(checkout.root()), address);
        window.answers.start_thread("src/a.ts", (1, 1), "Why?")?;
        assert!(waiting.join().expect("waiting doesn't panic")?.out.contains("Why?"));
        Ok(())
    })
}

#[test]
fn an_address_that_was_given_is_the_only_one_asked() -> anyhow::Result<()> {
    let (_folder, checkout, mut window) = setup()?;
    let elsewhere = tempfile::tempdir()?;

    let setting = Setting {
        folder: elsewhere.path().to_owned(),
        address: address_at(checkout.root()),
        session: String::new(),
        open: |_, _| anyhow::bail!("nothing opens"),
    };

    let mut out = Vec::new();
    let code = run(&["show".to_owned(), "src/a.ts".to_owned()], &setting, &mut out, &mut Vec::new())?;
    assert_eq!(code, ExitCode::SUCCESS);
    assert_eq!(String::from_utf8(out)?, "Shown: src/a.ts\n");
    assert_eq!(window.told().len(), 1);
    Ok(())
}

#[test]
fn docs_are_checked_without_a_window_and_nothing_is_left_in_a_repository_that_has_none() -> anyhow::Result<()>
{
    let (folder, checkout) = repository()?;
    assert_eq!(fide(folder.path(), &["docs"])?.out, "All code links and facts resolve.\n");
    assert!(!checkout.notes().exists());

    write(&checkout, ".reading/docs/01-half.md", "Text\n\n<Code path=>\n")?;
    write(&checkout, ".reading/docs/02-gone.md", "\n<Code path=\"src/gone.ts\" />\n")?;
    let printed = fide(folder.path(), &["docs"])?.out;
    let lines: Vec<_> = printed.lines().collect();
    assert!(
        matches!(&*lines, [half, "02-gone.md:2 src/gone.ts: file is gone"] if half.starts_with("01-half.md:3 ")),
        "{printed}"
    );
    Ok(())
}
