//! Sessions of agents that take comments here, and what they do; nothing is kept when Fidele closes.

pub mod hook;

use crate::api::Attention;
use hook::{HookEvent, HookInput};
use std::collections::HashMap;
use std::time::{Duration, Instant};

/// An agent that asks for comments does it every second.
const LISTENS: Duration = Duration::from_secs(5);

/// A comment that comes as a turn ends starts the next one: only an agent that stays quiet has dropped it.
const QUIET: Duration = Duration::from_secs(5);

/// Hooks run side by side: a tool's start can be heard after the question whether it may start.
const TOGETHER: Duration = Duration::from_secs(1);

const NOTHING_LISTENS: &str = "Nothing listens for comments in Fidele now. Start its `comments --wait` in the background again, unless you were asked to stop listening.";

#[derive(Clone)]
enum Phase {
    Working { doing: Option<String> },
    Blocked { why: &'static str, at: Instant, doing: Option<String> },
    Quiet { since: Instant },
}

struct Session {
    listened: Instant,
    /// It listened and stopped, and was told so.
    is_reminded: bool,
    phase: Phase,
}

struct Held {
    thread: String,
    session: String,
}

#[derive(PartialEq, Eq)]
struct Shown {
    is_listened: bool,
    held: Vec<Attention>,
}

/// Every call says what time it is: time alone changes what an agent is thought to do.
#[derive(Default)]
pub struct Agents {
    sessions: HashMap<String, Session>,
    /// Who has which thread, the first one taken first.
    held: Vec<Held>,
    shown: Option<Shown>,
}

impl Agents {
    pub fn attention(&self, thread: &str, now: Instant) -> Attention {
        let holder = self.held.iter().find(|held| held.thread == thread).map(|held| &held.session);

        let Some((id, session)) = holder.and_then(|id| self.sessions.get_key_value(id)) else {
            return if self.is_listened(now) { Attention::Sent } else { Attention::Unheard };
        };

        let taken = |doing| Attention::Taken { doing, comments: self.held_by(id).count() };

        match &session.phase {
            Phase::Blocked { why, .. } => Attention::Blocked { why: (*why).to_owned() },
            Phase::Quiet { since } if now.duration_since(*since) < QUIET => taken(None),
            Phase::Quiet { .. } => Attention::Dropped,
            Phase::Working { doing } => taken(doing.clone()),
        }
    }

    /// A session listens; from now on it has these comments.
    pub fn listens(&mut self, id: &str, threads: &[String], now: Instant) {
        let phase = match self.sessions.remove(id).map(|session| session.phase) {
            Some(Phase::Quiet { .. }) if !threads.is_empty() => Phase::Working { doing: None },
            Some(phase) => phase,
            None => Phase::Working { doing: None },
        };

        self.sessions.insert(id.to_owned(), Session { listened: now, is_reminded: false, phase });

        for thread in threads {
            match self.held.iter_mut().find(|held| held.thread == *thread) {
                Some(held) => id.clone_into(&mut held.session),
                None => self.held.push(Held { thread: thread.clone(), session: id.to_owned() }),
            }
        }
    }

    /// The thread was answered, continued or resolved: nobody has it.
    pub fn settled(&mut self, thread: &str) {
        self.held.retain(|held| held.thread != thread);
    }

    /// Gives why the agent shouldn't stop yet, when it is about to and should go on.
    pub fn heard(&mut self, hook: &HookInput, now: Instant) -> Option<String> {
        let id = hook.session_id.as_str();
        // Hooks run in every session of the checkout; only one that listened takes comments.
        let session = self.sessions.get(id)?;

        if hook.hook_event_name == HookEvent::SessionEnd {
            self.sessions.remove(id);
            self.held.retain(|held| held.session != id);
            return None;
        }

        let is_end = hook.hook_event_name == HookEvent::Stop && !hook.stop_hook_active;
        let unfinished = if is_end { self.unfinished(id, session, now) } else { None };

        let phase = match unfinished {
            Some(_) => Phase::Working { doing: None },
            None => phase_after(hook, &session.phase, now),
        };

        let session = self.sessions.get_mut(id)?;
        session.is_reminded |= unfinished.is_some();
        session.phase = phase;
        unfinished
    }

    /// Whether what windows show of the agents is no longer so since this was last asked.
    pub fn is_news(&mut self, now: Instant) -> bool {
        let shown = Some(Shown {
            is_listened: self.is_listened(now),
            held: self.held.iter().map(|held| self.attention(&held.thread, now)).collect(),
        });

        let is_news = shown != self.shown;
        self.shown = shown;
        is_news
    }

    fn unfinished(&self, id: &str, session: &Session, now: Instant) -> Option<String> {
        let held: Vec<_> = self.held_by(id).collect();

        if !held.is_empty() {
            return Some(format!(
                "Comments in Fidele have no reply from you: {}. Reply to each with its CLI, then start `comments --wait` in the background again.",
                held.join(", ")
            ));
        }

        let has_stopped = now.duration_since(session.listened) >= LISTENS;
        (has_stopped && !session.is_reminded).then(|| NOTHING_LISTENS.to_owned())
    }

    fn held_by(&self, id: &str) -> impl Iterator<Item = &str> {
        self.held.iter().filter(move |held| held.session == id).map(|held| held.thread.as_str())
    }

    fn is_listened(&self, now: Instant) -> bool {
        self.sessions.values().any(|session| now.duration_since(session.listened) < LISTENS)
    }
}

fn phase_after(hook: &HookInput, before: &Phase, now: Instant) -> Phase {
    let doing_before = match before {
        Phase::Working { doing } | Phase::Blocked { doing, .. } => doing.clone(),
        Phase::Quiet { .. } => None,
    };

    match hook.hook_event_name {
        HookEvent::PreToolUse if hook.is_question() => {
            Phase::Blocked { why: "Has a question for you", at: now, doing: doing_before }
        }
        HookEvent::PreToolUse => match before {
            Phase::Blocked { why, at, .. } if now.duration_since(*at) < TOGETHER => {
                Phase::Blocked { why, at: *at, doing: Some(hook.doing()) }
            }
            Phase::Blocked { .. } | Phase::Working { .. } | Phase::Quiet { .. } => {
                Phase::Working { doing: Some(hook.doing()) }
            }
        },
        HookEvent::PermissionRequest => {
            Phase::Blocked { why: "Needs your permission", at: now, doing: Some(hook.doing()) }
        }
        HookEvent::Stop | HookEvent::StopFailure | HookEvent::Interrupt => Phase::Quiet { since: now },
        HookEvent::SessionEnd | HookEvent::Other => Phase::Working { doing: doing_before },
    }
}

#[cfg(test)]
mod tests;
