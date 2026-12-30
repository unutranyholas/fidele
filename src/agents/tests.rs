use super::Agents;
use super::hook::HookInput;
use crate::api::Attention;
use std::time::{Duration, Instant};

/// The agents, and a clock that moves only when it is told to.
struct Setup {
    agents: Agents,
    now: Instant,
}

impl Setup {
    fn new() -> Self {
        Self { agents: Agents::default(), now: Instant::now() }
    }

    fn wait(&mut self, seconds: u64) {
        self.now += Duration::from_secs(seconds);
    }

    fn listens(&mut self, threads: &[&str]) {
        let threads: Vec<_> = threads.iter().map(|&thread| thread.to_owned()).collect();
        self.agents.listens("s", &threads, self.now);
    }

    fn hook(&mut self, name: &str, more: &str) -> Option<String> {
        let hook = format!(r#"{{"session_id":"s","hook_event_name":"{name}"{more}}}"#);
        let hook: HookInput = serde_json::from_str(&hook).expect("it is written as Claude Code writes it");
        self.agents.heard(&hook, self.now)
    }

    fn attention(&self, thread: &str) -> Attention {
        self.agents.attention(thread, self.now)
    }
}

const EDIT: &str =
    r#","tool_name":"Edit","tool_input":{"file_path":"/repo/src/month-view.tsx","old_string":"a"}"#;

fn taken(comments: usize, doing: Option<&str>) -> Attention {
    Attention::Taken { doing: doing.map(ToOwned::to_owned), comments }
}

#[test]
fn a_comment_goes_from_sent_to_taken_with_what_the_agent_does_until_it_is_settled() {
    let mut setup = Setup::new();
    assert_eq!(setup.attention("a"), Attention::Unheard);
    setup.listens(&[]);
    assert_eq!(setup.attention("a"), Attention::Sent);
    setup.listens(&["a", "b"]);
    assert_eq!(setup.attention("a"), taken(2, None));
    setup.hook("PreToolUse", EDIT);
    setup.hook("PostToolUse", EDIT);
    assert_eq!(setup.attention("a"), taken(2, Some("Editing month-view.tsx")));
    setup.agents.settled("b");
    assert_eq!(setup.attention("a"), taken(1, Some("Editing month-view.tsx")));
    setup.wait(60);
    assert_eq!(setup.attention("b"), Attention::Unheard);
}

#[test]
fn a_question_for_the_reader_stays_until_the_tool_ran_also_when_its_start_is_heard_late() {
    let mut setup = Setup::new();
    setup.listens(&["a"]);
    setup.hook("PermissionRequest", EDIT);
    setup.hook("PreToolUse", EDIT);
    assert_eq!(setup.attention("a"), Attention::Blocked { why: "Needs your permission".into() });
    setup.wait(60);
    setup.hook("PostToolUse", EDIT);
    assert_eq!(setup.attention("a"), taken(1, Some("Editing month-view.tsx")));
}

#[test]
fn an_agent_that_stops_is_sent_back_once_and_has_dropped_the_comment_when_it_stays_quiet() {
    let mut setup = Setup::new();
    setup.listens(&["a"]);
    assert!(setup.hook("Stop", "").is_some_and(|reason| reason.contains("no reply from you: a.")));
    assert_eq!(setup.hook("Stop", r#","stop_hook_active":true"#), None);
    assert_eq!(setup.attention("a"), taken(1, None));
    setup.wait(10);
    assert_eq!(setup.attention("a"), Attention::Dropped);
    setup.hook("UserPromptSubmit", "");
    assert_eq!(setup.attention("a"), taken(1, None));
    setup.hook("SessionEnd", "");
    assert_eq!(setup.attention("a"), Attention::Unheard);
}

#[test]
fn an_agent_that_forgot_to_listen_is_reminded_once_one_that_never_listened_is_left_alone() {
    let mut setup = Setup::new();
    assert_eq!(setup.hook("Stop", ""), None);
    setup.listens(&[]);
    assert_eq!(setup.hook("Stop", ""), None);
    setup.listens(&["a"]);
    setup.agents.settled("a");
    setup.wait(10);
    assert!(setup.hook("Stop", "").is_some());
    assert_eq!(setup.hook("Stop", ""), None);
    setup.listens(&[]);
    setup.wait(10);
    assert!(setup.hook("Stop", "").is_some());
}

#[test]
fn windows_are_told_when_time_alone_changes_what_they_show() {
    let mut setup = Setup::new();
    setup.listens(&["a"]);
    assert!(setup.agents.is_news(setup.now));
    assert!(!setup.agents.is_news(setup.now));
    setup.wait(10);
    assert!(setup.agents.is_news(setup.now));
}
