//! The places a name is used in, to choose one.

use crate::api::Usage;
use crate::look::code as look;
use gpui_kit::*;

actions!(usages, [Up, Down, Choose, Dismiss]);

const CONTEXT: &str = "Usages";

pub fn init(cx: &mut App) {
    cx.bind_keys([
        KeyBinding::new("up", Up, Some(CONTEXT)),
        KeyBinding::new("down", Down, Some(CONTEXT)),
        KeyBinding::new("enter", Choose, Some(CONTEXT)),
        KeyBinding::new("space", Choose, Some(CONTEXT)),
        KeyBinding::new("escape", Dismiss, Some(CONTEXT)),
    ]);
}

pub struct Picked(pub Usage);
pub struct Dismissed;

pub struct UsagesMenu {
    /// None while they are searched for.
    usages: Option<Vec<Usage>>,
    highlighted: Option<usize>,
    focus: FocusHandle,
    scroll: ScrollHandle,
}

impl EventEmitter<Picked> for UsagesMenu {}
impl EventEmitter<Dismissed> for UsagesMenu {}

impl Focusable for UsagesMenu {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl UsagesMenu {
    pub fn new(usages: Option<Vec<Usage>>, cx: &mut Context<Self>) -> Self {
        Self { usages, highlighted: None, focus: cx.focus_handle(), scroll: ScrollHandle::new() }
    }

    pub fn show(&mut self, usages: Option<Vec<Usage>>, cx: &mut Context<Self>) {
        (self.usages, self.highlighted) = (usages, None);
        cx.notify();
    }

    fn step(&mut self, by: isize, cx: &mut Context<Self>) {
        let all = self.usages.as_ref().map_or(0, Vec::len);

        if all == 0 {
            return;
        }

        let next = match self.highlighted {
            Some(at) => (at + all).saturating_add_signed(by) % all,
            None if by < 0 => all - 1,
            None => 0,
        };

        self.highlighted = Some(next);
        self.scroll.scroll_to_item(next);
        cx.notify();
    }

    fn pick(&self, at: usize, cx: &mut Context<Self>) {
        if let Some(usage) = self.usages.as_ref().and_then(|usages| usages.get(at)) {
            cx.emit(Picked(usage.clone()));
        }
    }

    fn item(&self, at: usize, usage: &Usage, cx: &Context<Self>) -> impl IntoElement + use<> {
        let name = usage.path.rsplit('/').next().unwrap_or(&usage.path);
        let place = format!("{name}:{}", usage.line);
        let within = usage.within.clone().unwrap_or_default();

        look::menu_item(self.highlighted == Some(at), cx)
            .id(("usage", at))
            .role(Role::MenuItem)
            .aria_label(format!("{within} {place}").trim().to_owned())
            .child(div().min_w_0().truncate().child(within))
            .child(look::menu_place(place, cx))
            .on_mouse_move(cx.listener(move |this, _, _, cx| {
                if this.highlighted != Some(at) {
                    this.highlighted = Some(at);
                    cx.notify();
                }
            }))
            .on_click(cx.listener(move |this, _, _, cx| this.pick(at, cx)))
            .test_support()
    }
}

impl Render for UsagesMenu {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let menu = look::menu(cx)
            .id("usages")
            .role(Role::Menu)
            .aria_label("Usages")
            .key_context(CONTEXT)
            .track_focus(&self.focus)
            .track_scroll(&self.scroll)
            .overflow_y_scroll()
            .occlude()
            .on_action(cx.listener(|this, _: &Up, _, cx| this.step(-1, cx)))
            .on_action(cx.listener(|this, _: &Down, _, cx| this.step(1, cx)))
            .on_action(cx.listener(|this, _: &Choose, _, cx| {
                if let Some(at) = this.highlighted {
                    this.pick(at, cx);
                }
            }))
            .on_action(cx.listener(|_, _: &Dismiss, _, cx| cx.emit(Dismissed)))
            .on_mouse_down_out(cx.listener(|_, _, _, cx| cx.emit(Dismissed)));

        match &self.usages {
            None => menu.child(look::menu_words("Loading…", cx)),
            Some(usages) if usages.is_empty() => menu.child(look::menu_words("No usages", cx)),
            Some(usages) => {
                menu.children(usages.iter().enumerate().map(|(at, usage)| self.item(at, usage, cx)))
            }
        }
        .test_support()
    }
}
