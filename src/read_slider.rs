//! Leaves in a tree what is unread within a range of percents.

use crate::api::Progress;
use crate::look::slider as look;
use crate::workspace::OWN_LETTERS;
use gpui_kit::base::slider::{
    Slider, SliderEvent, SliderIndicator, SliderState, SliderThumb, SliderTrack, SliderValue,
};
use gpui_kit::*;
use serde::{Deserialize, Serialize};

/// From and to, in percents.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct UnreadRange(pub usize, pub usize);

impl UnreadRange {
    pub const ALL: Self = Self(0, 100);

    /// What isn't counted yet stays.
    pub fn has(self, lines: Option<Progress>) -> bool {
        let is_within = |lines| (self.0..=self.1).contains(&unread_share_of(lines));
        self == Self::ALL || lines.is_none_or(is_within)
    }
}

/// The percent read; 100 only when everything is.
pub fn share_of(Progress { seen, total }: Progress) -> usize {
    (seen * 100).checked_div(total).unwrap_or_default()
}

/// 0 only when nothing is left to read.
fn unread_share_of(lines: Progress) -> usize {
    if lines.total == 0 { 0 } else { 100 - share_of(lines) }
}

pub fn read_words(lines: Progress) -> String {
    format!("{}% read, {} of {} lines", share_of(lines), lines.seen, lines.total)
}

pub struct UnreadSlider {
    range: UnreadRange,
    slider: Entity<SliderState>,
    /// Of the thumb of each end.
    focus: [FocusHandle; 2],
}

impl EventEmitter<UnreadRange> for UnreadSlider {}

#[derive(Clone, Copy, PartialEq, Eq)]
enum End {
    From,
    To,
}

impl UnreadSlider {
    pub fn new(range: UnreadRange, cx: &mut Context<Self>) -> Self {
        let slider = cx.new(|_| SliderState::new().default_value((range.0 as f32, range.1 as f32)));

        cx.subscribe(&slider, |this, _, event: &SliderEvent, cx| {
            if let SliderEvent::Change(SliderValue::Range(from, to)) = event {
                this.take(UnreadRange(from.round() as usize, to.round() as usize), cx);
            }
        })
        .detach();

        Self { range, slider, focus: [cx.focus_handle(), cx.focus_handle()] }
    }

    /// Whether it leaves something out.
    fn is_on(&self) -> bool {
        self.range != UnreadRange::ALL
    }

    fn take(&mut self, range: UnreadRange, cx: &mut Context<Self>) {
        if self.range != range {
            self.range = range;
            cx.emit(range);
            cx.notify();
        }
    }

    fn set(&mut self, range: UnreadRange, window: &mut Window, cx: &mut Context<Self>) {
        self.slider.update(cx, |slider, cx| {
            slider.set_value((range.0 as f32, range.1 as f32), window, cx);
        });

        self.take(range, cx);
    }

    fn press(&mut self, end: End, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let UnreadRange(from, to) = self.range;

        let (now, least, most) = match end {
            End::From => (from, 0, to),
            End::To => (to, from, 100),
        };

        let step = if event.keystroke.modifiers.shift { 10 } else { 1 };

        let next = match event.keystroke.key.as_str() {
            "left" | "down" => now.saturating_sub(step),
            "right" | "up" => now + step,
            "pagedown" => now.saturating_sub(10),
            "pageup" => now + 10,
            "home" => least,
            "end" => most,
            _ => return,
        }
        .clamp(least, most);

        cx.stop_propagation();
        self.set(if end == End::From { UnreadRange(next, to) } else { UnreadRange(from, next) }, window, cx);
    }

    fn thumb(&self, end: End, window: &Window, cx: &mut Context<Self>) -> SliderThumb {
        let (value, label, focus) = match end {
            End::From => (self.range.0, "At least", &self.focus[0]),
            End::To => (self.range.1, "At most", &self.focus[1]),
        };

        let has_ring = focus.is_focused(window) && window.last_input_was_keyboard();

        look::slider_thumb(
            SliderThumb::new(&self.slider).start(end == End::From),
            value,
            self.is_on(),
            has_ring,
            cx,
        )
        .role(Role::Slider)
        .aria_label(label)
        .aria_numeric_value(value as f64)
        .aria_value(value.to_string())
        .track_focus(&focus.clone().tab_stop(true))
        // The thumb keeps its press to itself, so it wouldn't take the focus.
        .capture_any_mouse_down({
            let focus = focus.clone();
            move |_, window, cx| window.focus(&focus, cx)
        })
        .on_key_down(cx.listener(move |this, event, window, cx| this.press(end, event, window, cx)))
    }

    fn number(&self, end: End, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let UnreadRange(from, to) = self.range;

        let (label, value, whole) = match end {
            End::From => ("From 0", from, UnreadRange(0, to)),
            End::To => ("To 100", to, UnreadRange(from, 100)),
        };

        look::slider_number(end == End::To, cx)
            .id(label)
            .role(Role::Button)
            .aria_label(label)
            .aria_value(value.to_string())
            .tab_index(0)
            .test_support()
            .child(value.to_string())
            .on_click(cx.listener(move |this, _, window, cx| this.set(whole, window, cx)))
    }
}

impl Render for UnreadSlider {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let line = look::slider_line(self.range.0, self.range.1, self.is_on(), cx);

        let track = look::slider_track(SliderTrack::new(&self.slider)).child(
            look::slider_bar(SliderIndicator::new(&self.slider), cx)
                .child(line)
                .child(self.thumb(End::From, window, cx))
                .child(self.thumb(End::To, window, cx)),
        );

        look::slider()
            .key_context(OWN_LETTERS)
            .child(self.number(End::From, cx))
            .child(
                Slider::new(&self.slider)
                    .accessibility_label("Percent unread")
                    .flex_1()
                    .min_w_0()
                    .child(track),
            )
            .child(self.number(End::To, cx))
    }
}

#[cfg(test)]
mod tests {
    use super::UnreadRange;
    use crate::api::Progress;

    #[test]
    fn a_range_has_what_is_unread_so_much_and_what_is_not_counted_yet() {
        let read = |seen, total| Some(Progress { seen, total });

        assert!(UnreadRange(1, 50).has(read(1, 2)));
        assert!(UnreadRange(1, 50).has(read(199, 200)));
        assert!(!UnreadRange(1, 50).has(read(2, 2)));
        assert!(!UnreadRange(1, 50).has(read(0, 0)));
        assert!(UnreadRange(1, 50).has(None));
        assert!(UnreadRange::ALL.has(read(0, 0)));
    }
}
