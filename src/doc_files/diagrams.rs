//! Lays Mermaid diagrams out with Pele, Obsidian's renderer, which is JavaScript.

use crate::docs::doc::{Diagram, DiagramAsked};
use anyhow::{Context as _, Result, anyhow};
use rquickjs::{CatchResultExt as _, Context, Ctx, Function, Runtime};
use std::cell::Cell;
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex};
use std::thread::{Builder, JoinHandle};
use std::time::{Duration, Instant};

/// `dist/pele.global.js` of the npm package `pele` 1.13.0. The packaged app has its licence beside.
const PELE: &str = include_str!("../../vendor/pele/pele.global.js");

const DRAW: &str = include_str!("diagrams.js");

/// Large diagrams take milliseconds: one that takes this long would never end.
const PATIENCE: Duration = Duration::from_secs(5);

const MOST_MEMORY: usize = 256 * 1024 * 1024;

/// Of the script; the thread has twice as much.
const STACK: usize = 8 * 1024 * 1024;

/// Pele starts with the first diagram that is asked for.
#[derive(Default)]
pub struct Diagrams(Mutex<Option<Drawing>>);

struct Question {
    asked: String,
    patience: Duration,
    answer: Sender<Result<Diagram>>,
}

/// A thread with Pele, for the engine can't be shared between threads. Dropping it interrupts what is being drawn.
struct Drawing {
    questions: Option<Sender<Question>>,
    is_over: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

struct Pele {
    context: Context,
    /// When what is being drawn is given up.
    deadline: Rc<Cell<Option<Instant>>>,
}

impl Diagrams {
    pub fn draw(&self, asked: &DiagramAsked) -> Result<Diagram> {
        self.draw_within(PATIENCE, asked)
    }

    fn draw_within(&self, patience: Duration, asked: &DiagramAsked) -> Result<Diagram> {
        let (answer, answered) = channel();
        self.ask(Question { asked: serde_json::to_string(asked)?, patience, answer })?;
        answered.recv().context("what draws diagrams has stopped")?
    }

    fn ask(&self, question: Question) -> Result<()> {
        let mut drawing = self.0.lock().unwrap();

        let running = match drawing.take() {
            Some(running) => running,
            None => Drawing::start()?,
        };

        let questions = drawing.insert(running).questions.as_ref();
        let sent = questions.is_some_and(|questions| questions.send(question).is_ok());
        sent.then_some(()).context("what draws diagrams has stopped")
    }
}

impl Drawing {
    fn start() -> Result<Self> {
        let (questions, asked) = channel();
        let is_over = Arc::new(AtomicBool::new(false));
        let is_interrupted = is_over.clone();

        let thread = Builder::new()
            .name("diagrams".to_owned())
            .stack_size(2 * STACK)
            .spawn(move || answer_all(&asked, &is_interrupted))?;

        Ok(Self { questions: Some(questions), is_over, thread: Some(thread) })
    }
}

impl Drop for Drawing {
    fn drop(&mut self) {
        self.is_over.store(true, Ordering::Relaxed);
        drop(self.questions.take());

        if self.thread.take().is_some_and(|thread| thread.join().is_err()) {
            eprintln!("What draws diagrams failed");
        }
    }
}

fn answer_all(questions: &Receiver<Question>, is_over: &Arc<AtomicBool>) {
    let mut pele = None;

    for Question { asked, patience, answer } in questions {
        let drawn = pele.take().map_or_else(|| Pele::start(is_over.clone()), Ok).and_then(|ready: Pele| {
            let drawn = ready.draw(&asked, patience)?;
            // One that was interrupted is in no known state: the next diagram gets another.
            pele = drawn.is_some().then_some(ready);

            Ok(drawn.unwrap_or_else(|| Diagram::Failed {
                problem: "The diagram takes too long to draw".to_owned(),
            }))
        });

        // The window that asked may be closed by now.
        _ = answer.send(drawn);
    }
}

impl Pele {
    fn start(is_over: Arc<AtomicBool>) -> Result<Self> {
        let runtime = Runtime::new()?;
        let deadline = Rc::new(Cell::new(None::<Instant>));
        let until = deadline.clone();
        runtime.set_memory_limit(MOST_MEMORY);
        runtime.set_max_stack_size(STACK);

        runtime.set_interrupt_handler(Some(Box::new(move || {
            is_over.load(Ordering::Relaxed) || until.get().is_some_and(|until| until < Instant::now())
        })));

        let context = Context::full(&runtime)?;

        context.with(|script| {
            [PELE, DRAW].into_iter().try_for_each(|source| {
                script.eval::<(), _>(source).catch(&script).map_err(|problem| anyhow!("{problem}"))
            })
        })?;

        Ok(Self { context, deadline })
    }

