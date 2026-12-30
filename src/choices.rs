//! A field with a list under it. The keyboard stays in the field: arrows go through the list, Enter chooses.

use crate::look;
use gpui_kit::component::input::{Input, InputEvent, InputState, MoveDown, MoveUp};
use gpui_kit::component::{Sizable as _, Size};
use gpui_kit::*;

type DrawRow = Box<dyn Fn(&App) -> Div>;

pub struct Choice {
    pub key: String,
    pub row: DrawRow,
}

pub enum ChoicesEvent {
    Typed,
    Chosen(String),
}

pub struct Choices {
    /// What the field asks for.
    label: SharedString,
    /// Shown instead of an empty list.
    empty: Option<SharedString>,
    field: Entity<InputState>,
    shown: Vec<Choice>,
    /// The highlighted one.
    at: usize,
    scroll: ScrollHandle,
}

impl EventEmitter<ChoicesEvent> for Choices {}

impl Focusable for Choices {
    fn focus_handle(&self, cx: &App) -> FocusHandle {
        self.field.focus_handle(cx)
    }
}

impl Choices {
    pub fn new(label: &'static str, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let field = cx.new(|cx| InputState::new(window, cx).placeholder(label));

        cx.subscribe(&field, |this, _, event, cx| match event {
            InputEvent::Change => cx.emit(ChoicesEvent::Typed),
            InputEvent::PressEnter { .. } => this.choose(this.at, cx),
            InputEvent::Focus | InputEvent::Blur => {}
        })
        .detach();

        Self {
            label: label.into(),
            empty: None,
            field,
            shown: Vec::new(),
            at: 0,
            scroll: ScrollHandle::new(),
        }
    }

    pub fn typed(&self, cx: &App) -> String {
        self.field.read(cx).value().to_string()
    }

    /// Empties the field, without telling of it as of typing.
    pub fn clear(&self, window: &mut Window, cx: &mut Context<Self>) {
        self.field.update(cx, |field, cx| field.set_value("", window, cx));
    }

    /// Highlights the choice at `at`, or with none leaves the highlight where it is.
    pub fn show(
        &mut self,
        shown: Vec<Choice>,
        at: Option<usize>,
        empty: Option<&'static str>,
        cx: &mut Context<Self>,
    ) {
        let place = |key: &String| shown.iter().position(|choice| choice.key == *key);
        let same = || place(&self.shown.get(self.at)?.key);
        let at = at.or_else(same).unwrap_or_default();
        self.shown = shown;
        self.empty = empty.map(SharedString::from);
        self.highlight(at, cx);
    }

    fn highlight(&mut self, at: usize, cx: &mut Context<Self>) {
        self.at = at;
        self.scroll.scroll_to_item(at);
        cx.notify();
    }

    /// From the last one on to the first and back.
    fn step(&mut self, by: isize, cx: &mut Context<Self>) {
        let count = self.shown.len() as isize;

        if count > 0 {
            self.highlight((self.at as isize + by).rem_euclid(count) as usize, cx);
        }

        cx.stop_propagation();
    }

    fn choose(&self, at: usize, cx: &mut Context<Self>) {
        if let Some(choice) = self.shown.get(at) {
            cx.emit(ChoicesEvent::Chosen(choice.key.clone()));
        }
    }

    fn row(&self, at: usize, cx: &Context<Self>) -> impl IntoElement + use<> {
        let choice = &self.shown[at];

        look::choice_box(at == self.at, cx)
            .id(SharedString::from(choice.key.clone()))
            .role(Role::ListBoxOption)
            .aria_label(choice.key.clone())
            .aria_selected(at == self.at)
            .child((choice.row)(cx))
            .on_mouse_move(cx.listener(move |this, _, _, cx| {
                if this.at != at {
                    this.at = at;
                    cx.notify();
                }
            }))
            .test_support()
            .on_click(cx.listener(move |this, _, _, cx| this.choose(at, cx)))
    }
}

impl Render for Choices {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let field = Input::new(&self.field)
            .with_size(Size::XSmall)
            .appearance(false)
            .role(Role::EditableComboBox)
            .aria_label(self.label.clone())
            .p_0();

        let empty = self.empty.clone().map(|empty| {
            let id = SharedString::from("empty");

            look::choices_empty(cx)
                .id(id)
                .role(Role::Label)
                .aria_label(empty.clone())
                .child(empty)
                .test_support()
        });

        let list = (!self.shown.is_empty()).then(|| {
            look::choices_list(window)
                .id("choices")
                .role(Role::ListBox)
                .overflow_y_scroll()
                .track_scroll(&self.scroll)
                .children((0..self.shown.len()).map(|at| self.row(at, cx)))
        });

        div()
            .capture_action(cx.listener(|this, _: &MoveUp, _, cx| this.step(-1, cx)))
            .capture_action(cx.listener(|this, _: &MoveDown, _, cx| this.step(1, cx)))
            .child(look::choices_field(cx).child(field))
            .children(empty)
            .children(list)
    }
}
