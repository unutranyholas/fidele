//! A number that can be dragged, typed and stepped.

use crate::look::{Range, tuner as style};
use gpui_kit::base::slider::{
    Slider, SliderEvent, SliderIndicator, SliderState, SliderThumb, SliderTrack, SliderValue,
};
use gpui_kit::component::input::{InputEvent, InputState, NumberInput, NumberInputEvent, StepAction};
use gpui_kit::*;

pub struct Number {
    value: f32,
    range: Range,
    slider: Entity<SliderState>,
    field: Entity<InputState>,
}

/// By the reader, not by `put`.
pub struct Chosen(pub f32);

impl EventEmitter<Chosen> for Number {}

impl Number {
    pub fn new(value: f32, range: Range, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let slider = cx.new(|_| {
            SliderState::new().min(range.least).max(range.most).step(range.step).default_value(value)
        });

        let field = cx.new(|cx| {
            let mut field = InputState::new(window, cx)
                .min(range.least.into())
                .max(range.most.into())
                .default_value(short(value));

            // Its own steps change only the text, without a word to anyone.
            field.set_step(None, window, cx);
            field
        });

        cx.subscribe_in(&slider, window, |this, _, event: &SliderEvent, window, cx| {
            if let SliderEvent::Change(SliderValue::Single(value)) = event {
                this.choose(*value, window, cx);
            }
        })
        .detach();

        cx.subscribe_in(&field, window, |this, _, event: &InputEvent, window, cx| match event {
            InputEvent::PressEnter { .. } | InputEvent::Blur => this.take_typed(window, cx),
            InputEvent::Change | InputEvent::Focus => {}
        })
        .detach();

        cx.subscribe_in(&field, window, |this, _, NumberInputEvent::Step(action), window, cx| {
            let from = this.typed(cx).unwrap_or(this.value);

            let step = match action {
                StepAction::Increment => this.range.step,
                StepAction::Decrement => -this.range.step,
            };

            this.choose(from + step, window, cx);
        })
        .detach();

        Self { value, range, slider, field }
    }

    /// What is being typed stays while the value is the same.
    pub fn follow(&mut self, value: f32, window: &mut Window, cx: &mut Context<Self>) {
        if short(value) != short(self.value) {
            self.put(value, window, cx);
        }
    }

    pub fn put(&mut self, value: f32, window: &mut Window, cx: &mut Context<Self>) {
        self.value = value;
        self.slider.update(cx, |slider, cx| slider.set_value(value, window, cx));
        self.field.update(cx, |field, cx| field.set_value(short(value), window, cx));
        cx.notify();
    }

    fn choose(&mut self, value: f32, window: &mut Window, cx: &mut Context<Self>) {
        let value = rounded(value.clamp(self.range.least, self.range.most));
        self.put(value, window, cx);
        cx.emit(Chosen(value));
    }

    fn typed(&self, cx: &App) -> Option<f32> {
        self.field.read(cx).value().trim().parse().ok().filter(|value: &f32| value.is_finite())
    }

    fn take_typed(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.field.read(cx).value().as_ref() == short(self.value) {
            return;
        }

        match self.typed(cx) {
            Some(value) => self.choose(value, window, cx),
            None => self.put(self.value, window, cx),
        }
    }
}

pub fn put(number: &Entity<Number>, value: f32, window: &mut Window, cx: &mut App) {
    number.update(cx, |number, cx| number.put(value, window, cx));
}

fn rounded(value: f32) -> f32 {
    (value * 100.).round() / 100.
}

fn short(value: f32) -> String {
    rounded(value).to_string()
}

/// `colours` go along it from the least value to the most.
pub fn bar(
    number: &Entity<Number>,
    label: SharedString,
    colours: &[Hsla],
    window: &mut Window,
    cx: &mut App,
) -> impl IntoElement + use<> {
    let slider = number.read(cx).slider.clone();
    let focus = window.use_keyed_state(label.clone(), cx, |_, cx| cx.focus_handle()).read(cx).clone();
    let place = slider.read(cx).percentage().end;
    let thumb = style::thumb(SliderThumb::new(&slider), place, focus.is_focused(window), cx);

    Slider::new(&slider)
        .accessibility_label(label)
        .track_focus(&focus.tab_stop(true))
        .flex_1()
        .min_w_0()
        .child(
            style::track(SliderTrack::new(&slider))
                .child(style::bar(SliderIndicator::new(&slider), colours, cx).child(thumb)),
        )
}

pub fn field(number: &Entity<Number>, label: SharedString, cx: &App) -> NumberInput {
    style::field(NumberInput::new(&number.read(cx).field)).accessibility_label(label)
}
