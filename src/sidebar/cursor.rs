//! The row the keyboard is at in a list. Arrows, Home, End and typing a name move it.

use super::typing::Typing;
use gpui_kit::*;
use std::time::Instant;

pub struct Cursor {
    /// The row, by what stays the same when rows come and go; none until the reader was in the list.
    key: Option<String>,
    typing: Typing,
    pub focus: FocusHandle,
    pub scroll: UniformListScrollHandle,
    row_height: fn() -> Pixels,
}

impl Cursor {
    pub fn new(row_height: fn() -> Pixels, cx: &mut App) -> Self {
        Self {
            key: None,
            typing: Typing::default(),
            focus: cx.focus_handle().tab_stop(true),
            scroll: UniformListScrollHandle::new(),
            row_height,
        }
    }

    pub fn key(&self) -> Option<&str> {
        self.key.as_deref()
    }

    pub fn put(&mut self, key: &str) {
        self.key = Some(key.to_owned());
    }

    /// The row it is at has the focus, as far as it is drawn; the list around has it otherwise.
    pub fn hold<Row: InteractiveElement>(&self, row: Row) -> Row {
        row.track_focus(&self.focus)
    }

    /// Whether its row shows that it has the keyboard: not after a click.
    pub fn is_visible(&self, window: &Window) -> bool {
        self.focus.is_focused(window) && window.last_input_was_keyboard()
    }

    /// Which row a key leads to from the one at `at`.
    pub fn led_by(&mut self, keystroke: &Keystroke, names: &[&str], at: usize) -> Option<usize> {
        let Modifiers { control, alt, platform, .. } = keystroke.modifiers;

        if control || alt || platform {
            return None;
        }

        let last = names.len().checked_sub(1)?;

        match keystroke.key.as_str() {
            "down" => Some((at + 1).min(last)),
            "up" => Some(at.saturating_sub(1)),
            "home" => Some(0),
            "end" => Some(last),
            _ => {
                let mut letters = keystroke.key_char.as_deref()?.chars();
                let letter = letters.next().filter(|_| letters.next().is_none())?;
                self.typing.find(letter, names, at, Instant::now())
            }
        }
    }

    /// Scrolls no further than it takes to see a row and one more beside it.
    pub fn reveal(&self, at: usize, count: usize) {
        let handle = self.scroll.0.borrow().base_handle.clone();
        let middle = handle.bounds().size.height / 2. - handle.offset().y;

        let beside = if (self.row_height)() * at as f32 > middle {
            (at + 1).min(count.saturating_sub(1))
        } else {
            at.saturating_sub(1)
        };

        self.scroll.scroll_to_item(beside, ScrollStrategy::Nearest);
    }
}
