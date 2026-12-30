//! What the keys do, wherever the keyboard is.

use super::Workspace;
use crate::reading::marks::Mark;
use crate::screen::PanelId;
use gpui_kit::*;

actions!(fidele, [Close, Next, Previous, MarkRead, UndoMark, OpenFile, Back, Forward]);

pub const CONTEXT: &str = "Workspace";
/// A field takes letters itself, and has an undo of its own.
const OUT_OF_FIELDS: Option<&str> = Some("Workspace && !Input");

/// The key context of what takes letters itself, as a tree does to look for a name, but not `]` and `[`.
pub const OWN_LETTERS: &str = "OwnLetters";
const OUT_OF_LETTERS: Option<&str> = Some("Workspace && !Input && !OwnLetters");

pub fn init(cx: &mut App) {
    // Letters and signs are matched by their place on the keyboard: the Russian layout has other letters there.
    cx.bind_keys([
        KeyBinding::new("escape", Close, Some(CONTEXT)),
        KeyBinding::new("]", Next, OUT_OF_FIELDS),
        KeyBinding::new("ъ", Next, OUT_OF_FIELDS),
        KeyBinding::new("[", Previous, OUT_OF_FIELDS),
        KeyBinding::new("х", Previous, OUT_OF_FIELDS),
        KeyBinding::new("r", MarkRead, OUT_OF_LETTERS),
        KeyBinding::new("к", MarkRead, OUT_OF_LETTERS),
        shortcut("secondary-z", UndoMark, OUT_OF_FIELDS, cx),
        shortcut("secondary-p", OpenFile, Some(CONTEXT), cx),
        shortcut("secondary-з", OpenFile, Some(CONTEXT), cx),
        shortcut("secondary-[", Back, Some(CONTEXT), cx),
        shortcut("secondary-]", Forward, Some(CONTEXT), cx),
    ]);
}

/// `secondary` is Cmd on a Mac and Ctrl elsewhere.
pub fn shortcut(keys: &str, action: impl Action, context: Option<&str>, cx: &App) -> KeyBinding {
    let context = context
        .map(|context| KeyBindingContextPredicate::parse(context).expect("a context that parses").into());

    KeyBinding::load(keys, Box::new(action), context, false, None, cx).expect("keys that parse")
}

impl Workspace {
    /// Whether a window can go. If a comment would be lost with it, that one comes to the front instead.
    fn can_leave(&mut self, id: PanelId, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let Some(unsent) = self.unsent_in(id, cx) else {
            return true;
        };

        self.bring_to_front(unsent, true, window, cx);
        false
    }

    /// Puts a window that is being dragged back, or closes the front one.
    pub fn close_front(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.drag.take().is_some() {
            return cx.notify();
        }

        if let Some(id) = self.screen.now().front().map(|front| front.id)
            && self.can_leave(id, window, cx)
        {
            self.close(id, window, cx);
        }
    }

    pub fn turn_front(&mut self, by: isize, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(id) = self.screen.now().front_shown().map(|front| front.id)
            && self.can_leave(id, window, cx)
        {
            self.turn(id, by, window, cx);
        }
    }

    pub fn mark_front_read(&self, cx: &mut Context<Self>) {
        if let Some(what) = self.screen.now().front_shown().and_then(|front| front.content.readable()) {
            self.state.mark(what, Mark::Read, cx);
        }
    }
}
