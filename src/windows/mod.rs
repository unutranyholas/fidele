//! Windows over the page: their frames, how they are dragged, and the threads to what they were opened from.

pub mod body;
mod mark_read;
pub mod note_window;
pub mod placement;
pub mod threads;

use self::body::Body;
use crate::api::Lines;
use crate::look;
use crate::screen::{Content, Origin, Panel, PanelId};
use crate::sidebar::UNCOMMITTED;
use crate::workspace::Workspace;
use gpui_kit::component::IconName;
use gpui_kit::*;
pub use mark_read::{MarkRead, read_button};
use placement::{Extent, Frame, Grip, Side};
use threads::{Tie, thread, thread_end};

pub struct Drag {
    id: PanelId,
    grip: Grip,
    from: Point<Pixels>,
    /// The window as it was, and goes back to on Escape.
    before: Frame,
    now: Frame,
}

pub fn lines_label((from, to): Lines) -> String {
    if from == to { format!("Line {from}") } else { format!("Lines {from}–{to}") }
}

pub fn short_hash(hash: &str) -> &str {
    hash.get(..11).unwrap_or(hash)
}

impl Workspace {
    pub fn screen_size(&self) -> Extent {
        self.places.borrow().screen
    }

    fn take(&mut self, id: PanelId, grip: Grip, from: Point<Pixels>, cx: &mut Context<Self>) {
        if let Some(panel) = self.screen.now().find(id) {
            let frame = placement::on_screen(panel.frame, self.screen_size());
            self.drag = Some(Drag { id, grip, from, before: frame, now: frame });
            cx.notify();
        }
    }

    fn drag_to(&mut self, to: Point<Pixels>, cx: &mut Context<Self>) {
        if let Some(drag) = &mut self.drag {
            let by = to - drag.from;
            drag.now = placement::dragged(drag.before, drag.grip, (by.x.into(), by.y.into()));
            cx.notify();
        }
    }

    fn drop_dragged(&mut self, cx: &mut Context<Self>) {
        if let Some(Drag { id, now, .. }) = self.drag.take() {
            self.screen.change(|layout| {
                if let Some(panel) = layout.find_mut(id) {
                    panel.frame = now;
                }
            });

            self.changed(cx);
        }
    }

    /// What a window's thread is tied to: a comment to its lines, wherever they are now, the others to what they were opened from.
    fn tie_of(&self, panel: &Panel, cx: &App) -> Option<Tie> {
        match &panel.content {
            Content::Thread { parent, thread } => {
                let thread = self.state.thread(thread, cx).filter(|thread| !thread.lost)?;
                Some(Tie::Lines { host: parent.clone(), path: thread.path, lines: thread.lines })
            }
            Content::Draft { parent, path, lines } => {
                Some(Tie::Lines { host: parent.clone(), path: path.clone(), lines: *lines })
            }
            Content::Code { .. } | Content::Commits(_) | Content::Uncommitted | Content::Change { .. } => {
                Some(Tie::Origin(match self.screen.now().origin_of(panel)? {
                    Origin::Mark { area, key } => Origin::Mark { key: self.row_in(area, key, cx), area },
                    name @ Origin::Name { .. } => name,
                }))
            }
        }
    }

    fn title(&self, panel: &Panel, cx: &App) -> Div {
        match &panel.content {
            Content::Code { path, lines } => look::path_title(path, lines.map(|(from, _)| from), cx).flex_1(),
            Content::Change { path, branch } => look::path_title(path, None, cx)
                .flex_1()
                .children(branch.clone().map(|branch| look::title("", Some(branch), cx).flex_none().ml_2())),
            Content::Uncommitted => look::title(UNCOMMITTED, None, cx),
            Content::Commits(run) => {
                let subject = match self.commits_of(run) {
                    None | Some([]) => String::new(),
                    Some([only]) => only.subject.clone(),
                    Some(commits) => format!("{} commits", commits.len()),
                };

                let (first, last) = (short_hash(&run.first), short_hash(&run.last));
                let hashes = if first == last { last.to_owned() } else { format!("{first}–{last}") };
                look::title(subject, Some(hashes), cx)
            }
            Content::Thread { thread, .. } => {
                let title = match self.state.thread(thread, cx) {
                    None => "Comment".to_owned(),
                    Some(thread) if thread.lost => "Lines gone".to_owned(),
                    Some(thread) => lines_label(thread.lines),
                };

                look::title(title, None, cx)
            }
            Content::Draft { lines, .. } => {
                look::title(format!("New comment · {}", lines_label(*lines)), None, cx)
            }
        }
    }

