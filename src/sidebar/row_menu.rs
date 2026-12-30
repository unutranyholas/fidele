//! The menu of a row of a tree, at the pointer.

use crate::mark_menu::Subject;
use gpui_kit::component::menu::PopupMenu;
use gpui_kit::*;

/// From the edges of the window.
const MARGIN: Pixels = px(8.);

/// Between the pointer and the menu.
const GAP: Pixels = px(4.);

pub struct RowMenu {
    /// The path of its row.
    pub row: String,
    menu: Entity<PopupMenu>,
    at: Point<Pixels>,
}

impl RowMenu {
    /// Gives the keyboard back when it closes, and tells of it with `DismissEvent`.
    pub fn new(row: String, subject: Subject, at: Point<Pixels>, window: &mut Window, cx: &mut App) -> Self {
        let menu = PopupMenu::build(window, cx, |menu, window, cx| subject.fill(menu, window, cx));
        menu.focus_handle(cx).focus(window, cx);
        // The press that opens it would give the keyboard to the row under it.
        window.prevent_default();

        Self { row, menu, at: point(at.x, at.y + GAP) }
    }

    pub fn menu(&self) -> &Entity<PopupMenu> {
        &self.menu
    }

    /// As it opens from the keyboard.
    pub fn highlight_first(window: &Window) {
        let down = Keystroke { key: "down".into(), ..Keystroke::default() };
        window.on_next_frame(move |window, cx| _ = window.dispatch_keystroke(down, cx));
    }

    pub fn render(&self) -> impl IntoElement + use<> {
        let menu = anchored().position(self.at).snap_to_window_with_margin(MARGIN).child(self.menu.clone());
        deferred(menu).with_priority(1)
    }
}
