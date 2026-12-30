//! The threads from windows to what they were opened from, drawn in each window's own layer.

use super::placement::{Extent, Frame};
use crate::api::Lines;
use crate::look::design;
use crate::screen::{Area, Host, Origin};
use gpui_kit::component::ActiveTheme as _;
use gpui_kit::*;
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

type Spot = (f32, f32);

/// What was drawn where in this frame, in pixels of the whole window.
#[derive(Default)]
pub struct Drawn {
    pub screen: Extent,
    areas: HashMap<Area, Marks>,
    /// Where each window or doc shows its lines.
    hosts: HashMap<Host, Body>,
}

#[derive(Default)]
struct Marks {
    clip: Frame,
    marks: HashMap<String, Frame>,
}

#[derive(Default)]
struct Body {
    clip: Frame,
    /// By file and line.
    lines: HashMap<(String, usize), Frame>,
}

/// Windows and the sidebar tell here where their parts are; the threads, painted after all are laid out, read it in the same frame.
pub type Places = Rc<RefCell<Drawn>>;

pub fn frame_of(bounds: Bounds<Pixels>) -> Frame {
    Frame {
        x: bounds.left().into(),
        y: bounds.top().into(),
        width: bounds.size.width.into(),
        height: bounds.size.height.into(),
    }
}

impl Drawn {
    /// An area is laid out: forgets its marks of the frame before.
    pub fn begin_area(&mut self, area: Area, clip: Frame) {
        self.areas.insert(area, Marks { clip, marks: HashMap::new() });
    }

    pub fn mark_at(&mut self, area: Area, key: &str, frame: Frame) {
        self.areas.entry(area).or_default().marks.insert(key.to_owned(), frame);
    }

    /// A window's body or a doc is laid out: forgets its lines of the frame before.
    pub fn begin_host(&mut self, host: Host, clip: Frame) {
        self.hosts.insert(host, Body { clip, lines: HashMap::new() });
    }

    /// Only lines that something is tied to have to be told.
    pub fn line_at(&mut self, host: &Host, path: &str, line: usize, frame: Frame) {
        if let Some(body) = self.hosts.get_mut(host) {
            body.lines.insert((path.to_owned(), line), frame);
        }
    }

    pub fn body(&self, host: &Host) -> Option<Frame> {
        self.hosts.get(host).map(|body| body.clip)
    }

    /// What is in sight of a file's lines.
    pub fn lines(&self, host: &Host, path: &str, (from, to): Lines) -> Option<Frame> {
        let body = self.hosts.get(host)?;
        let lines = body.lines.iter().filter(|((file, line), _)| file == path && (from..=to).contains(line));

        let lines = lines.map(|(_, frame)| *frame).reduce(|a, b| a.around(&b))?;
        // Told are the numbers of the lines, which go on to the right edge.
        Frame { width: body.clip.right() - lines.x, ..lines }.within(&body.clip)
    }

    /// Where a thread starts, or nothing while that place is out of sight.
    pub fn start(&self, origin: &Origin) -> Option<Frame> {
        match origin {
            Origin::Mark { area, key } => {
                let area = self.areas.get(area)?;
                area.marks.get(key)?.within(&area.clip)
            }
            Origin::Name { panel, path, line, left, width } => {
                let body = self.hosts.get(&Host::Window(*panel))?;
                let line = body.lines.get(&(path.clone(), *line))?;
                Frame { x: body.clip.x + left, width: *width, ..*line }.within(&body.clip)
            }
        }
    }
}

/// What a window's thread is tied to.
#[derive(Clone, Debug)]
pub enum Tie {
    Origin(Origin),
    /// A comment's lines.
    Lines {
        host: Host,
        path: String,
        lines: Lines,
    },
}

impl Tie {
    fn start(&self, drawn: &Drawn) -> Option<Frame> {
        match self {
            Self::Origin(origin) => drawn.start(origin),
            Self::Lines { host, path, lines } => drawn.lines(host, path, *lines),
        }
    }
}

#[derive(Debug, PartialEq)]
struct Curve {
    start: Spot,
    bends: (Spot, Spot),
    end: Spot,
}

fn nearest(frame: Frame, (x, y): Spot) -> Spot {
    (x.max(frame.x).min(frame.right()), y.max(frame.y).min(frame.bottom()))
}

fn towards(from: f32, to: f32, by: f32) -> f32 {
    if from < to {
        by
    } else if from > to {
        -by
    } else {
        0.
    }
}

/// The middle of a row's side, but of many lines the place nearest to the window.
fn start_of(from: Frame, to: Frame) -> Spot {
    let (x, y) = nearest(from, (to.x + to.width / 2., to.y + to.height / 2.));
    let is_beside = to.x >= from.right() || to.right() <= from.x;

    if is_beside && from.height <= LOW { (x, from.y + from.height / 2.) } else { (x, y) }
}

fn curve(from: Frame, to: Frame) -> Curve {
    let start = start_of(from, to);
    let end = nearest(to, start);
    let bend = (end.0 - start.0).hypot(end.1 - start.1).max(96.) / 3.;
    let across = end.0 >= to.right() - 0.5 || end.0 <= to.x + 0.5;

    let (x, y) =
        if across { (towards(start.0, end.0, bend), 0.) } else { (0., towards(start.1, end.1, bend)) };

    Curve { start, bends: ((start.0 + x, start.1 + y), (end.0 - x, end.1 - y)), end }
}

