//! A comment: a new one, or a thread with its answers.

use super::lines_label;
use crate::api::{AGENT, Attention, Message, Status, Thread};
use crate::asked::Asked;
use crate::local_time::local_time;
use crate::look::{self, note};
use crate::screen::Content;
use crate::server::Server;
use crate::state::State;
use anyhow::Result;
use gpui_kit::component::ActiveTheme as _;
use gpui_kit::component::input::{InputEvent, Textarea, TextareaState};
use gpui_kit::component::label::Label;
use gpui_kit::component::{Sizable as _, h_flex};
use gpui_kit::*;

pub struct NoteWindow {
    content: Content,
    state: State,
    field: Entity<TextareaState>,
    /// Of a thread's messages, which scroll.
    focus: FocusHandle,
}

impl EventEmitter<Asked> for NoteWindow {}

impl Focusable for NoteWindow {
    fn focus_handle(&self, cx: &App) -> FocusHandle {
        if matches!(self.content, Content::Draft { .. }) {
            self.field.focus_handle(cx)
        } else {
            self.focus.clone()
        }
    }
}

impl NoteWindow {
    pub fn new(content: Content, state: State, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let placeholder = if let Content::Draft { lines, .. } = &content {
            format!("Comment on {}", lines_label(*lines).to_lowercase())
        } else {
            "Reply".to_owned()
        };

        let field = cx.new(|cx| TextareaState::new(window, cx).placeholder(placeholder));

        cx.subscribe_in(&field, window, |this, _, event, window, cx| {
            if let InputEvent::PressEnter { secondary: true, .. } = event {
                this.send(window, cx);
            }
        })
        .detach();

        cx.observe(&state.comments, |_, _, cx| cx.notify()).detach();
        cx.observe(&state.attention, |_, _, cx| cx.notify()).detach();

        Self { content, state, field, focus: cx.focus_handle() }
    }

    pub fn has_unsent(&self, cx: &App) -> bool {
        !self.field.read(cx).value().trim().is_empty()
    }

    fn send(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let text = self.field.read(cx).value().trim().to_owned();

        if text.is_empty() {
            return;
        }

        let server = self.state.server.clone();
        let content = self.content.clone();

        cx.spawn_in(window, async move |this, cx| {
            let thread = cx.background_spawn(async move { say(&server, &content, &text) }).await?;

            this.update_in(cx, |this, window, cx| {
                this.field.update(cx, |field, cx| field.set_value("", window, cx));

                if let Content::Draft { .. } = this.content {
                    cx.emit(Asked::Sent { thread: thread.id });
                }
            })
        })
        .detach_and_log_err(cx);
    }

    fn messages(&self, thread: &Thread, cx: &App) -> impl IntoElement + use<> {
        let attention = self.state.attention.read(cx).get().and_then(|all| all.get(&thread.id));
        let messages = thread.messages.iter().enumerate().map(|(at, message)| shown(at, message, cx));

        div()
            .id("messages")
            .track_focus(&self.focus)
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .children(thread.lost.then(|| note::gone_lines(thread.snippet.clone(), cx)))
            .children(messages)
            .children(attention.map(|attention| status(attention, cx)))
    }

    fn composer(&self, label: &'static str, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        note::composer(cx)
            .child(
                Textarea::new(&self.field)
                    .aria_label(label)
                    .xsmall()
                    .bg(cx.theme().background)
                    .h(note::field_height())
                    .text_size(look::ui_text())
                    .px_1()
                    .py_1p5()
                    .line_height(note::line()),
            )
            .child(
                h_flex().justify_end().child(
                    note::send_button("send")
                        .label(label)
                        .on_click(cx.listener(|this, _, window, cx| this.send(window, cx))),
                ),
            )
    }
}

fn say(server: &Server, content: &Content, text: &str) -> Result<Thread> {
    match content {
        Content::Draft { path, lines, .. } => server.start_thread(path, *lines, text),
        Content::Thread { thread, .. } => server.reply(thread, text),
        Content::Code { .. } | Content::Commits(_) | Content::Uncommitted | Content::Change { .. } => {
            anyhow::bail!("Only comments are answered")
        }
    }
}

fn shown(at: usize, Message { author, at: time, text }: &Message, cx: &App) -> impl IntoElement + use<> {
    let time = local_time(&format!("{time}Z"));

    note::message(at == 0, cx)
        .id(("message", at))
        .role(Role::ListItem)
        .aria_label(format!("{author} · {time} {text}"))
        .child(note::message_head(author, &time, cx))
        .child(Label::new(text.clone()).selectable(true).line_height(note::line()))
        .test_support()
}

fn status(attention: &Attention, cx: &App) -> impl IntoElement + use<> {
    let label = attention_label(attention);
    let theme = cx.theme();

    let color = match attention {
        Attention::Blocked { .. } => theme.foreground,
        Attention::Unheard | Attention::Sent | Attention::Taken { .. } | Attention::Dropped => {
            theme.muted_foreground
        }
    };

    note::message(false, cx)
        .id("status")
        .role(Role::Status)
        .aria_label(label.clone())
        .text_color(color)
        .child(label)
        .test_support()
}

fn attention_label(attention: &Attention) -> String {
    match attention {
        Attention::Unheard => format!("Sent. {AGENT} isn’t listening now and will see it later."),
        Attention::Sent => "Sent".to_owned(),
        Attention::Taken { doing, comments } => {
            let doing = doing.as_deref().unwrap_or("Has your comment");
            let more = if *comments > 1 { format!(" ({comments} comments)") } else { String::new() };
            format!("{AGENT} · {doing}{more}")
        }
        Attention::Blocked { why } => format!("{AGENT} · {why} in the terminal"),
        Attention::Dropped => format!("{AGENT} stopped without an answer"),
    }
}

impl Render for NoteWindow {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let note = note::note();

        match &self.content {
            Content::Thread { thread, .. } => match self.state.thread(thread, cx) {
                Some(thread) => note.child(self.messages(&thread, cx)).child(self.composer("Reply", cx)),
                None => note
                    .p_3()
                    .track_focus(&self.focus)
                    .text_color(cx.theme().muted_foreground)
                    .child("This thread is gone."),
            },
            Content::Draft { .. }
            | Content::Code { .. }
            | Content::Commits(_)
            | Content::Uncommitted
            | Content::Change { .. } => note.justify_end().child(self.composer("Comment", cx)),
        }
    }
}

/// The button in a thread's title that resolves it or opens it again.
pub struct ThreadStatus {
    thread: String,
    state: State,
}

impl ThreadStatus {
    pub fn new(thread: String, state: State, cx: &mut Context<Self>) -> Self {
        cx.observe(&state.comments, |_, _, cx| cx.notify()).detach();
        Self { thread, state }
    }
}

impl Render for ThreadStatus {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let button = self.state.thread(&self.thread, cx).map(|thread| {
            let (label, next) = match thread.status {
                Status::Open => ("Resolve", Status::Resolved),
                Status::Resolved => ("Reopen", Status::Open),
            };

            look::title_text_button("status", label).on_click(cx.listener(move |this, _, _, cx| {
                let id = this.thread.clone();
                this.state.tell(cx, move |server| server.set_status(&id, next).map(|_| ()));
            }))
        });

        div().flex_none().children(button)
    }
}