    /// None when it took too long.
    fn draw(&self, asked: &str, patience: Duration) -> Result<Option<Diagram>> {
        self.deadline.set(Some(Instant::now() + patience));

        self.context.with(|script| {
            let drawn = call(&script, asked);
            let is_late = self.deadline.take().is_some_and(|until| until < Instant::now());

            match drawn.catch(&script) {
                Ok(drawn) => Ok(Some(serde_json::from_str(&drawn)?)),
                Err(_) if is_late => Ok(None),
                Err(problem) => Err(anyhow!("{problem}")),
            }
        })
    }
}

fn call(script: &Ctx<'_>, asked: &str) -> rquickjs::Result<String> {
    script.globals().get::<_, Function<'_>>("draw")?.call((asked,))
}

#[cfg(test)]
mod tests {
    use super::Diagrams;
    use crate::docs::doc::{Diagram, DiagramAsked};
    use std::time::Duration;

    const CHAIN: &str = "flowchart LR\n  aaaaaaaaaa --> bbbbbbbbbb --> cccccccccc --> dddddddddd";

    const ANY_WIDTH: f32 = 5000.;

    fn asked(text: &str, width: f32, max_width: f32) -> DiagramAsked {
        let letters = "abcd".chars().map(|letter| (letter, [width; 3])).collect();
        DiagramAsked { text: text.to_owned(), font_size: 12., max_width, letters }
    }

    fn width_of(diagram: &Diagram) -> f32 {
        match diagram {
            Diagram::Drawn { width, .. } => *width,
            Diagram::Failed { problem } => panic!("{problem}"),
        }
    }

    #[test]
    fn boxes_are_as_wide_as_their_text_in_the_readers_font() -> anyhow::Result<()> {
        let diagrams = Diagrams::default();
        let narrow = width_of(&diagrams.draw(&asked(CHAIN, 0.5, ANY_WIDTH))?);
        let wide = width_of(&diagrams.draw(&asked(CHAIN, 1., ANY_WIDTH))?);

        // Forty letters, each wider by half of the font's size.
        assert!((wide - narrow - 40. * 0.5 * 12.).abs() < 0.5, "{narrow} {wide}");
        Ok(())
    }

    #[test]
    fn a_diagram_wider_than_its_place_is_laid_out_anew() -> anyhow::Result<()> {
        let diagrams = Diagrams::default();
        assert!(width_of(&diagrams.draw(&asked(CHAIN, 0.5, ANY_WIDTH))?) > 300.);
        assert!(width_of(&diagrams.draw(&asked(CHAIN, 0.5, 300.))?) <= 300.);
        Ok(())
    }

    #[test]
    fn links_to_code_stay_and_text_that_is_no_diagram_says_so_without_ending_the_engine() -> anyhow::Result<()>
    {
        let diagrams = Diagrams::default();
        let failed = diagrams.draw(&asked("nothing", 0.5, ANY_WIDTH))?;
        assert!(
            matches!(&failed, Diagram::Failed { problem } if problem.starts_with("PeleError: ")),
            "{failed:?}"
        );

        let linked = diagrams.draw(&asked(
            "flowchart LR\n  a --> b\n  click a \"code:src/a.ts#a\"",
            0.5,
            ANY_WIDTH,
        ))?;
        assert!(
            matches!(&linked, Diagram::Drawn { svg, .. } if svg.contains(r#"href="code:src/a.ts#a""#)),
            "{linked:?}"
        );
        Ok(())
    }

    #[test]
    fn a_link_is_written_the_same_way_in_every_kind_of_diagram_that_has_them() -> anyhow::Result<()> {
        let diagrams = Diagrams::default();

        for start in ["flowchart LR\n  a --> b", "stateDiagram-v2\n  a --> b", "classDiagram\n  a --> b"] {
            for click in [r#""code:src/a.ts#of<T>""#, r#"href "code:src/a.ts#of<T>""#] {
                let drawn = diagrams.draw(&asked(&format!("{start}\n  click a {click}"), 0.5, ANY_WIDTH))?;

                assert!(
                    matches!(&drawn, Diagram::Drawn { svg, .. } if svg.contains("href=\"code:src/a.ts#of&lt;T")),
                    "{start} {click} {drawn:?}"
                );
            }
        }

        Ok(())
    }

    #[test]
    fn a_diagram_that_takes_too_long_is_given_up_and_the_next_one_is_drawn() -> anyhow::Result<()> {
        let diagrams = Diagrams::default();
        let given_up = diagrams.draw_within(Duration::ZERO, &asked(CHAIN, 0.5, ANY_WIDTH))?;
        assert!(
            matches!(&given_up, Diagram::Failed { problem } if problem.contains("too long")),
            "{given_up:?}"
        );
        assert!(width_of(&diagrams.draw(&asked(CHAIN, 0.5, ANY_WIDTH))?) > 300.);
        Ok(())
    }
}
