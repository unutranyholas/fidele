//! What a window has under its title. Each kind is a view of its own; the workspace talks to them all through this.
//!
//! A body tells `Places` where it is and where every line on its screen is, in each frame: threads, comments and reading
//! go by that.

use crate::code::{CodeWindow, DiffWindow};
use crate::screen::PanelId;
use crate::windows::note_window::NoteWindow;
use gpui_kit::*;

#[derive(Clone)]
pub enum Body {
    Code(Entity<CodeWindow>),
    Diff(Entity<DiffWindow>),
    Note(Entity<NoteWindow>),
}

impl Body {
    pub fn view(&self) -> AnyView {
        match self {
            Self::Code(code) => code.clone().into(),
            Self::Diff(diff) => diff.clone().into(),
            Self::Note(note) => note.clone().into(),
        }
    }

    pub fn focus_handle(&self, cx: &App) -> FocusHandle {
        match self {
            Self::Code(code) => code.focus_handle(cx),
            Self::Diff(diff) => diff.focus_handle(cx),
            Self::Note(note) => note.focus_handle(cx),
        }
    }

    /// Whatever has the keyboard in it already keeps it.
    pub fn focus(&self, window: &mut Window, cx: &mut App) {
        let handle = self.focus_handle(cx);

        if !handle.contains_focused(window, cx) {
            handle.focus(window, cx);
        }
    }

    /// The first line on screen, for a window of code.
    pub fn top(&self, cx: &App) -> Option<usize> {
        match self {
            Self::Code(code) => code.read(cx).top(cx),
            Self::Diff(_) | Self::Note(_) => None,
        }
    }

    /// Whether a comment is typed there and not sent.
    pub fn has_unsent(&self, cx: &App) -> bool {
        match self {
            Self::Note(note) => note.read(cx).has_unsent(cx),
            Self::Code(_) | Self::Diff(_) => false,
        }
    }
}

/// What a window shows, and the buttons its title has before the one that closes it.
pub struct Shown {
    pub body: Body,
    pub actions: Option<AnyView>,
}

/// A window whose body is being made.
pub struct Making {
    pub id: PanelId,
    pub places: super::threads::Places,
}
