use super::{Watching, watch};
use crate::api::{Event, Link};
use crate::checkout::Checkout;
use crate::checkout::fixture::{commit, repository, write};
use crate::local::answers::Answers;
use futures::channel::mpsc::{UnboundedReceiver, unbounded};
use std::collections::BTreeSet;
use std::sync::Arc;
use std::sync::mpsc::channel;
use std::time::{Duration, Instant};

/// Longer than any change takes to be told.
const PATIENCE: Duration = Duration::from_secs(20);

struct Window {
    answers: Arc<Answers>,
    events: UnboundedReceiver<Event>,
    _watching: Watching,
}

impl Window {
    fn on(checkout: &Checkout) -> anyhow::Result<Self> {
        let answers = Arc::new(Answers::of(checkout.clone())?);
        let (sender, events) = unbounded();
        answers.events.tell_to(sender);
        Ok(Self { _watching: watch(answers.clone())?, answers, events })
    }

    fn next(&mut self) -> Event {
        let end = Instant::now() + PATIENCE;

        loop {
            if let Ok(event) = self.events.try_recv() {
                return event;
            }

            assert!(Instant::now() < end, "nothing more is told");
            std::thread::park_timeout(Duration::from_millis(10));
        }
    }

    fn hears(&mut self, awaited: &Event) {
        while self.next() != *awaited {}
    }

    /// The files it is told of until one of them is this.
    fn files_until(&mut self, last: &str) -> BTreeSet<String> {
        let mut files = BTreeSet::new();

        while !files.contains(last) {
            if let Event::Files { paths } = self.next() {
                files.extend(paths);
            }
        }

        files
    }
}

#[test]
fn a_folder_that_moves_takes_its_files_along() -> anyhow::Result<()> {
    let (folder, checkout) = repository()?;
    write(&checkout, "v1.2/a.ts", "a")?;
    write(&checkout, "v1.2/deep/b.ts", "b")?;
    let mut window = Window::on(&checkout)?;
    std::fs::rename(folder.path().join("v1.2"), folder.path().join("v2.0"))?;

    let files = window.files_until("v2.0/deep/b.ts");
    assert!(
        files.is_superset(&["v1.2/a.ts", "v1.2/deep/b.ts", "v2.0/a.ts"].map(str::to_owned).into()),
        "{files:?}"
    );
    Ok(())
}

#[test]
fn files_come_and_go_with_what_git_ignores_and_builds_are_not_heard() -> anyhow::Result<()> {
    let (_folder, checkout) = repository()?;
    write(&checkout, ".gitignore", "target/\nnode_modules/\nhidden.ts\n")?;
    write(&checkout, "hidden.ts", "")?;
    write(&checkout, "target/old.json", "{}")?;
    let mut window = Window::on(&checkout)?;

    write(&checkout, "target/new.json", "{}")?;
    write(&checkout, "node_modules/x/index.js", "")?;
    write(&checkout, "seen.ts", "")?;
    let files = window.files_until("seen.ts");
    assert!(files.iter().all(|path| !path.contains('/')), "{files:?}");

    write(&checkout, ".gitignore", "target/\nnode_modules/\n")?;
    window.files_until("hidden.ts");
    Ok(())
}

#[test]
fn a_worktree_hears_of_commits_though_its_git_folder_lies_elsewhere() -> anyhow::Result<()> {
    let (_folder, main) = repository()?;
    write(&main, "a.ts", "a")?;
    commit(&main, "start")?;
    let beside = tempfile::tempdir()?;
    let worktree = Checkout::at(dunce::canonicalize(beside.path())?.join("worktree"));
    main.git(&["worktree", "add", "-q", "-b", "other", &worktree.root().to_string_lossy()])?;
    let mut window = Window::on(&worktree)?;

    write(&worktree, "b.ts", "b")?;
    commit(&worktree, "in the worktree")?;
    window.hears(&Event::Commits);

    write(&main, "c.ts", "c")?;
    commit(&main, "in the other one")?;
    window.hears(&Event::Branches);
    Ok(())
}

#[test]
fn docs_and_comments_are_told_apart_from_code() -> anyhow::Result<()> {
    let (_folder, checkout) = repository()?;
    let mut window = Window::on(&checkout)?;
    write(&checkout, ".reading/docs/a.md", "")?;
    window.hears(&Event::Docs);
    write(&checkout, ".reading/comments/a.md", "")?;
    window.hears(&Event::Comments);
    write(&checkout, ".reading/read.ts", "")?;
    write(&checkout, "last.ts", "")?;
    assert_eq!(window.files_until("last.ts"), ["last.ts".to_owned()].into());
    Ok(())
}

#[test]
fn links_asked_for_after_an_event_are_of_the_new_code_and_a_slow_answer_holds_up_no_event()
-> anyhow::Result<()> {
    let (_folder, checkout) = repository()?;
    write(&checkout, "tsconfig.json", "{}")?;
    write(&checkout, "a.ts", "const one = 1;\nexport const two = one;")?;
    let mut window = Window::on(&checkout)?;
    let answers = window.answers.clone();

    let definition = || {
        let links = answers.typescript.links("a.ts")?.into_iter();

        anyhow::Ok(links.rev().find_map(|link| match link {
            Link::Definition { target, .. } => Some(target.line),
            Link::Usages { .. } => None,
        }))
    };

    assert_eq!(definition()?, Some(1));
    let (begin, begun) = channel();
    let (finish, finished) = channel::<()>();

    std::thread::scope(|scope| {
        let asking = scope.spawn(|| {
            answers.typescript.ask(move |_| {
                begin.send(())?;
                Ok(finished.recv()?)
            })
        });

        // Dropped if this fails, so that the one asking doesn't wait for ever.
        let finish = finish;
        begun.recv()?;
        write(&checkout, "a.ts", "\nconst one = 1;\nexport const two = one;")?;
        window.files_until("a.ts");
        write(&checkout, ".reading/docs/a.md", "")?;
        window.hears(&Event::Docs);
        finish.send(())?;
        asking.join().expect("asking doesn't panic")
    })?;

    assert_eq!(definition()?, Some(2));
    Ok(())
}
