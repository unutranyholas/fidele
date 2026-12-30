//! How smoothly a file or a commit scrolls: `FIDELE_FILE=path cargo run --release --features measure`, or `FIDELE_COMMIT=hash`.

use crate::asked::Asked;
use crate::screen::{Area, Origin};
use crate::workspace::Workspace;
use gpui_kit::*;
use std::time::{Duration, Instant};

const LOADING: Duration = Duration::from_secs(4);
/// Without scrolling first: how often the screen asks for a frame at all.
const STILL: usize = 200;
const SCROLLING: usize = 600;
/// About as fast as a quick flick of a trackpad.
const STEP: Pixels = px(60.);

pub fn start(workspace: Entity<Workspace>, window: &mut Window, cx: &mut App) {
    let asked = match std::env::var("FIDELE_COMMIT") {
        Ok(hash) => Asked::Commit { origin: Origin::Mark { area: Area::Page, key: hash.clone() }, hash },
        Err(_) => {
            let path = std::env::var("FIDELE_FILE").unwrap_or_default();
            Asked::Code { path, lines: None, origin: None }
        }
    };
    workspace.update(cx, |workspace, cx| workspace.answer(None, &asked, window, cx));

    window
        .spawn(cx, async move |cx| {
            cx.background_executor().timer(LOADING).await;
            cx.update(|window, _| {
                watch(
                    Run::new("still", STILL),
                    window,
                    |_, window, _| window.refresh(),
                    |window| {
                        watch(Run::new("scrolling", SCROLLING), window, scroll, |_| {});
                    },
                );
            })
        })
        .detach();
}

struct Run {
    name: &'static str,
    wanted: usize,
    frames: Vec<Duration>,
    before: Instant,
    processor: Duration,
}

impl Run {
    fn new(name: &'static str, wanted: usize) -> Self {
        Self { name, wanted, frames: Vec::new(), before: Instant::now(), processor: processor_time() }
    }

    fn report(mut self) {
        let work = (processor_time() - self.processor) / self.wanted as u32;
        self.frames.sort();
        let at = |share: f32| self.frames[((self.frames.len() - 1) as f32 * share) as usize];

        println!(
            "{}: frame median {:.1?}, 95% {:.1?}, longest {:.1?}; processor {work:.1?} a frame",
            self.name,
            at(0.5),
            at(0.95),
            at(1.),
        );
    }
}

fn watch(
    mut run: Run,
    window: &mut Window,
    each: fn(usize, &mut Window, &mut App),
    then: impl FnOnce(&mut Window) + 'static,
) {
    window.on_next_frame(move |window, cx| {
        let now = Instant::now();
        run.frames.push(now - run.before);
        run.before = now;

        if run.frames.len() == run.wanted {
            let is_last = run.wanted == SCROLLING;
            run.report();
            then(window);

            if is_last {
                cx.quit();
            }

            return;
        }

        each(run.frames.len(), window, cx);
        watch(run, window, each, then);
    });
}

fn scroll(frame: usize, window: &mut Window, cx: &mut App) {
    let direction = if frame < SCROLLING / 2 { -1. } else { 1. };
    let event = ScrollEvent {
        position: point(px(700.), px(400.)),
        delta: ScrollDelta::Pixels(point(px(0.), STEP * direction)),
        ..Default::default()
    };
    window.dispatch_event(PlatformInput::Scroll(event), cx);
}

/// Of all threads, from `ps`: the standard library doesn't tell.
fn processor_time() -> Duration {
    let output = std::process::Command::new("ps")
        .args(["-o", "time=", "-p", &std::process::id().to_string()])
        .output()
        .map(|output| String::from_utf8_lossy(&output.stdout).into_owned())
        .unwrap_or_default();
    let seconds = output
        .trim()
        .split(':')
        .fold(0., |total, part| total * 60. + part.parse::<f64>().unwrap_or_default());

    Duration::from_secs_f64(seconds)
}
