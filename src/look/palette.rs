//! Twelve steps of a colour from its hue, as Radix makes them: 1 and 2 are backgrounds, 3 to 5 what lies on them,
//! 6 to 8 lines, 9 and 10 the colour itself, 11 and 12 text. A step does the same in the light theme and in the dark one.

use super::radix::SCALES;
use gpui_kit::component::oklch;
use gpui_kit::*;
use serde::{Deserialize, Serialize};
use std::sync::LazyLock;

pub const STEPS: usize = 12;
/// The colour itself, counted from 0.
const SOLID: usize = 8;
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Tint {
    /// In degrees.
    pub hue: f32,
    /// Of the chroma that Radix gives the hue; without any it is a grey.
    pub intensity: f32,
}

#[derive(Clone, Copy, Debug)]
struct Shade {
    lightness: f32,
    chroma: f32,
    hue: f32,
}

impl Shade {
    /// Björn Ottosson's matrices, as in the way back that GPUI Kit has.
    #[expect(clippy::many_single_char_names, reason = "the names of the colour spaces' axes")]
    fn of(color: Hsla) -> Self {
        let linear = |part: f32| {
            if part <= 0.04045 { part / 12.92 } else { ((part + 0.055) / 1.055).powf(2.4) }
        };

        let rgb = color.to_rgb();
        let (r, g, b) = (linear(rgb.r), linear(rgb.g), linear(rgb.b));
        let l = (0.412_221_46 * r + 0.536_332_55 * g + 0.051_445_995 * b).cbrt();
        let m = (0.211_903_5 * r + 0.680_699_5 * g + 0.107_396_96 * b).cbrt();
        let s = (0.088_302_46 * r + 0.281_718_85 * g + 0.629_978_7 * b).cbrt();
        let across = 1.977_998_5 * l - 2.428_592_2 * m + 0.450_593_7 * s;
        let up = 0.025_904_037 * l + 0.782_771_77 * m - 0.808_675_77 * s;

        Self {
            lightness: 0.210_454_26 * l + 0.793_617_8 * m - 0.004_072_047 * s,
            chroma: across.hypot(up),
            hue: up.atan2(across).to_degrees().rem_euclid(360.),
        }
    }
}

/// By the hues of their solid colours, which are the same in both themes.
static SHADES: LazyLock<Vec<[[Shade; STEPS]; 2]>> = LazyLock::new(|| {
    let mut shades: Vec<_> = SCALES
        .iter()
        .map(|themes| themes.map(|scale| scale.map(|color| Shade::of(rgb(color).into()))))
        .collect();

    shades.sort_by(|a, b| a[0][SOLID].hue.total_cmp(&b[0][SOLID].hue));
    shades
});

/// The steps on a background of the theme.
pub fn scale(Tint { hue, intensity }: Tint, is_dark: bool, back: Hsla) -> [Hsla; STEPS] {
    let hue_of = |scale: &[[Shade; STEPS]; 2]| scale[0][SOLID].hue;
    let after = SHADES.partition_point(|scale| hue_of(scale) <= hue);
    let (before, after) = (&SHADES[(after + SHADES.len() - 1) % SHADES.len()], &SHADES[after % SHADES.len()]);
    let from = |start: f32, end: f32| (end - start).rem_euclid(360.);
    let part = from(hue_of(before), hue) / from(hue_of(before), hue_of(after));
    let theme = usize::from(is_dark);

    let mix = |step: usize, value: fn(&Shade) -> f32| {
        let (before, after) = (value(&before[theme][step]), value(&after[theme][step]));
        before + (after - before) * part
    };

    // Radix has nearly black pages: on a lighter one the steps start from it, and the last ones stay.
    let lift = if is_dark { Shade::of(back).lightness - mix(0, |shade| shade.lightness) } else { 0. };

    std::array::from_fn(|step| {
        let left = 1. - step as f32 / (STEPS - 1) as f32;

        oklch(
            mix(step, |shade| shade.lightness) + lift * left,
            mix(step, |shade| shade.chroma) * intensity,
            hue,
        )
    })
}

/// A transparent colour that looks on the background as this one does. The less opaque it is, the less of its hue is left
/// on other backgrounds.
pub fn see_through(color: Hsla, back: Hsla, least_opacity: f32) -> Hsla {
    let (color, back) = (color.to_rgb(), back.to_rgb());
    let parts = [(color.r, back.r), (color.g, back.g), (color.b, back.b)];
    let end = if parts.iter().any(|(color, back)| color > back) { 1. } else { 0. };

    let opacity = parts
        .iter()
        .filter(|(_, back)| (end - back).abs() > f32::EPSILON)
        .map(|(color, back)| (color - back) / (end - back))
        .fold(least_opacity, f32::max);

    if opacity <= 0. {
        return transparent_black();
    }

    let [r, g, b] = parts.map(|(color, back)| ((color - back * (1. - opacity)) / opacity).clamp(0., 1.));
    Rgba { r, g, b, a: opacity }.into()
}

#[cfg(test)]
mod tests {
    use super::{SOLID, STEPS, Shade, Tint, scale, see_through};
    use gpui_kit::component::Colorize as _;
    use gpui_kit::{Hsla, rgb, white};

    fn color(hex: u32) -> Hsla {
        rgb(hex).into()
    }

    #[test]
    fn red_has_the_numbers_it_has_in_css() {
        let red = Shade::of(color(0xff0000));

        assert!((red.lightness - 0.628).abs() < 0.001, "{red:?}");
        assert!((red.chroma - 0.2577).abs() < 0.001, "{red:?}");
        assert!((red.hue - 29.23).abs() < 0.1, "{red:?}");
    }

    #[test]
    fn the_hue_of_a_radix_scale_gives_its_solid_colour() {
        for solid in [0xe5484d, 0x46a758, 0x6e56cf, 0xffc53d, 0xe93d82] {
            let hue = Shade::of(color(solid)).hue;

            for (is_dark, back) in [(false, 0xffffff), (true, 0x111111)] {
                let made = Shade::of(scale(Tint { hue, intensity: 1. }, is_dark, color(back))[SOLID]);
                let expected = Shade::of(color(solid));
                assert!((made.lightness - expected.lightness).abs() < 0.01, "{made:?}, not {expected:?}");
                assert!((made.chroma - expected.chroma).abs() < 0.01, "{made:?}, not {expected:?}");
            }
        }
    }

    #[test]
    fn neighbouring_hues_have_neighbouring_colours_all_the_way_round() {
        let at = |hue: usize| scale(Tint { hue: (hue % 360) as f32, intensity: 1. }, false, white());

        for hue in 0..360 {
            let (now, next) = (at(hue), at(hue + 1));

            for step in 0..STEPS {
                let by = Shade::of(now[step]).lightness - Shade::of(next[step]).lightness;
                assert!(by.abs() < 0.03, "step {step} at {hue} by {by}");
            }
        }
    }

    #[test]
    fn a_colour_seen_through_looks_the_same_on_its_background() {
        for back in [0xffffff, 0x24292e] {
            for hex in [0xe1d9ff, 0x33255b, 0xffcdce, 0xc4c4c4] {
                for least_opacity in [0., 0.5] {
                    let seen = see_through(color(hex), color(back), least_opacity);
                    assert_eq!(color(back).blend(seen).to_hex(), color(hex).to_hex());
                    assert!(seen.a >= least_opacity);
                }
            }
        }

        assert!(see_through(white(), white(), 0.).a.abs() < f32::EPSILON);
    }
}
