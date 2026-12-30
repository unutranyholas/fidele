//! A button with a name, which opens a list of others to choose from.

use crate::choices::{Choice, Choices, ChoicesEvent};
use crate::look;
use gpui_kit::component::popover::Popover;
use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

#[derive(Clone, Copy)]
pub struct Words {
    /// Before the name, for those who don't see the button.
    pub what: &'static str,
    /// In the empty field.
    pub field: &'static str,
    /// Instead of an empty list.
    pub empty: &'static str,
}

#[derive(Clone)]
pub struct Item {
    pub key: String,
    pub name: String,
    /// At the right of its row.
    pub about: String,
}

pub enum PickerEvent {
    Opened,
    /// By its key.
    Chosen(String),
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Project,
    Worktree,
    /// Stands out among its neighbours.
    Branch,
}

impl Kind {
    fn icon(self, cx: &App) -> Svg {
        match self {
            Self::Project => look::folder_icon(cx),
            Self::Worktree => look::worktree_icon(cx),
            Self::Branch => look::branch_icon(cx),
        }
    }
}

pub struct Picker {
    words: Words,
    kind: Kind,
    name: String,
    /// The key of what the button shows.
    shown: Option<String>,
    items: Vec<Item>,
    choices: Entity<Choices>,
    is_open: bool,
    button: FocusHandle,
}

impl EventEmitter<PickerEvent> for Picker {}

impl Picker {
    pub fn new(words: Words, kind: Kind, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let choices = cx.new(|cx| Choices::new(words.field, window, cx));

        cx.subscribe_in(&choices, window, |this, _, event, window, cx| match event {
            ChoicesEvent::Typed => this.list(true, cx),
            ChoicesEvent::Chosen(key) => {
                cx.emit(PickerEvent::Chosen(key.clone()));
                this.set_open(false, window, cx);
            }
        })
        .detach();

        Self {
            words,
            kind,
            name: String::new(),
            shown: None,
            items: Vec::new(),
            choices,
            is_open: false,
            button: cx.focus_handle(),
        }
    }

    pub fn show(&mut self, name: String, shown: Option<String>, items: Vec<Item>, cx: &mut Context<Self>) {
        self.name = name;
        self.shown = shown;
        self.items = items;
        self.list(false, cx);
    }

    /// Those with what is typed in their names. The highlight starts over when another list was asked for.
    fn list(&mut self, starts_over: bool, cx: &mut Context<Self>) {
        let typed = self.choices.read(cx).typed(cx).trim().to_lowercase();
        let items = self.items.iter().filter(|item| item.name.to_lowercase().contains(&typed));
        let mut at = 0;
        let mut choices = Vec::new();

        for Item { key, name, about } in items.cloned() {
            let is_shown = self.shown.as_ref() == Some(&key);

            if is_shown && typed.is_empty() {
                at = choices.len();
            }

            let row = Box::new(move |cx: &App| look::named_choice(&name, &about, is_shown, cx));
            choices.push(Choice { key, row });
        }

        let empty = choices.is_empty().then_some(self.words.empty);
        self.choices.update(cx, |list, cx| list.show(choices, starts_over.then_some(at), empty, cx));
        cx.notify();
    }

    fn set_open(&mut self, is_open: bool, window: &mut Window, cx: &mut Context<Self>) {
        self.is_open = is_open;

        if is_open {
            cx.emit(PickerEvent::Opened);
            self.choices.update(cx, |choices, cx| choices.clear(window, cx));
            self.list(true, cx);
        } else {
            self.button.focus(window, cx);
        }

        cx.notify();
    }
}

impl Render for Picker {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let is_focused = self.button.is_focused(window) && window.last_input_was_keyboard();
        let (what, name) = (self.words.what, self.name.clone());
        let about = name.clone();

        let button = base::Button::new(what)
            .track_focus(&self.button)
            .accessibility_label(format!("{what} {name}"))
            .child(
                look::crumb(self.kind == Kind::Branch, is_focused, cx)
                    .child(self.kind.icon(cx))
                    .child(look::row_name(name)),
            )
            .when(!self.is_open, |this| {
                this.tooltip(move |window, cx| Tooltip::new(about.clone()).build(window, cx))
            });

        let choices = self.choices.clone();

        let opens = cx.listener(|this, event: &KeyDownEvent, window, cx| {
            if event.keystroke.key == "down" && this.button.is_focused(window) {
                this.set_open(true, window, cx);
                this.choices.focus_handle(cx).focus(window, cx);
                cx.stop_propagation();
            }
        });

        div().min_w_0().on_key_down(opens).child(
            Popover::new(what)
                .appearance(false)
                .offset(look::PICKER_GAP)
                .trigger(button)
                .open(self.is_open)
                .track_focus(&self.choices.focus_handle(cx))
                .on_open_change(cx.listener(|this, is_open, window, cx| this.set_open(*is_open, window, cx)))
                .content(move |_, window, cx| look::picker_popup(window, cx).child(choices.clone())),
        )
    }
}
