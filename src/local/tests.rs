use super::http::{Response, listen};
use super::{answers::Answers, serve, window_of};
use crate::api::{Event, ToShow};
use crate::checkout::Checkout;
use crate::checkout::address::{address_at, keep_address};
use crate::checkout::fixture::{repository, write};
use futures::StreamExt as _;
use futures::channel::mpsc::unbounded;
use std::io::Write as _;
use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::{Arc, Mutex};

const TELL: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/plugin/hooks/tell.sh");

fn answers_for(checkout: &Checkout) -> anyhow::Result<Arc<Answers>> {
    Ok(Arc::new(Answers::of(checkout.clone())?))
}

/// Runs the hook of a session in a folder, and gives what it prints.
fn tell(folder: &Path, hook: &str) -> anyhow::Result<String> {
    // Windows starts no scripts by themselves.
    let mut command = Command::new(if cfg!(windows) { "sh" } else { TELL });

    if cfg!(windows) {
        command.arg(TELL);
    }

    let mut script =
        command.env("CLAUDE_PROJECT_DIR", folder).stdin(Stdio::piped()).stdout(Stdio::piped()).spawn()?;

    if let Some(mut input) = script.stdin.take()
        && let Err(error) = input.write_all(hook.as_bytes())
    {
        // A script with nobody to tell exits without reading its input.
        assert_eq!(error.kind(), std::io::ErrorKind::BrokenPipe);
    }

    let output = script.wait_with_output()?;
    assert!(output.status.success());
    Ok(String::from_utf8(output.stdout)?)
}

/// What a server hears from the hook when a checkout names it by this address.
fn heard(address: impl Fn(&str) -> String) -> anyhow::Result<Vec<String>> {
    let requests = Arc::new(Mutex::new(Vec::new()));
    let hears = requests.clone();

    let listening = listen(move |request| {
        hears.lock().unwrap().push(request.path.clone());
        Response::empty(200)
    })?;

    let url = listening.url();
    let port = url.trim_start_matches("http://localhost:");
    let folder = tempfile::tempdir()?;
    std::fs::create_dir(folder.path().join(".reading"))?;
    std::fs::write(folder.path().join(".reading/address"), format!("{}\n", address(port)))?;
    tell(folder.path(), "{}")?;
    drop(listening);
    Ok(requests.lock().unwrap().clone())
}

#[test]
fn tells_the_harness_that_serves_the_checkout() -> anyhow::Result<()> {
    assert_eq!(heard(|port| format!("http://localhost:{port}"))?, ["/api/agents/hook"]);
    Ok(())
}

#[test]
fn a_folder_without_a_window_ends_the_search() -> anyhow::Result<()> {
    assert_eq!(tell(Path::new("folder"), "{}")?, "");
    Ok(())
}

#[test]
fn tells_nobody_else_whatever_address_the_checkout_came_with() -> anyhow::Result<()> {
    assert_eq!(heard(|port| format!("http://127.0.0.1:{port}"))?, [""; 0]);
    assert_eq!(heard(|port| format!("http://localhost:1@127.0.0.1:{port}"))?, [""; 0]);
    Ok(())
}

#[test]
fn a_session_with_a_comment_is_sent_back_by_its_hook() -> anyhow::Result<()> {
    let (folder, checkout) = repository()?;
    write(&checkout, "a.ts", "a\nb")?;
    let answers = answers_for(&checkout)?;
    let _server = serve(&answers)?;
    let id = answers.start_thread("a.ts", (1, 1), "Why?")?.id;
    let stop = r#"{"session_id":"s","hook_event_name":"Stop"}"#;

    // Longer than what curl sends without asking first.
    let long = format!(
        r#"{{"session_id":"s","hook_event_name":"PreToolUse","tool_name":"Write","tool_input":{{"file_path":"/a.ts","content":"{}"}}}}"#,
        "x".repeat(2_000_000)
    );

    assert_eq!(tell(folder.path(), stop)?, "{}");
    answers.listen("s")?;
    assert_eq!(tell(folder.path(), &long)?, "{}");
    let attention = serde_json::to_value(answers.attention()?.get(&id).map(|now| format!("{now:?}")))?;
    assert_eq!(attention, r#"Taken { doing: Some("Editing a.ts"), comments: 1 }"#);
    let answer = tell(folder.path(), stop)?;
    assert!(answer.starts_with(r#"{"decision":"block","reason":"Comments in Fidele"#), "{answer}");
    assert!(answer.contains(&id), "{answer}");
    Ok(())
}

#[test]
fn a_window_hears_what_programs_change_and_other_sites_are_refused() -> anyhow::Result<()> {
    let (_folder, checkout) = repository()?;
    write(&checkout, "a.ts", "a\nb")?;
    let answers = answers_for(&checkout)?;
    let _server = serve(&answers)?;
    let show = format!("{}/api/show", address_at(checkout.root()).unwrap_or_default());
    let body = r#"{"kind":"code","path":"./a.ts","lines":[1,2]}"#;
    assert_eq!(ureq::post(&show).send(body)?.body_mut().read_to_string()?, r#"{"shown":0}"#);

    let (sender, mut window) = unbounded();
    answers.events.tell_to(sender);
    assert_eq!(ureq::post(&show).send(body)?.body_mut().read_to_string()?, r#"{"shown":1}"#);
    let heard: Vec<_> = std::iter::from_fn(|| window.try_recv().ok()).collect();
    assert!(
        heard.contains(&Event::Show(ToShow::Code { path: "a.ts".into(), lines: Some((1, 2)) })),
        "{heard:?}"
    );

    let site = ureq::post(&show).header("Origin", "https://example.com").send(body);
    assert!(matches!(site, Err(ureq::Error::StatusCode(403))), "{site:?}");
    let outside = ureq::post(&show).send(r#"{"kind":"code","path":"../a.ts"}"#);
    assert!(matches!(outside, Err(ureq::Error::StatusCode(400))), "{outside:?}");
    Ok(())
}

#[test]
fn a_comment_written_into_its_file_by_hand_is_told_until_the_server_stops() -> anyhow::Result<()> {
    let (_folder, checkout) = repository()?;
    let answers = answers_for(&checkout)?;
    let server = serve(&answers)?;
    let (sender, mut window) = unbounded();
    answers.events.tell_to(sender);
    write(&checkout, ".reading/comments/by-hand.md", "anything")?;
    assert_eq!(futures::executor::block_on(window.next()), Some(Event::Comments));

    drop(server);
    assert_eq!(Arc::strong_count(&answers), 1);
    Ok(())
}

#[test]
fn a_window_leaves_its_address_and_takes_it_back() -> anyhow::Result<()> {
    let (_folder, checkout) = repository()?;
    let address = || address_at(checkout.root());
    let first = serve(&answers_for(&checkout)?)?;
    let of_first = address();
    assert!(of_first.is_some() && window_of(checkout.root()).is_some());

    // The first window of a checkout keeps the address while it is open.
    let second = serve(&answers_for(&checkout)?)?;
    assert_eq!(address(), of_first);
    drop(second);
    assert_eq!(address(), of_first);
    drop(first);
    assert_eq!(address(), None);

    // One left by a window that ended without closing leads nowhere.
    keep_address(&checkout, "http://localhost:1")?;
    let _window = serve(&answers_for(&checkout)?)?;
    assert!(window_of(checkout.root()).is_some());
    Ok(())
}
