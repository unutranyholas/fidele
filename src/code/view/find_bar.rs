//! The panel of a search, over the code.

use super::*;
use crate::look::code as look;
use gpui_kit::component::input::Input;
use gpui_kit::component::{ActiveTheme as _, Sizable as _};

impl CodeView {
    pub(super) fn find_bar(&self, window: &Window, cx: &Context<Self>) -> Option<impl IntoElement + use<>> {
        let field = self.find.field.as_ref()?;
        let is_focused = field.focus_handle(cx).is_focused(window);

        let button = |name: &'static str, icon: &'static str, color: Hsla, cx: &Context<Self>| {
            look::find_button(icon, color, cx).id(name).role(Role::Button).aria_label(name).test_support()
        };

        Some(
            look::find_panel(cx)
                .key_context("CodeFind")
                .occlude()
                .child(
                    look::find_field(is_focused, cx).child(
                        Input::new(field)
                            .aria_label("Find")
                            .xsmall()
                            .appearance(false)
                            .p_0()
                            .h(look::find_line())
                            .text_size(look::find_text()),
                    ),
                )
                .child(
                    look::find_count(cx)
                        .id("count")
                        .role(Role::Status)
                        .aria_label(self.find.count())
                        .child(self.find.count())
                        .test_support(),
                )
                .child(
                    button("Previous match", "icons/arrow-up.svg", cx.theme().foreground, cx)
                        .on_click(cx.listener(|this, _, window, cx| this.go_to_match(-1, window, cx))),
                )
                .child(
                    button("Next match", "icons/arrow-down.svg", cx.theme().foreground, cx)
                        .on_click(cx.listener(|this, _, window, cx| this.go_to_match(1, window, cx))),
                )
                .child(
                    button("Close find", "icons/x.svg", cx.theme().muted_foreground, cx)
                        .on_click(cx.listener(|this, _, window, cx| this.close_find(&CloseFind, window, cx))),
                ),
        )
    }
}
