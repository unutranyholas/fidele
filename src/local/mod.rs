//! What programs of this computer are answered while a checkout is shown: the command line, and the hooks of agents.

pub mod answers;
pub mod client;
pub mod found;
mod http;
mod left_address;
mod origin;
mod routes;

use crate::changes::{Watching, watch};
use answers::Answers;
use anyhow::Result;
use http::{Listening, listen};
use left_address::{LeftAddress, leave_address};
use std::sync::Arc;
use std::sync::mpsc::{RecvTimeoutError, Sender, channel};
use std::thread::JoinHandle;
use std::time::Duration;

pub use left_address::window_of;

/// Stops when it is dropped, and takes its address back first.
pub struct LocalServer {
    /// The first to go: the others wait for answers that were begun.
    _stopping: Stopping,
    _address: Option<LeftAddress>,
    _watching: Watching,
    _ticking: Ticking,
    _listening: Listening,
}

pub fn serve(answers: &Arc<Answers>) -> Result<LocalServer> {
    // Agents write docs there.
    answers.docs.make_folder()?;
    let asked = answers.clone();
    let listening = listen(move |request| routes::answer(&asked, request))?;

    Ok(LocalServer {
        _stopping: Stopping(answers.clone()),
        _address: leave_address(answers.checkout(), &listening.url())?,
        _watching: watch(answers.clone())?,
        _ticking: Ticking::of(answers.clone()),
        _listening: listening,
    })
}

/// Ends TypeScript with the window, also in the middle of a long answer.
struct Stopping(Arc<Answers>);

impl Drop for Stopping {
    fn drop(&mut self) {
        self.0.typescript.stop();
    }
}

/// Tells the answers every second that time passed.
struct Ticking {
    /// The thread ends once this is gone.
    going: Option<Sender<()>>,
    thread: Option<JoinHandle<()>>,
}

impl Ticking {
    fn of(answers: Arc<Answers>) -> Self {
        let (going, stopped) = channel::<()>();

        let thread = std::thread::spawn(move || {
            while stopped.recv_timeout(Duration::from_secs(1)) == Err(RecvTimeoutError::Timeout) {
                answers.time_passed();
            }
        });

        Self { going: Some(going), thread: Some(thread) }
    }
}

impl Drop for Ticking {
    fn drop(&mut self) {
        drop(self.going.take());

        if self.thread.take().is_some_and(|thread| thread.join().is_err()) {
            eprintln!("The clock of the agents failed");
        }
    }
}

#[cfg(test)]
mod tests;
