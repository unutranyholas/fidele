//! Where windows go and how a drag changes them, in pixels of the whole app's window; they stay under its title bar.

use crate::look::design;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Frame {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Extent {
    pub width: f32,
    pub height: f32,
}

/// The app's title bar is as high as those of windows.
fn bar() -> f32 {
    design().title.height
}

fn margin() -> f32 {
    design().window.margin
}

fn smallest() -> Extent {
    Extent { width: design().window.narrowest, height: design().window.lowest }
}

/// Sizes keep to the grid: a width by two cells, so that each half of a diff has whole ones.
fn cells() -> Extent {
    Extent { width: 2. * design().grid.cell, height: design().grid.cell }
}

impl Frame {
    pub fn right(&self) -> f32 {
        self.x + self.width
    }

    pub fn bottom(&self) -> f32 {
        self.y + self.height
    }

    /// The smallest frame around both.
    pub fn around(&self, other: &Self) -> Self {
        let (x, y) = (self.x.min(other.x), self.y.min(other.y));
        let (right, bottom) = (self.right().max(other.right()), self.bottom().max(other.bottom()));

        Self { x, y, width: right - x, height: bottom - y }
    }

    /// The part inside another frame, if there is any.
    pub fn within(&self, clip: &Self) -> Option<Self> {
        let (x, y) = (self.x.max(clip.x), self.y.max(clip.y));
        let (right, bottom) = (self.right().min(clip.right()), self.bottom().min(clip.bottom()));

        (x < right && y < bottom).then_some(Self { x, y, width: right - x, height: bottom - y })
    }
}

/// Keeps a window from a larger screen reachable: its title bar on screen, no larger than the screen.
pub fn on_screen(frame: Frame, screen: Extent) -> Frame {
    let width = frame.width.min(screen.width - 2. * margin());
    let height = frame.height.min(screen.height - bar() - 2. * margin());

    Frame {
        x: frame.x.max(margin() - width + 120.).min(screen.width - 120.),
        y: frame.y.max(bar()).min(screen.height - 40.),
        width,
        height,
    }
}

/// To the right of something, or to the left when there is no room.
fn beside(around: Frame, size: Extent, top: f32, gap: f32, screen: Extent) -> Frame {
    let mut x = around.right() + gap;

    if x + size.width > screen.width - margin() {
        x = around.x - gap - size.width;
    }

    if x < margin() {
        x = screen.width - size.width - margin();
    }

    let y = top.max(bar() + margin()).min(screen.height - size.height - margin());
    Frame { x, y, width: size.width, height: size.height }
}

/// What a window is opened from: the place itself, and the window it is in, if any.
#[derive(Clone, Copy, Debug)]
pub struct From {
    pub place: Frame,
    pub around: Frame,
}

/// Beside what was clicked, or in a cascade at the right edge.
pub fn opening(size: Extent, from: Option<From>, count: usize, screen: Extent) -> Frame {
    if let Some(From { place, around }) = from {
        beside(around, size, place.y - 80., design().window.apart, screen)
    } else {
        let step = (count % 6) as f32 * design().window.cascade;
        let x = screen.width - size.width - margin() - step;
        Frame { x, y: bar() + margin() + step, width: size.width, height: size.height }
    }
}

/// A comment goes beside its window at its lines, below the comments already there.
pub fn note(around: Option<Frame>, top: Option<f32>, height: f32, others: &[Frame], screen: Extent) -> Frame {
    let size = Extent { width: design().note.width, height };
    let top = top.or(around.map(|around| around.y)).unwrap_or(bar() + margin());

    let frame = match around {
        Some(around) => beside(around, size, top - 8., design().note.apart, screen),
        None => Frame { x: margin(), y: top, width: size.width, height: size.height },
    };

    below(frame, others)
}

/// Moved down past every frame it would cover.
fn below(frame: Frame, others: &[Frame]) -> Frame {
    let mut others = others.to_vec();
    others.sort_by(|a, b| a.y.total_cmp(&b.y));

    others.iter().fold(frame, |frame, other| {
        if frame.within(other).is_some() { Frame { y: other.bottom() + 12., ..frame } } else { frame }
    })
}

/// How high a thread with this many messages opens.
pub fn thread_height(messages: usize) -> f32 {
    let design = design();
    let note = &design.note;
    (note.draft + messages as f32 * note.message).min(note.tallest)
}

/// Wide enough for two columns of a diff where there is room.
pub fn fit_diff(code: Extent, from: Option<From>, screen: Extent) -> Extent {
    let right = from.map_or(0., |from| from.place.right());
    let room = screen.width - right - design().window.apart - margin();

    Extent { width: code.width.max(within(room, cells().width).min(2. * code.width)), ..code }
}

/// The most whole cells there is room for.
fn within(room: f32, cell: f32) -> f32 {
    (room / cell).floor() * cell
}

fn holding(length: f32, cell: f32) -> f32 {
    (length / cell).ceil() * cell
}

/// Just wide enough for the longest line, and tall enough for what is `inside`, within the screen.
pub fn fit_code(text: &str, char_width: f32, inside: f32, screen: Extent) -> Extent {
    let lines = text.split('\n').count();
    let longest = text.split('\n').map(|line| line.replace('\t', "  ").chars().count()).max().unwrap_or(0);
    let gutter = lines.to_string().len() as f32 * char_width + 40.;
    let width = gutter + longest as f32 * char_width + 48.;
    let height = design().title.height + inside;

    Extent {
        width: holding(width.max(design().window.opens_narrowest), cells().width)
            .min(within(screen.width * design().window.opens_widest_part, cells().width)),
        height: holding(height.max(design().window.opens_lowest), cells().height)
            .min(within(screen.height - bar() - 2. * margin(), cells().height))
            .min(design().window.opens_tallest),
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Side {
    /// The left or the top one.
    Start,
    End,
}

/// What a drag moves: the whole window, or some of its sides.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Grip {
    Title,
    Edge { across: Option<Side>, down: Option<Side> },
}

/// A window dragged by `(x, y)` from where it was.
pub fn dragged(frame: Frame, grip: Grip, (x, y): (f32, f32)) -> Frame {
    match grip {
        Grip::Title => Frame { x: frame.x + x, y: frame.y + y, ..frame },
        Grip::Edge { across, down } => {
            let (x, width) = stretched(frame.x, frame.width, across, x, (smallest().width, cells().width));
            let (y, height) = stretched(frame.y, frame.height, down, y, (smallest().height, cells().height));
            Frame { x, y, width, height }
        }
    }
}

fn stretched(
    start: f32,
    length: f32,
    side: Option<Side>,
    by: f32,
    (smallest, cell): (f32, f32),
) -> (f32, f32) {
    let whole = |length: f32| ((length / cell).round() * cell).max(smallest);

    match side {
        None => (start, length),
        Some(Side::End) => (start, whole(length + by)),
        Some(Side::Start) => {
            let shorter = whole(length - by);
            (start + length - shorter, shorter)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SCREEN: Extent = Extent { width: 1400., height: 800. };

    fn frame(x: f32, y: f32, width: f32, height: f32) -> Frame {
        Frame { x, y, width, height }
    }

    fn edge(across: Option<Side>, down: Option<Side>) -> Grip {
        Grip::Edge { across, down }
    }

    #[test]
    fn a_window_from_a_larger_screen_is_where_a_hand_can_reach_it() {
        assert_eq!(
            on_screen(frame(9000., -50., 3000., 3000.), SCREEN),
            frame(1280., bar(), 1400. - 2. * margin(), 800. - bar() - 2. * margin())
        );
        assert_eq!(
            on_screen(frame(-900., 790., 500., 400.), SCREEN),
            frame(margin() - 380., 760., 500., 400.)
        );
    }

    #[test]
    fn a_window_opens_to_the_right_of_what_it_came_from_or_to_the_left() {
        let size = Extent { width: 500., height: 400. };
        let apart = design().window.apart;
        let from = |around: Frame| Some(From { place: frame(around.x, 300., 50., 20.), around });

        assert_eq!(
            opening(size, from(frame(0., 0., 256., 800.)), 0, SCREEN),
            frame(256. + apart, 220., 500., 400.)
        );
        assert_eq!(
            opening(size, from(frame(800., 0., 500., 500.)), 0, SCREEN),
            frame(300. - apart, 220., 500., 400.)
        );
        assert_eq!(
            opening(size, from(frame(300., 0., 900., 500.)), 0, SCREEN),
            frame(900. - margin(), 220., 500., 400.)
        );
    }

    #[test]
    fn each_edge_and_corner_moves_only_its_own_sides_by_whole_cells() {
        let Extent { width: across, height: down } = cells();
        let (x, y) = (400., 200.);
        let before = frame(x, y, 31. * across + 1., 38. * down + 1.);
        let (right, bottom) = (before.right(), y + before.height);
        let (start, end) = (Some(Side::Start), Some(Side::End));
        let by = (2.2 * across, 4.2 * down);

        assert_eq!(dragged(before, Grip::Title, (40., 30.)), Frame { x: 440., y: 230., ..before });
        assert_eq!(dragged(before, edge(end, None), by), Frame { width: 33. * across, ..before });
        let wider = Frame { x: right - 29. * across, width: 29. * across, ..before };
        assert_eq!(dragged(before, edge(start, None), by), wider);
        let lower = Frame { y: bottom - 34. * down, height: 34. * down, ..before };
        assert_eq!(dragged(before, edge(None, start), by), lower);
        let corner = Frame { height: 42. * down, ..wider };
        assert_eq!(dragged(before, edge(start, end), by), corner);
    }

    #[test]
    fn a_window_stays_large_enough_and_its_other_side_in_its_place() {
        let before = frame(400., 200., 500., 300.);
        let corner = |side| edge(Some(side), Some(side));
        let Extent { width, height } = smallest();

        assert_eq!(dragged(before, corner(Side::End), (-480., -290.)), frame(400., 200., width, height));
        let from_start = frame(900. - width, 500. - height, width, height);
        assert_eq!(dragged(before, corner(Side::Start), (480., 290.)), from_start);
    }

    #[test]
    fn a_comment_goes_beside_its_window_below_the_others() {
        let around = Some(frame(300., 40., 500., 400.));
        let first = note(around, Some(200.), 150., &[], SCREEN);
        let at = |y| Frame { y, ..first };

        assert_eq!(first, frame(800. + design().note.apart, 192., design().note.width, 150.));
        assert_eq!(note(around, Some(210.), 150., &[first], SCREEN), at(354.));
        assert_eq!(note(around, Some(600.), 150., &[first], SCREEN), at(592.));
    }

    #[test]
    fn a_diff_is_twice_as_wide_as_its_code_where_there_is_room() {
        let code = Extent { width: 400., height: 300. };
        let from = |right| Some(From { place: frame(0., 0., right, 20.), around: frame(0., 0., right, 20.) });
        let room = 1400. - 700. - design().window.apart - margin();

        assert_eq!(fit_diff(code, from(256.), SCREEN).width, 800.);
        assert_eq!(fit_diff(code, from(700.), SCREEN).width, (room / cells().width).floor() * cells().width);
        assert_eq!(fit_diff(code, from(1200.), SCREEN).width, 400.);
    }

    #[test]
    fn code_gets_a_window_of_its_size_within_the_screen() {
        let design = design();
        let window = &design.window;
        let Extent { width: across, height: down } = cells();
        let up = |length: f32, cell: f32| (length / cell).ceil() * cell;

        let least =
            Extent { width: up(window.opens_narrowest, across), height: up(window.opens_lowest, down) };
        assert_eq!(fit_code("a", 7., 36., SCREEN), least);
        let long = format!("{}\n{}", "x".repeat(60), "\n".repeat(8));
        let height = up(bar() + 216., down);
        assert_eq!(fit_code(&long, 7., 216., SCREEN), Extent { width: up(516., across), height });
        let huge = format!("{}{}", "x".repeat(900), "\n".repeat(900));
        let Extent { width, height } = fit_code(&huge, 7., 9000., SCREEN);
        assert!((0. ..across).contains(&(1400. * window.opens_widest_part - width)));
        assert!(height <= window.opens_tallest && height + bar() + 2. * margin() <= 800.);
    }
}
