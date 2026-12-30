//! What TypeScript knows about the checkout: where names lead, where they are used, and the trees of `crate::tree`.

pub mod checker;
#[cfg(test)]
pub mod fixture;
mod process;
pub mod projects;
pub mod syntax;
#[cfg(test)]
mod tests;
mod usages;

pub use usages::DeclaredName;

use crate::api::{Link, Usage};
use crate::checkout::Checkout;
use anyhow::{Result, bail, ensure};
use projects::Projects;
use std::path::PathBuf;
use std::process::Child;
use std::sync::mpsc::{Sender, channel};
use std::sync::{Arc, Mutex};
use std::thread::Builder;
use usages::Search;

type Question = Box<dyn FnOnce(&mut Asked) + Send>;

/// Code nested deeper than a usual stack takes is rare, but one such file would end the app.
const STACK: usize = 64 << 20;

/// Answers one question at a time on a thread of its own, in the order they were asked. TypeScript's program starts
/// with the first of them, and ends when this is dropped.
pub struct TypeScript {
    checkout: Checkout,
    program: PathBuf,
    questions: Mutex<Option<Sender<Question>>>,
    running: Arc<Mutex<Running>>,
}

/// TypeScript's program, as those see it who don't wait for the thread that asks it.
#[derive(Default)]
enum Running {
    #[default]
    No,
    Started(Arc<Mutex<Child>>),
    Stopped,
}

impl TypeScript {
    /// `program` is TypeScript's own, with its `lib.*.d.ts` files beside it.
    pub fn of(checkout: Checkout, program: PathBuf) -> Self {
        Self { checkout, program, questions: Mutex::default(), running: Arc::default() }
    }

    pub fn links(&self, path: &str) -> Result<Vec<Link>> {
        let path = path.to_owned();
        self.ask(move |projects| projects.links_of(&path))
    }

    pub fn usages(&self, of: DeclaredName) -> Result<Vec<Usage>> {
        let declaring = of.path.clone();
        let search = Arc::new(Mutex::new(Search::of(of)));

        let look_from = |file: String| {
            let search = search.clone();
            self.ask(move |projects| search.lock().unwrap().look_from(&file, projects))
        };

        look_from(declaring)?;
        let next = |at| search.lock().unwrap().name(at).map(ToOwned::to_owned);
        let mut at = 0;

        while let Some(name) = next(at) {
            for file in self.checkout.files_with(&name)? {
                look_from(file)?;
            }

            at += 1;
        }

        Ok(search.lock().unwrap().found())
    }

    /// Tells of files that were edited, made or deleted. It doesn't wait: what is asked after this is answered after
    /// TypeScript has taken them in.
    pub fn changed(&self, paths: Vec<String>) {
        let mut questions = self.questions.lock().unwrap();

        // What isn't started will read them as they are, and so will what comes after a thread that failed.
        if let Some(to) = &*questions
            && to.send(Box::new(move |asked| asked.take_in(&paths))).is_err()
        {
            *questions = None;
        }
    }

    /// Ends TypeScript's program, whatever it is doing: who waits for an answer gets an error. Nothing starts it again.
    pub fn stop(&self) {
        let running = std::mem::replace(&mut *self.running.lock().unwrap(), Running::Stopped);

        if let Running::Started(program) = running
            && let Err(error) = program.lock().unwrap().kill()
        {
            eprintln!("TypeScript can't be stopped: {error}");
        }
    }

    /// Asked once more when TypeScript's program ends on the way.
    pub fn ask<T: Send + 'static>(
        &self,
        question: impl Fn(&Projects) -> Result<T> + Send + 'static,
    ) -> Result<T> {
        self.put(move |asked| {
            let answer = question(asked.projects()?);

            if answer.is_err() && asked.is_broken() { question(asked.projects()?) } else { answer }
        })
    }

    fn put<T: Send + 'static>(
        &self,
        question: impl FnOnce(&mut Asked) -> Result<T> + Send + 'static,
    ) -> Result<T> {
        let (answer, answered) = channel();

        self.send(Box::new(move |asked| {
            // Whoever asked waits below.
            _ = answer.send(question(asked));
        }))?;

        if let Ok(answer) = answered.recv() {
            return answer;
        }

        // Its thread is ending, but may still take questions that it won't answer.
        *self.questions.lock().unwrap() = None;
        bail!("A question to TypeScript failed; the log says why")
    }

    fn send(&self, mut question: Question) -> Result<()> {
        let mut questions = self.questions.lock().unwrap();

        // A question that failed badly takes its thread with it.
        for _ in 0..2 {
            let to = match questions.take() {
                Some(to) => to,
                None => self.start()?,
            };

            match to.send(question) {
                Ok(()) => {
                    *questions = Some(to);
                    return Ok(());
                }
                Err(unsent) => question = unsent.0,
            }
        }

        bail!("TypeScript's thread doesn't start")
    }

    fn start(&self) -> Result<Sender<Question>> {
        let (sender, questions) = channel::<Question>();
        let (checkout, program) = (self.checkout.clone(), self.program.clone());
        let running = self.running.clone();

        #[cfg_attr(
            dylint_lib = "anti_slopr",
            expect(discarded_join_handle, reason = "it ends by itself once nobody can ask")
        )]
        Builder::new().name("typescript".to_owned()).stack_size(STACK).spawn(move || {
            let mut asked = Asked { checkout, program, running, projects: None };

            for question in questions {
                question(&mut asked);
            }
        })?;

        Ok(sender)
    }
}

impl Drop for TypeScript {
    fn drop(&mut self) {
        self.stop();
    }
}

/// What the thread keeps between questions.
struct Asked {
    checkout: Checkout,
    program: PathBuf,
    running: Arc<Mutex<Running>>,
    projects: Option<Projects>,
}

impl Asked {
    /// Starts TypeScript's program when it isn't running.
    fn projects(&mut self) -> Result<&Projects> {
        if self.is_broken() {
            self.projects = None;
        }

        match &mut self.projects {
            Some(projects) => Ok(projects),
            none => {
                let mut running = self.running.lock().unwrap();
                ensure!(!matches!(*running, Running::Stopped), "TypeScript was stopped");
                let projects = Projects::of(&self.checkout, &self.program)?;
                *running = Running::Started(projects.program());
                Ok(none.insert(projects))
            }
        }
    }

    fn take_in(&mut self, changed: &[String]) {
        if let Some(projects) = &self.projects
            && let Err(error) = projects.changed(changed)
        {
            // Some of what it knows may be old: the next question starts it anew.
            self.projects = None;
            eprintln!("TypeScript starts again after a change: {error:#}");
        }
    }

    fn is_broken(&self) -> bool {
        self.projects.as_ref().is_some_and(Projects::is_broken)
    }
}
