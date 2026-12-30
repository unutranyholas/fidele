//! What is asked about comments and agents, by the window and by programs of this computer alike.

use super::found::find;
use crate::agents::Agents;
use crate::agents::hook::HookInput;
use crate::api::{AGENT, Attention, BrokenLink, Event, Lines, Message, Status, Thread, ToShow};
use crate::checkout::{Checkout, inside};
use crate::doc_files::Docs;
use crate::events::Events;
use crate::files::files;
use crate::threads::Threads;
use crate::typescript::TypeScript;
use anyhow::Result;
use jiff::Timestamp;
use std::collections::HashMap;
use std::sync::Mutex;
use std::time::Instant;

/// How a reader without a name signs.
const NAMELESS: &str = "You";

pub struct Answers {
    checkout: Checkout,
    threads: Threads,
    agents: Mutex<Agents>,
    /// How the reader signs.
    reader: String,
    pub events: Events,
    pub docs: Docs,
    pub typescript: TypeScript,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Author {
    Reader,
    Agent,
}

impl Answers {
    pub fn of(checkout: Checkout) -> Result<Self> {
        let reader = match checkout.git(&["config", "user.name"]) {
            Ok(name) => name.split_whitespace().next().unwrap_or(NAMELESS).to_owned(),
            // Git fails when nobody told it a name.
            Err(_) => NAMELESS.to_owned(),
        };

        Ok(Self {
            threads: Threads::of(checkout.clone())?,
            docs: Docs::of(checkout.clone()),
            typescript: TypeScript::of(checkout.clone(), files().typescript),
            checkout,
            agents: Mutex::default(),
            reader,
            events: Events::default(),
        })
    }

    pub fn checkout(&self) -> &Checkout {
        &self.checkout
    }

    pub fn comments(&self) -> Result<Vec<Thread>> {
        self.threads.all()
    }

    pub fn start_thread(&self, path: &str, lines: Lines, text: &str) -> Result<Thread> {
        let thread = self.threads.start(&inside(path)?, lines, self.said(text, Author::Reader))?;
        self.events.publish(&Event::Comments);
        Ok(thread)
    }

    pub fn reply(&self, id: &str, text: &str, author: Author) -> Result<Thread> {
        Ok(self.settled(self.threads.reply(id, self.said(text, author))?))
    }

    pub fn set_status(&self, id: &str, status: Status) -> Result<Thread> {
        Ok(self.settled(self.threads.set_status(id, status)?))
    }

    pub fn move_thread(&self, id: &str, path: &str, lines: Lines) -> Result<Thread> {
        let thread = self.threads.place(id, &inside(path)?, lines)?;
        self.events.publish(&Event::Comments);
        Ok(thread)
    }

    /// Of the threads that wait for an answer, by their ids.
    pub fn attention(&self) -> Result<HashMap<String, Attention>> {
        let waiting = self.unanswered()?;
        let agents = self.agents.lock().unwrap();
        let now = Instant::now();
        Ok(waiting.into_iter().map(|thread| (thread.id.clone(), agents.attention(&thread.id, now))).collect())
    }

    /// An agent asks for comments without an answer, again and again until there are some; it has those it was given.
    pub fn listen(&self, session: &str) -> Result<Vec<Thread>> {
        let waiting = self.unanswered()?;
        let ids: Vec<_> = waiting.iter().map(|thread| thread.id.clone()).collect();
        self.with_agents(|agents, now| agents.listens(session, &ids, now));
        Ok(waiting)
    }

    /// Gives why the agent shouldn't stop yet, when it is about to and should go on.
    pub fn hook(&self, hook: &HookInput) -> Option<String> {
        self.with_agents(|agents, now| agents.heard(hook, now))
    }

    /// Time alone changes what agents are thought to do: to be asked for every second.
    pub fn time_passed(&self) {
        self.with_agents(|_, _| ());
    }

    /// Gives how many windows were told to.
    pub fn show(&self, asked: &ToShow) -> Result<usize> {
        let what = find(&self.checkout, asked)?.what;
        Ok(self.events.publish(&Event::Show(what)))
    }

    pub fn broken_links(&self) -> Result<Vec<BrokenLink>> {
        self.docs.broken()
    }

    fn said(&self, text: &str, author: Author) -> Message {
        let author = match author {
            Author::Reader => self.reader.as_str(),
            Author::Agent => AGENT,
        };

        let at = Timestamp::now().strftime("%Y-%m-%dT%H:%M").to_string();
        Message { author: author.to_owned(), at, text: text.to_owned() }
    }

    fn unanswered(&self) -> Result<Vec<Thread>> {
        Ok(self.threads.all()?.into_iter().filter(Thread::is_unanswered).collect())
    }

    fn settled(&self, thread: Thread) -> Thread {
        self.with_agents(|agents, _| agents.settled(&thread.id));
        self.events.publish(&Event::Comments);
        thread
    }

    fn with_agents<T>(&self, act: impl FnOnce(&mut Agents, Instant) -> T) -> T {
        let mut agents = self.agents.lock().unwrap();
        let now = Instant::now();
        let answer = act(&mut agents, now);

        if agents.is_news(now) {
            self.events.publish(&Event::Agents);
        }

        answer
    }
}
