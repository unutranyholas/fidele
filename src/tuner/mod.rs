//! A window where each hue makes a palette, whose steps are chosen for what has a colour, and with a slider for each size.
//! What they do is seen at once in the others, and is kept in the design's file.

mod number;
mod typeface;

use crate::look::{self, Design, Letters, Palette, Part, Range, Tint, tuner as style};
use gpui_kit::component::button::Button;
use gpui_kit::component::scroll::ScrollableElement as _;
use gpui_kit::component::{ActiveTheme as _, IconName, Theme, ThemeMode, ThemeRegistry};
use gpui_kit::*;
use indexmap::IndexMap;
use number::{Chosen, Number, bar, field, put};
use typeface::TypefaceRows;

/// How many colours are along the bar of a slider.
const STOPS: usize = 48;
/// Of what is on a bar: the colour itself, counted from 0.
const SOLID: usize = 8;

#[derive(Clone, Copy)]
enum Channel {
    Hue,
    Intensity,
}

impl Channel {
    const ALL: [Self; 2] = [Self::Hue, Self::Intensity];

    fn range(self) -> Range {
        let (most, step) = match self {
            Self::Hue => (360., 1.),
            Self::Intensity => (150., 5.),
        };

        Range { least: 0., most, step }
    }

    /// In degrees, or in percent.
    fn of(self, tint: Tint) -> f32 {
        match self {
            Self::Hue => tint.hue,
            Self::Intensity => tint.intensity * 100.,
        }
    }

    fn put(self, tint: Tint, value: f32) -> Tint {
        match self {
            Self::Hue => Tint { hue: value, ..tint },
            Self::Intensity => Tint { intensity: value / 100., ..tint },
        }
    }

    fn label(self, palette: Palette) -> SharedString {
        let name = palette.label();

        match self {
            Self::Hue => format!("{name} hue"),
            Self::Intensity => format!("{name} intensity"),
        }
        .into()
    }

    fn colours(self, tint: Tint, cx: &App) -> Vec<Hsla> {
        let most = self.range().most;
        let at = |stop: usize| self.put(tint, most * stop as f32 / (STOPS - 1) as f32);
        (0..STOPS).map(|stop| look::scale(at(stop), cx)[SOLID]).collect()
    }
}

pub struct Tuner {
    /// Of each palette.
    channels: [[Entity<Number>; 2]; Palette::ALL.len()],
    typefaces: [Entity<TypefaceRows>; 2],
    /// By the group and the name of a size.
    sizes: IndexMap<String, IndexMap<String, Entity<Number>>>,
    committed: Design,
}

impl Tuner {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let channels = Palette::ALL.map(|palette| {
            Channel::ALL.map(|channel| {
                let value = channel.of(look::tint(palette));

                number(value, channel.range(), window, cx, move |value, cx| {
                    look::save_tint(palette, channel.put(look::tint(palette), value), cx);
                })
            })
        });

        let committed = look::committed_design();
        let before = &committed.sizes;
        look::look_again();

        let typefaces = Letters::ALL.map(|letters| {
            let before = match letters {
                Letters::Interface => committed.fonts.interface.clone(),
                Letters::Code => committed.fonts.code.clone(),
            };

            cx.new(|cx| TypefaceRows::new(letters, before, window, cx))
        });

        let sizes = look::design().sizes.clone().into_iter().map(|(group, sizes)| {
            let numbers = sizes.into_iter().map(|(name, value)| {
                let before = before.get(&group).and_then(|sizes| sizes.get(&name));
                let range = look::range_of(&group, &name, before.copied().unwrap_or(value));
                let path = [group.clone(), name.clone()];
                (name, number(value, range, window, cx, move |value, cx| save_size(&path, value, cx)))
            });

            (group.clone(), numbers.collect())
        });

