//! A font to choose, with a slider for each of its axes.

use super::number::{Chosen, Number, bar, field, put};
use super::reset;
use crate::look::{self, Axis, Letters, Typeface, tuner as style};
use gpui_kit::component::select::{SearchableVec, Select, SelectEvent, SelectState};
use gpui_kit::component::{IndexPath, Sizable as _};
use gpui_kit::*;
use std::collections::{BTreeMap, HashMap};
use std::time::Duration;

/// GPUI keeps every font that is made, so none is while an axis is still being dragged.
const REST: Duration = Duration::from_millis(100);

type Families = SearchableVec<SharedString>;

pub struct TypefaceRows {
    letters: Letters,
    now: Typeface,
    committed: Typeface,
    /// Where the axes of other fonts were left.
    left: HashMap<String, BTreeMap<String, f32>>,
    families: Entity<SelectState<Families>>,
    axes: Vec<(Axis, Entity<Number>)>,
    saving: Option<Task<()>>,
}

impl TypefaceRows {
    pub fn new(letters: Letters, committed: Typeface, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let now = letters.typeface();
        let names = look::families(letters == Letters::Code);
        let at = names.iter().position(|name| *name == now.family).map(IndexPath::new);
        let names: Vec<_> = names.into_iter().map(SharedString::from).collect();

        let families =
            cx.new(|cx| SelectState::new(SearchableVec::new(names), at, window, cx).searchable(true));

        cx.subscribe_in(&families, window, |this, _, event: &SelectEvent<Families>, window, cx| {
            if let SelectEvent::Confirm(Some(family)) = event {
                let axes = this.left.get(family.as_ref()).cloned().unwrap_or_default();
                this.choose(Typeface { family: family.to_string(), axes }, window, cx);
            }
        })
        .detach();

        let axes = Self::axes(&now, window, cx);
        Self { letters, now, committed, left: HashMap::new(), families, axes, saving: None }
    }

    fn axes(typeface: &Typeface, window: &mut Window, cx: &mut Context<Self>) -> Vec<(Axis, Entity<Number>)> {
        let axes = look::axes_of(&typeface.family).into_iter().map(|axis| {
            let value = typeface.axes.get(&axis.tag).copied().unwrap_or(axis.own);
            let number = cx.new(|cx| Number::new(value, axis.range, window, cx));
            let (tag, own) = (axis.tag.clone(), axis.own);

            cx.subscribe(&number, move |this, _, Chosen(value), cx| this.shift(&tag, *value, own, cx))
                .detach();

            (axis, number)
        });

        axes.collect()
    }

    fn shift(&mut self, tag: &str, value: f32, own: f32, cx: &mut Context<Self>) {
        if (value - own).abs() < f32::EPSILON {
            self.now.axes.remove(tag);
        } else {
            self.now.axes.insert(tag.to_owned(), value);
        }

        self.saving = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(REST).await;

            _ = this.update(cx, |this, cx| {
                this.saving = None;
                look::save_typeface(this.letters, &this.now, cx);
            });
        }));

        cx.notify();
    }

    fn choose(&mut self, typeface: Typeface, window: &mut Window, cx: &mut Context<Self>) {
        self.saving = None;
        look::save_typeface(self.letters, &typeface, cx);
        self.show(typeface, window, cx);
    }

    fn show(&mut self, typeface: Typeface, window: &mut Window, cx: &mut Context<Self>) {
        if typeface.family != self.now.family {
            let family = SharedString::from(&typeface.family);
            self.families.update(cx, |families, cx| families.set_selected_value(&family, window, cx));
            self.axes = Self::axes(&typeface, window, cx);
            let before = std::mem::replace(&mut self.now, typeface);
            self.left.insert(before.family, before.axes);
        } else {
            for (axis, number) in &self.axes {
                let value = typeface.axes.get(&axis.tag).copied().unwrap_or(axis.own);
                number.update(cx, |number, cx| number.follow(value, window, cx));
            }

            self.now = typeface;
        }

        cx.notify();
    }

    /// The file may be changed by hand too.
    pub fn follow(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let typeface = self.letters.typeface();

        if self.saving.is_none() && typeface != self.now {
            self.show(typeface, window, cx);
        }
    }

    fn family_row(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let name = self.letters.label();
        let label = format!("{name} font");

        let reset = (self.now.family != self.committed.family).then(|| {
            reset(&label, cx).on_click(cx.listener(|this, _, window, cx| {
                this.choose(this.committed.clone(), window, cx);
            }))
        });

        let select = Select::new(&self.families).accessibility_label(label).xsmall();

        style::row()
            .child(style::name(name))
            .child(style::select(select))
            .child(style::reset_place().children(reset))
    }

    fn axis_row(
        &self,
        axis: &Axis,
        number: &Entity<Number>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let label = SharedString::from(format!("{} {}", self.letters.label(), axis.name.to_lowercase()));
        let is_committed = self.now.family == self.committed.family;
        let committed = self.committed.axes.get(&axis.tag).filter(|_| is_committed);
        let before = committed.copied().unwrap_or(axis.own);
        let now = self.now.axes.get(&axis.tag).copied().unwrap_or(axis.own);

        let reset = ((now - before).abs() > f32::EPSILON).then(|| {
            let (tag, own, number) = (axis.tag.clone(), axis.own, number.clone());

            reset(&label, cx).on_click(cx.listener(move |this, _, window, cx| {
                put(&number, before, window, cx);
                this.shift(&tag, before, own, cx);
            }))
        });

        style::row()
            .child(style::name(axis.name.clone()))
            .child(bar(number, label.clone(), &[], window, cx))
            .child(field(number, label, cx))
            .child(style::reset_place().children(reset))
    }
}

impl Render for TypefaceRows {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let axes: Vec<_> = self
            .axes
            .iter()
            .map(|(axis, number)| self.axis_row(axis, number, window, cx).into_any_element())
            .collect();

        style::group().child(self.family_row(cx)).children(axes)
    }
}
