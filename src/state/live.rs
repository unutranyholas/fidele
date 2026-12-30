//! An answer of the server that is asked for again when something changes.

use anyhow::Result;
use gpui_kit::{AppContext as _, Context};
use std::sync::Arc;

type Ask<T> = Arc<dyn Fn() -> Result<T> + Send + Sync>;

/// One request runs at a time; of those asked for meanwhile only one more runs, after it.
pub struct Live<T> {
    ask: Ask<T>,
    answer: Option<T>,
    /// Goes up with each new question: the answer to an older one doesn't count.
    question: usize,
    is_running: bool,
    is_stale: bool,
}

impl<T: PartialEq + Send + 'static> Live<T> {
    pub fn new(ask: impl Fn() -> Result<T> + Send + Sync + 'static) -> Self {
        Self { ask: Arc::new(ask), answer: None, question: 0, is_running: false, is_stale: false }
    }

    /// None until the first answer.
    pub fn get(&self) -> Option<&T> {
        self.answer.as_ref()
    }

    /// Another question, not asked yet: the answer to the last one is forgotten.
    pub fn set(&mut self, ask: impl Fn() -> Result<T> + Send + Sync + 'static, cx: &mut Context<Self>) {
        self.ask = Arc::new(ask);
        self.question += 1;
        self.answer = None;
        cx.notify();
    }

    pub fn reload(&mut self, cx: &mut Context<Self>) {
        if self.is_running {
            self.is_stale = true;
            return;
        }

        self.is_running = true;
        let (ask, question) = (self.ask.clone(), self.question);

        cx.spawn(async move |this, cx| {
            let answer = cx.background_spawn(async move { ask() }).await;

            this.update(cx, |this, cx| {
                this.is_running = false;

                if question == this.question {
                    this.take(answer, cx);
                }

                if std::mem::take(&mut this.is_stale) {
                    this.reload(cx);
                }
            })
        })
        .detach();
    }

    fn take(&mut self, answer: Result<T>, cx: &mut Context<Self>) {
        match answer {
            Ok(answer) if self.answer.as_ref() != Some(&answer) => {
                self.answer = Some(answer);
                cx.notify();
            }
            Ok(_) => {}
            Err(error) => eprintln!("{error:#}"),
        }
    }
}