/// Two lines of code, unless its letters are larger than usual.
const LOW: f32 = 40.;

fn at((x, y): Spot) -> Point<Pixels> {
    point(px(x), px(y))
}

fn paint_dot(spot: Spot, radius: Pixels, color: Hsla, window: &mut Window) {
    let dot = Bounds::centered_at(at(spot), size(radius * 2., radius * 2.));
    window.paint_quad(fill(dot, color).corner_radii(radius));
}

/// A window's thread, to go under the window. `frame` is the window's.
pub fn thread(tie: Tie, frame: Frame, places: Places) -> impl IntoElement {
    along(tie, frame, places, |Curve { start, bends, end }, color, window| {
        let mut line = PathBuilder::stroke(px(design().thread.line));
        line.move_to(at(start));
        line.cubic_bezier_to(at(end), at(bends.0), at(bends.1));

        if let Ok(line) = line.build() {
            window.paint_path(line, color);
        }

        paint_dot(start, px(design().thread.start), color, window);
    })
}

/// The dot where a thread meets its window, to go over the window: half of it is inside.
pub fn thread_end(tie: Tie, frame: Frame, places: Places) -> impl IntoElement {
    along(tie, frame, places, |Curve { end, .. }, color, window| {
        paint_dot(end, px(design().thread.end), color, window);
    })
}

fn along(
    tie: Tie,
    frame: Frame,
    places: Places,
    paint: impl Fn(Curve, Hsla, &mut Window) + 'static,
) -> impl IntoElement {
    canvas(
        |_, _, _| (),
        move |_, (), window, cx| {
            if let Some(from) = tie.start(&places.borrow()) {
                paint(curve(from, frame), cx.theme().primary, window);
            }
        },
    )
    .absolute()
    .inset_0()
}

#[cfg(test)]
mod tests {
    use super::{Area, Drawn, Frame, Host, Origin, curve};
    use crate::screen::PanelId;

    const PANEL: PanelId = PanelId(1);
    const HOST: Host = Host::Window(PANEL);

    fn frame(x: f32, y: f32, width: f32, height: f32) -> Frame {
        Frame { x, y, width, height }
    }

    fn name(line: usize) -> Origin {
        Origin::Name { panel: PANEL, path: "a".into(), line, left: 80., width: 40. }
    }

    fn mark(key: &str) -> Origin {
        Origin::Mark { area: Area::Page, key: key.into() }
    }

    fn drawn() -> Drawn {
        let mut drawn = Drawn::default();
        drawn.begin_area(Area::Page, frame(0., 40., 200., 500.));
        drawn.mark_at(Area::Page, "a", frame(0., 100., 200., 19.));
        drawn.mark_at(Area::Page, "under the edge", frame(0., 540., 200., 19.));
        drawn.begin_host(HOST, frame(300., 100., 400., 300.));

        for (line, y) in [(1, 90.), (7, 200.), (8, 220.)] {
            drawn.line_at(&HOST, "a", line, frame(300., y, 20., 20.));
        }

        drawn
    }

    #[test]
    fn a_thread_starts_at_the_name_on_its_line() {
        assert_eq!(drawn().start(&name(7)), Some(frame(380., 200., 40., 20.)));
        assert_eq!(drawn().start(&mark("a")), Some(frame(0., 100., 200., 19.)));
    }

    #[test]
    fn a_place_half_out_of_sight_is_cut_and_one_gone_has_no_thread() {
        let mut drawn = drawn();

        assert_eq!(drawn.start(&name(1)), Some(frame(380., 100., 40., 10.)));
        assert_eq!(drawn.start(&mark("under the edge")), None);
        drawn.begin_host(HOST, frame(300., 100., 400., 300.));
        assert_eq!(drawn.start(&name(7)), None);
    }

    #[test]
    fn lines_together_are_as_high_as_what_is_in_sight_of_them() {
        assert_eq!(drawn().lines(&HOST, "a", (7, 30)), Some(frame(300., 200., 400., 40.)));
        assert_eq!(drawn().lines(&HOST, "b", (7, 8)), None);
    }

    #[test]
    fn a_thread_goes_the_shortest_way_and_leaves_sideways() {
        let to_the_right = curve(frame(0., 100., 200., 20.), frame(350., 40., 500., 400.));

        assert_eq!(to_the_right.start, (200., 110.));
        assert_eq!(to_the_right.end, (350., 110.));
        assert_eq!(to_the_right.bends, ((250., 110.), (300., 110.)));
    }

    #[test]
    fn a_thread_from_many_lines_leaves_them_where_the_window_is_nearest() {
        let from_lines = curve(frame(0., 100., 200., 200.), frame(350., 40., 500., 400.));

        assert_eq!((from_lines.start, from_lines.end), ((200., 240.), (350., 240.)));
    }

    #[test]
    fn a_thread_to_a_window_below_leaves_downwards() {
        let below = curve(frame(400., 100., 40., 20.), frame(300., 300., 500., 400.));

        assert_eq!((below.start, below.end), ((440., 120.), (440., 300.)));
        assert_eq!(below.bends, ((440., 180.), (440., 240.)));
    }
}