    /// What a window is called for those who don't see it, and for tests.
    fn name(&self, panel: &Panel) -> String {
        match &panel.content {
            Content::Code { path, .. } | Content::Change { path, branch: None } => path.clone(),
            Content::Change { path, branch: Some(branch) } => format!("{path} {branch}"),
            Content::Uncommitted => UNCOMMITTED.to_owned(),
            Content::Commits(run) => match self.commits_of(run) {
                None | Some([]) => format!("Commit {}", short_hash(&run.last)),
                Some([only]) => only.subject.clone(),
                Some(commits) => format!("{} commits", commits.len()),
            },
            Content::Thread { .. } => "Comment thread".to_owned(),
            Content::Draft { lines, .. } => {
                format!("New comment on {}", lines_label(*lines).to_lowercase())
            }
        }
    }

    pub fn window(&self, panel: &Panel, cx: &mut Context<Self>) -> Option<impl IntoElement + use<>> {
        let id = panel.id;
        let shown = self.shown.get(&id)?;
        let is_note = panel.content.is_note();
        let drag = self.drag.as_ref().filter(|drag| drag.id == id);

        let frame =
            drag.map_or_else(|| placement::on_screen(panel.frame, self.screen_size()), |drag| drag.now);

        let sides = [None, Some(Side::Start), Some(Side::End)];

        let grips: Vec<_> = sides
            .into_iter()
            .flat_map(|across| sides.map(|down| (across, down)))
            .filter(|&sides| sides != (None, None))
            .map(|(across, down)| {
                look::grip(across, down).occlude().on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, event: &MouseDownEvent, _, cx| {
                        this.take(id, Grip::Edge { across, down }, event.position, cx);
                    }),
                )
            })
            .collect();

        let tie = self.tie_of(panel, cx);
        let name = self.name(panel);
        let is_front = self.screen.now().front().map(|front| front.id) == Some(id);

        let edits = match &shown.body {
            Body::Diff(diff) => Some(look::code::edits_line(diff.read(cx).edits(cx), cx)),
            Body::Code(_) | Body::Note(_) => None,
        };

        let marks = look::title_buttons().children(edits).children(shown.actions.clone());

        let close = look::title_button(("close", id.0), IconName::Close, cx)
            .accessibility_label(format!("Close {name}"))
            .on_click(cx.listener(move |this, _, window, cx| this.close(id, window, cx)));

        Some(
            div()
                .absolute()
                .inset_0()
                .children(tie.clone().map(|tie| thread(tie, frame, self.places.clone())))
                .child(
                    look::window_box(is_note, is_front, cx)
                        .id(("window", id.0))
                        .role(Role::Group)
                        .aria_label(name)
                        .aria_selected(is_front)
                        .test_support()
                        .left(px(frame.x))
                        .top(px(frame.y))
                        .w(px(frame.width))
                        .h(px(frame.height))
                        .occlude()
                        .capture_any_mouse_down(cx.listener(move |this, _, window, cx| {
                            this.bring_to_front(id, true, window, cx);
                        }))
                        .child(
                            look::window_title(is_note, cx)
                                .id(("title", id.0))
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(move |this, event: &MouseDownEvent, _, cx| {
                                        this.take(id, Grip::Title, event.position, cx);
                                    }),
                                )
                                .child(self.title(panel, cx))
                                // A press on a button must not take hold of the window.
                                .child(
                                    look::title_groups()
                                        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                                        .child(marks)
                                        .child(close),
                                )
                                .relative()
                                .children(look::grid(cx)),
                        )
                        .child(
                            div()
                                .relative()
                                .flex_1()
                                .min_h_0()
                                .child(shown.body.view())
                                .children(look::grid(cx).filter(|_| is_note)),
                        )
                        .children(grips),
                )
                .children(tie.map(|tie| thread_end(tie, frame, self.places.clone()))),
        )
    }

    /// While a window is dragged the pointer is followed everywhere, over other windows and outside of this one too.
    pub fn follow_drag(&self, cx: &mut Context<Self>) -> Option<impl IntoElement + use<>> {
        let cursor = look::cursor(self.drag.as_ref()?.grip);
        let this = cx.entity();

        Some(
            canvas(
                |bounds, window, _| window.insert_hitbox(bounds, HitboxBehavior::BlockMouse),
                move |_, hitbox, window, _| {
                    window.set_cursor_style(cursor, &hitbox);
                    let moving = this.clone();

                    window.on_mouse_event(move |event: &MouseMoveEvent, phase, _, cx| {
                        if phase.capture() {
                            moving.update(cx, |this, cx| this.drag_to(event.position, cx));
                        }
                    });

                    window.on_mouse_event(move |event: &MouseUpEvent, phase, _, cx| {
                        if phase.capture() && event.button == MouseButton::Left {
                            this.update(cx, |this, cx| this.drop_dragged(cx));
                        }
                    });
                },
            )
            .absolute()
            .inset_0(),
        )
    }
}
