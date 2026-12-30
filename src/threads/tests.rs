use super::Threads;
use crate::api::{AGENT, Message, Status};
use crate::checkout::Checkout;
use crate::checkout::fixture::{repository, write};
use tempfile::TempDir;

fn message() -> Message {
    Message { author: "Ihar".into(), at: "2026-12-21T10:00".into(), text: "Why?\n\nTwo paragraphs.".into() }
}

fn setup() -> anyhow::Result<(TempDir, Checkout, Threads)> {
    let (folder, checkout) = repository()?;
    write(&checkout, "a.ts", "a\nb\nc\nd")?;
    let threads = Threads::of(checkout.clone())?;
    Ok((folder, checkout, threads))
}

#[test]
fn a_thread_follows_its_lines_when_code_is_added_above_them() -> anyhow::Result<()> {
    let (_folder, checkout, threads) = setup()?;
    let started = threads.start("a.ts", (2, 3), message())?;
    write(&checkout, "a.ts", "new\nnew\na\nb\nc\nd")?;
    let all = threads.all()?;

    assert_eq!(all.len(), 1);
    assert_eq!((&all[0].id, all[0].lines, all[0].lost), (&started.id, (4, 5), false));
    Ok(())
}

#[test]
fn it_says_the_lines_are_gone_and_finds_them_again_when_they_return() -> anyhow::Result<()> {
    let (_folder, checkout, threads) = setup()?;
    threads.start("a.ts", (2, 2), message())?;

    let place =
        || threads.all().map(|all| all.iter().map(|each| (each.lines, each.lost)).collect::<Vec<_>>());

    write(&checkout, "a.ts", "a\nc")?;
    assert_eq!(place()?, [((2, 2), true)]);
    write(&checkout, "a.ts", "a\nx\nb\nc")?;
    assert_eq!(place()?, [((3, 3), false)]);
    Ok(())
}

#[test]
fn it_moves_to_another_file_and_follows_the_code_there() -> anyhow::Result<()> {
    let (_folder, checkout, threads) = setup()?;
    let id = threads.start("a.ts", (2, 2), message())?.id;
    write(&checkout, "a.ts", "a\nc")?;
    write(&checkout, "b.ts", "x\nexport b")?;
    threads.place(&id, "b.ts", (2, 2))?;
    write(&checkout, "b.ts", "new\nx\nexport b")?;
    let all = threads.all()?;

    assert_eq!(all.len(), 1);
    assert_eq!((all[0].path.as_str(), all[0].lines, all[0].lost), ("b.ts", (3, 3), false));
    assert_eq!(all[0].messages, [message()]);
    let refused = threads.place(&id, "b.ts", (9, 9)).expect_err("the file has three lines");
    assert!(refused.to_string().contains("no lines 9-9"), "{refused}");
    Ok(())
}

#[test]
fn messages_with_blank_lines_come_back_from_the_file_as_they_were() -> anyhow::Result<()> {
    let (_folder, checkout, threads) = setup()?;
    let id = threads.start("a.ts", (1, 1), message())?.id;
    let answer = Message { author: "Claude".into(), at: "2026-12-21T10:05".into(), text: "Because.".into() };
    threads.reply(&id, answer.clone())?;
    let file = std::fs::read_to_string(checkout.notes().join(format!("comments/{id}.md")))?;

    assert!(file.contains("### Claude · 2026-12-21T10:05"), "{file}");
    assert_eq!(threads.all()?[0].messages, [message(), answer]);
    Ok(())
}

#[test]
fn a_readers_reply_opens_a_resolved_thread_again_the_agents_doesnt() -> anyhow::Result<()> {
    let (_folder, _, threads) = setup()?;
    let id = threads.start("a.ts", (1, 1), message())?.id;
    threads.set_status(&id, Status::Resolved)?;

    let agents = Message { author: AGENT.into(), ..message() };
    assert_eq!(threads.reply(&id, agents)?.status, Status::Resolved);
    assert_eq!(threads.reply(&id, message())?.status, Status::Open);
    Ok(())
}

#[test]
fn answers_given_at_the_same_moment_are_all_kept() -> anyhow::Result<()> {
    let (_folder, _, threads) = setup()?;
    let id = threads.start("a.ts", (1, 1), message())?.id;
    let mut texts: Vec<_> = (0..20).map(|index| format!("answer {index}")).collect();

    std::thread::scope(|scope| {
        let replies: Vec<_> = texts
            .iter()
            .map(|text| scope.spawn(|| threads.reply(&id, Message { text: text.clone(), ..message() })))
            .collect();

        replies.into_iter().try_for_each(|reply| reply.join().expect("a reply doesn't panic").map(|_| ()))
    })?;

    let mut kept: Vec<_> = threads.all()?[0].messages.iter().skip(1).map(|each| each.text.clone()).collect();
    kept.sort_unstable();
    texts.sort_unstable();
    assert_eq!(kept, texts);
    Ok(())
}

#[test]
fn a_file_that_cant_be_read_is_left_out_of_the_list() -> anyhow::Result<()> {
    let (_folder, checkout, threads) = setup()?;
    let id = threads.start("a.ts", (1, 1), message())?.id;
    write(&checkout, ".reading/comments/broken.md", "---\npath: [\n---\n")?;
    write(&checkout, ".reading/comments/empty.md", "")?;

    let ids: Vec<_> = threads.all()?.into_iter().map(|each| each.id).collect();
    assert_eq!(ids, [id]);
    Ok(())
}

#[test]
fn no_id_leads_out_of_the_folder_with_threads() -> anyhow::Result<()> {
    let (_folder, checkout, threads) = setup()?;
    let id = threads.start("a.ts", (1, 1), message())?.id;
    let file = checkout.notes().join(format!("comments/{id}.md"));
    let source = std::fs::read_to_string(&file)?;
    write(&checkout, ".reading/outside.md", &source)?;

    for wrong in ["../outside", "", ".", "/etc/hosts", "a/../../outside", ".hidden"] {
        let refused = threads.set_status(wrong, Status::Resolved).expect_err("it names no thread");
        assert_eq!(refused.to_string(), format!("{wrong} is not a thread"));
    }

    // An id in the file itself leads nowhere either.
    std::fs::write(&file, source.replace(&format!("id: {id}"), "id: ../outside"))?;
    assert_eq!(threads.set_status(&id, Status::Resolved)?.id, id);
    assert_eq!(std::fs::read_to_string(checkout.notes().join("outside.md"))?, source);
    Ok(())
}

#[test]
fn threads_are_listed_by_path_as_the_page_orders_it() -> anyhow::Result<()> {
    let (_folder, _, threads) = setup()?;

    for path in ["src/b.ts", "src/A.ts", "src/a/b.ts", "src/a.ts", "src/a-b.ts"] {
        threads.start(path, (1, 1), message())?;
    }

    let paths: Vec<_> = threads.all()?.into_iter().map(|each| each.path).collect();
    assert_eq!(paths, ["src/a-b.ts", "src/a.ts", "src/A.ts", "src/a/b.ts", "src/b.ts"]);
    Ok(())
}
