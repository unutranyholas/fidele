//! A diagram that is wider than its place can be looked at closer.

use gpui_kit::{Point, Size, point};

/// Of one key; a button makes two of them.
pub const STEP: f32 = 1.25;
/// How far an arrow key goes.
pub const MOVE: f32 = 48.;
const LARGEST: f32 = 3.;
/// Closer to the whole picture than this is the whole picture.
const NEARLY: f32 = 1.001;

/// How a picture stands in its place, whole and scaled to fit, or a part of it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Fit {
    /// The picture's own size.
    pub whole: Size<f32>,
    /// What it takes when it is shown whole.
    pub shown: Size<f32>,
    /// What there is for a part of it.
    pub room: Size<f32>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Part {
    pub scale: f32,
    /// The place in the picture that is at the corner of the room.
    pub corner: Point<f32>,
}

impl Fit {
    pub fn scale(&self) -> f32 {
        self.shown.width / self.whole.width
    }

    pub fn is_scaled(&self) -> bool {
        self.scale() < 0.999
    }

    pub fn largest(&self) -> f32 {
        self.scale().max(LARGEST)
    }

    /// The part to show at another scale, with what is `at` a place staying there; none for the whole picture.
    pub fn zoomed(&self, from: Option<Part>, scale: f32, at: Point<f32>) -> Option<Part> {
        let scale = scale.clamp(self.scale(), self.largest());

        if scale <= self.scale() * NEARLY {
            return None;
        }

        let Part { scale: before, corner } =
            from.unwrap_or(Part { scale: self.scale(), corner: point(0., 0.) });

        let corner = point(corner.x + at.x / before - at.x / scale, corner.y + at.y / before - at.y / scale);

        Some(self.kept_inside(Part { scale, corner }))
    }

    /// The same part after the picture was dragged so far.
    pub fn moved(&self, part: Part, by: Point<f32>) -> Part {
        let corner = point(part.corner.x - by.x / part.scale, part.corner.y - by.y / part.scale);
        self.kept_inside(Part { corner, ..part })
    }

    /// Nothing outside of the picture is shown while there is more of it to show.
    fn kept_inside(&self, Part { scale, corner }: Part) -> Part {
        let kept = |at: f32, room: f32, whole: f32| {
            let most = whole - room / scale;
            if most <= 0. { at.clamp(most, 0.) } else { at.clamp(0., most) }
        };

        Part {
            scale,
            corner: point(
                kept(corner.x, self.room.width, self.whole.width),
                kept(corner.y, self.room.height, self.whole.height),
            ),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{Fit, Part};
    use gpui_kit::{point, size};

    /// A picture of 1000 by 400, shown at a half.
    fn fit() -> Fit {
        Fit { whole: size(1000., 400.), shown: size(500., 200.), room: size(500., 200.) }
    }

    #[test]
    fn what_is_under_the_pointer_stays_there() {
        let twice = fit().zoomed(None, 1., point(250., 100.));
        assert_eq!(twice, Some(Part { scale: 1., corner: point(250., 100.) }));

        let closer = fit().zoomed(twice, 2., point(250., 100.));
        assert_eq!(closer, Some(Part { scale: 2., corner: point(375., 150.) }));
    }

    #[test]
    fn it_goes_no_further_than_the_whole_and_three_times() {
        assert_eq!(fit().zoomed(None, 0.2, point(0., 0.)), None);
        assert_eq!(fit().zoomed(None, 9., point(0., 0.)).map(|part| part.scale), Some(3.));
    }

    #[test]
    fn a_part_stays_inside_the_picture() {
        let part = Part { scale: 1., corner: point(100., 100.) };

        assert_eq!(fit().moved(part, point(-50., 20.)).corner, point(150., 80.));
        assert_eq!(fit().moved(part, point(900., -900.)).corner, point(0., 200.));
    }
}
