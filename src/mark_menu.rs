//! What can be done about the code of a row or of a window: to mark it read or unread, and to show a folder alone. The
//! same menu opens at a row of a tree and under the circle of what is read.

use crate::api::Progress;
use crate::look;
use crate::reading::marks::Mark;
use gpui_kit::component::menu::{PopupMenu, PopupMenuItem};
use gpui_kit::*;
use std::rc::Rc;

pub type OnMark = Rc<dyn Fn(Mark, &mut App)>;
pub type OnFocus = Rc<dyn Fn(&mut App)>;

/// What the menu is about.
#[derive(Clone)]
pub struct Subject {
    pub lines: Progress,
    pub mark: OnMark,
    /// Shows it alone in the Files tab; only for a folder.
    pub focus: Option<OnFocus>,
}

impl Subject {
    /// The menu gives the keyboard back when it closes.
    pub fn fill(self, menu: PopupMenu, window: &Window, cx: &App) -> PopupMenu {
        let Self { lines: Progress { seen, total }, mark, focus } = self;

        let mark_as = |as_what: Mark| {
            let mark = mark.clone();
            move |_: &ClickEvent, _: &mut Window, cx: &mut App| mark(as_what, cx)
        };

        let menu = match window.focused(cx) {
            Some(before) => menu.action_context(before),
            None => menu,
        };

        let menu = menu
            .accessibility_label("Actions")
            .min_w(px(0.))
            .item(item(Sign::Read, "Mark as read", seen == total).on_click(mark_as(Mark::Read)))
            .item(item(Sign::Unread, "Mark as unread", seen == 0).on_click(mark_as(Mark::Unread)));

        match focus {
            Some(focus) => menu
                .separator()
                .item(item(Sign::Focus, "Focus on the folder", false).on_click(move |_, _, cx| focus(cx))),
            None => menu,
        }
    }
}

/// What the menu has before the words.
#[derive(Clone, Copy)]
enum Sign {
    /// The circle as it will be: only a ring.
    Read,
    Unread,
    Focus,
}

impl Sign {
    fn draw(self, cx: &App) -> Svg {
        match self {
            Self::Read => look::read_icon(true, cx),
            Self::Unread => look::read_icon(false, cx),
            Self::Focus => look::focus_icon(cx),
        }
    }
}

fn item(sign: Sign, label: &'static str, is_disabled: bool) -> PopupMenuItem {
    PopupMenuItem::element(move |_, cx| look::menu_item(sign.draw(cx), is_disabled, cx).child(label))
        .accessibility_label(label)
        .disabled(is_disabled)
}