        let sizes = sizes.collect();
        // The file may be changed by hand too.
        cx.observe_global_in::<ThemeRegistry>(window, Self::follow).detach();
        cx.on_release(|_, cx| Theme::sync_system_appearance(None, cx)).detach();
        Self { channels, typefaces, sizes, committed }
    }

    fn follow(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        for (palette, numbers) in Palette::ALL.into_iter().zip(&self.channels) {
            for (channel, number) in Channel::ALL.into_iter().zip(numbers) {
                number.update(cx, |number, cx| number.follow(channel.of(look::tint(palette)), window, cx));
            }
        }

        for typeface in &self.typefaces {
            typeface.update(cx, |typeface, cx| typeface.follow(window, cx));
        }

        let design = look::design();

        for (group, numbers) in &self.sizes {
            for (name, number) in numbers {
                if let Some(value) = design.sizes.get(group).and_then(|sizes| sizes.get(name)) {
                    number.update(cx, |number, cx| number.follow(*value, window, cx));
                }
            }
        }
    }

    fn themes(cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let now = cx.theme().mode;

        style::themes().children([("Light", ThemeMode::Light), ("Dark", ThemeMode::Dark)].map(
            |(label, mode)| {
                style::choice(mode == now, cx)
                    .id(label)
                    .role(Role::Button)
                    .aria_label(label)
                    .test_support()
                    .child(label)
                    .on_click(cx.listener(move |_, _, _, cx| Theme::change(mode, None, cx)))
            },
        ))
    }

    fn palette(&self, index: usize, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let (palette, numbers) = (Palette::ALL[index], self.channels[index].clone());
        let tint = look::tint(palette);
        let before = self.committed.tints[&palette];

        let channels = Channel::ALL.map(|channel| {
            let colours = channel.colours(tint, cx);
            let number = &numbers[channel as usize];
            let bar = bar(number, channel.label(palette), &colours, window, cx);
            style::channel(bar, field(number, channel.label(palette), cx))
        });

        let reset = (tint != before).then(|| {
            reset(&format!("{} hue", palette.label()), cx).on_click(move |_, window, cx| {
                look::save_tint(palette, before, cx);

                for (channel, number) in Channel::ALL.into_iter().zip(&numbers) {
                    put(number, channel.of(before), window, cx);
                }
            })
        });

        let steps = look::scale(tint, cx);

        style::group()
            .child(
                style::channels()
                    .id(palette.label())
                    .role(Role::Group)
                    .aria_label(palette.label())
                    .aria_value(format!("{:.0}° {:.0}%", tint.hue, tint.intensity * 100.))
                    .test_support()
                    .child(style::group_name(palette.label()).h(style::ROW).flex().items_center())
                    .children(channels)
                    .child(style::reset_place().children(reset)),
            )
            .children(
                palette.parts().iter().map(|part| part_row(*part, self.committed.steps[part], &steps, cx)),
            )
    }

    fn sizes(&self, window: &mut Window, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let design = look::design();
        let (now, before) = (&design.sizes, &self.committed.sizes);

        let groups = self.sizes.iter().map(|(group, numbers)| {
            let rows = numbers.iter().filter_map(|(name, number)| {
                let value = *now.get(group)?.get(name)?;
                let before = before.get(group).and_then(|sizes| sizes.get(name)).copied();
                Some(size_row([group, name], value, before, number, window, cx).into_any_element())
            });

            let rows: Vec<_> = rows.collect();
            let heading = style::row().child(style::group_name(look::words(group)));
            style::group().child(heading).children(rows).into_any_element()
        });

        groups.collect()
    }
}

fn save_size([group, name]: &[String; 2], value: f32, cx: &mut App) {
    look::save_number(&[group, name], value);
    cx.refresh_windows();
}

fn size_row(
    [group, name]: [&String; 2],
    value: f32,
    before: Option<f32>,
    number: &Entity<Number>,
    window: &mut Window,
    cx: &mut App,
) -> impl IntoElement + use<> {
    let label = format!("{} {}", look::words(group), look::words(name).to_lowercase());
    let changed = before.filter(|before| (before - value).abs() > f32::EPSILON);

    let reset = changed.map(|before| {
        let (path, number) = ([group.clone(), name.clone()], number.clone());

        reset(&label, cx).on_click(move |_, window, cx| {
            save_size(&path, before, cx);
            put(&number, before, window, cx);
        })
    });

    style::row()
        .child(style::name(look::words(name)))
        .child(bar(number, label.clone().into(), &[], window, cx))
        .child(field(number, label.into(), cx))
        .child(style::reset_place().children(reset))
}

/// What a colour is for, with the steps it can take.
fn part_row(part: Part, before: usize, steps: &[Hsla], cx: &App) -> impl IntoElement + use<> {
    let chosen = look::step(part);

    let steps = steps.iter().zip(1..).map(|(color, step)| {
        let label = SharedString::from(format!("{} {step}", part.label()));

        style::swatch(*color, step == chosen, cx)
            .id(label.clone())
            .role(Role::Button)
            .aria_label(label)
            .aria_selected(step == chosen)
            .test_support()
            .on_click(move |_, _, cx| look::save_step(part, step, cx))
    });

    let reset = (chosen != before)
        .then(|| reset(part.label(), cx).on_click(move |_, _, cx| look::save_step(part, before, cx)));

    style::row()
        .child(style::name(part.label()))
        .child(style::swatches().children(steps))
        .child(style::reset_place().children(reset))
}

fn number(
    value: f32,
    range: Range,
    window: &mut Window,
    cx: &mut Context<Tuner>,
    save: impl Fn(f32, &mut App) + 'static,
) -> Entity<Number> {
    let number = cx.new(|cx| Number::new(value, range, window, cx));
    cx.subscribe(&number, move |_, _, Chosen(value), cx| save(*value, cx)).detach();
    number
}

fn reset(of: &str, cx: &App) -> Button {
    let label = format!("Reset {of}");
    look::title_button(label.clone(), IconName::Undo2, cx).size(px(20.)).accessibility_label(label)
}

impl Render for Tuner {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let palettes: Vec<_> =
            (0..Palette::ALL.len()).map(|at| self.palette(at, window, cx).into_any_element()).collect();

        let sizes = self.sizes(window, cx);
        let heading = style::row().child(style::group_name("Fonts"));
        let fonts = style::group().child(heading).children(self.typefaces.clone());

        style::tuner(cx)
            .child(Self::themes(cx))
            .children(palettes)
            .child(fonts)
            .children(sizes)
            .overflow_y_scrollbar()
    }
}
