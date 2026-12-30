//! What the pointer does: picks lines by their numbers, selects text, follows links, scrolls sideways.

use super::*;
use crate::look::code::{self as look, char_width, column, has_numbers_last, indent, shape};
use gpui_kit::base::ScrollbarHandle;
use std::cell::Cell;
use std::rc::Rc;

/// Lines picked by their numbers; a drag may go up.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Picking {
    pub item: usize,
    pub side: Side,
    pub from: usize,
    pub to: usize,
}

impl Picking {
    pub fn has(&self, item: usize, side: Side, line: usize) -> bool {
        let (from, to) = self.lines();
        self.item == item && self.side == side && (from..=to).contains(&line)
    }

    pub fn lines(&self) -> Lines {
        (self.from.min(self.to), self.from.max(self.to))
    }
}

/// A row and a byte of its painted line.
type TextPlace = (usize, usize);

/// Selected text; it stays in one column of one file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Selection {
    item: usize,
    side: Side,
    /// Where it was started: a letter, or a whole word or line.
    start: Range<TextPlace>,
    end: Range<TextPlace>,
    unit: Unit,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Unit {
    Letter,
    Word,
    Line,
}

impl Selection {
    fn range(&self) -> Range<TextPlace> {
        self.start.start.min(self.end.start)..self.start.end.max(self.end.end)
    }

    fn is_empty(&self) -> bool {
        self.range().is_empty()
    }

    /// The part of a line that is selected.
    pub fn on(&self, place: Place, side: Side, length: usize) -> Option<Range<usize>> {
        let Range { start, end } = self.range();

        if (self.item, self.side) != (place.item, side) || !(start.0..=end.0).contains(&place.row) {
            return None;
        }

        let from = if place.row == start.0 { start.1 } else { 0 };
        let to = if place.row == end.0 { end.1 } else { length };
        (from < to).then_some(from..to)
    }
}

/// What is at a point of the window.
struct Pointed {
    place: Place,
    side: Side,
    line: usize,
    /// Or a letter of its text.
    is_number: bool,
    /// From the start of the text.
    x: Pixels,
}

impl CodeView {
    fn pointed(&self, at: Point<Pixels>, letter: Pixels) -> Option<Pointed> {
        let body = self.scroll.bounds();
        let (x, y) = (at.x - body.left(), f32::from(at.y - body.top()));
        let shown = self.shown();
        let file = shown.file_at(y)?;
        let columns = self.items[file].sides.len();

        let index = (0..columns).find(|index| {
            let (left, width) = column(*index, columns, body.size.width);
            (left..left + width).contains(&x)
        })?;

        self.pointed_in(shown.row_at(file, index, y)?, x, letter)
    }

    fn pointed_in(&self, spot: Spot, x: Pixels, letter: Pixels) -> Option<Pointed> {
        let (item, place, side) = (&self.items[spot.file], Place::of(spot), self.side(spot));
        let line = self.row(place)?.line(side)?;
        let (columns, width) = (item.sides.len(), self.scroll.bounds().size.width);
        let is_last = has_numbers_last(spot.column, columns);
        let (left, column_width) = column(spot.column, columns, width);
        let row = Bounds::new(point(left, px(0.)), size(column_width, px(self.row_height)));
        let (number, text) = look::parts(row, self.gutter(letter), is_last);
        let is_number = (number.left()..number.right()).contains(&x);
        let x = x - text.left() - indent(is_last) + px(item.across.get());

        Some(Pointed { place, side, line, is_number, x })
    }

    fn shaped(&self, pointed: &Pointed, window: &Window, cx: &App) -> Option<ShapedLine> {
        let line = self.items[pointed.place.item].lines(pointed.side).get(pointed.line - 1)?;
        Some(shape(line.painted.clone(), window, cx))
    }

    fn link_at(&self, pointed: &Pointed, window: &Window, cx: &App) -> Option<LinkAt> {
        if pointed.is_number || pointed.side == Side::Before {
            return None;
        }

        let byte = self.shaped(pointed, window, cx)?.index_for_x(pointed.x)?;
        let links = self.items[pointed.place.item].links.get(&pointed.line)?;
        let at = links.iter().position(|link| link.span.contains(&byte))?;

        Some((pointed.place.item, pointed.line, at))
    }

    pub(super) fn point_at(&mut self, event: &MouseMoveEvent, window: &mut Window, cx: &mut Context<Self>) {
        if self.is_picking || self.is_selecting {
            return;
        }

        let pointed = self.pointed(event.position, px(char_width(window, cx)));
        let link = pointed.as_ref().and_then(|pointed| self.link_at(pointed, window, cx));

        let cursor = match &pointed {
            Some(pointed) if pointed.is_number || link.is_some() => CursorStyle::PointingHand,
            Some(_) => CursorStyle::IBeam,
            None => CursorStyle::Arrow,
        };

        self.set_pointed(link, cursor, cx);
    }

    pub(super) fn point_away(&mut self, cx: &mut Context<Self>) {
        self.set_pointed(None, CursorStyle::Arrow, cx);
    }

    fn set_pointed(&mut self, link: Option<LinkAt>, cursor: CursorStyle, cx: &mut Context<Self>) {
        if (self.hovered, self.cursor) != (link, cursor) {
            (self.hovered, self.cursor) = (link, cursor);
            cx.notify();
        }
    }

    pub(super) fn press(&mut self, event: &MouseDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        self.selection = None;
        cx.notify();

        let Some(pointed) = self.pointed(event.position, px(char_width(window, cx))) else {
            return;
        };

        if pointed.is_number {
            self.is_picking = true;
            self.picked = Some(self.pick(&pointed, event.modifiers.shift));
            // The browser doesn't select text from here either.
            window.prevent_default();
            self.focus.focus(window, cx);
            return;
        }

        let unit = match event.click_count {
            1 => Unit::Letter,
            2 => Unit::Word,
            _ => Unit::Line,
        };

        if let Some(spot) = self.spot(&pointed, unit, window, cx) {
            let (item, side) = (pointed.place.item, pointed.side);
            self.is_selecting = true;
            self.selection = Some(Selection { item, side, start: spot.clone(), end: spot, unit });
        }
    }

    /// With Shift the lines picked before go on, or are cut, up to this one.
    fn pick(&self, pointed: &Pointed, goes_on: bool) -> Picking {
        let one =
            Picking { item: pointed.place.item, side: pointed.side, from: pointed.line, to: pointed.line };

        let before = self.picked.as_ref().filter(|picked| (picked.item, picked.side) == (one.item, one.side));

        match before {
            Some(before) if goes_on => {
                let (first, last) = before.lines();
                Picking { from: if one.to >= first { first } else { last }, ..one }
            }
            _ => one,
        }
    }

    fn spot(&self, pointed: &Pointed, unit: Unit, window: &Window, cx: &App) -> Option<Range<TextPlace>> {
        let line = self.shaped(pointed, window, cx)?;
        let text = line.text.clone();
        let at = line.closest_index_for_x(pointed.x);

        let bytes = match unit {
            Unit::Letter => at..at,
            Unit::Word => word_at(&text, line.index_for_x(pointed.x).unwrap_or(text.len())),
            Unit::Line => 0..text.len(),
        };

        Some((pointed.place.row, bytes.start)..(pointed.place.row, bytes.end))
    }

    /// A drag goes on outside the window too, and so does the end of it.
    pub(super) fn follow_drag(view: WeakEntity<Self>, window: &mut Window) {
        let released = view.clone();

        window.on_mouse_event(move |event: &MouseMoveEvent, phase, window, cx| {
            if phase.bubble() {
                _ = view.update(cx, |this, cx| this.drag_to(event.position, window, cx));
            }
        });

        window.on_mouse_event(move |event: &MouseUpEvent, phase, window, cx| {
            if phase.capture() && event.button == MouseButton::Left {
                _ = released.update(cx, |this, cx| this.release(event.position, window, cx));
            }
        });
    }

    fn drag_to(&mut self, at: Point<Pixels>, window: &mut Window, cx: &mut Context<Self>) {
        if !self.is_picking && !self.is_selecting {
            return;
        }

        let body = self.scroll.bounds();
        // Past an edge the lines come to the pointer.
        let past = f32::from((at.y - body.bottom()).max(px(0.)) + (at.y - body.top()).min(px(0.)));

        if past != 0. {
            self.scroll_by(past, cx);
        }

        let Some((item, side)) = (match (&self.picked, &self.selection) {
            (Some(picked), _) if self.is_picking => Some((picked.item, picked.side)),
            (_, Some(selection)) => Some((selection.item, selection.side)),
            _ => None,
        }) else {
            return;
        };

        let letter = px(char_width(window, cx));

        let Some(pointed) = self.nearest(item, side, at, letter) else {
            return;
        };

        if self.is_picking {
            if let Some(picked) = &mut self.picked {
                picked.to = pointed.line;
            }
        } else if let Some(unit) = self.selection.as_ref().map(|selection| selection.unit)
            && let Some(spot) = self.spot(&pointed, unit, window, cx)
            && let Some(selection) = &mut self.selection
        {
            selection.end = spot;
        }

        cx.notify();
    }

    /// A line of one column that is level with a point, or the nearest there is on screen.
    fn nearest(&self, item: usize, side: Side, at: Point<Pixels>, letter: Pixels) -> Option<Pointed> {
        let body = self.scroll.bounds();
        let column = self.items.get(item)?.column_of(side)?;
        let y = f32::from(at.y - body.top());
        let distance = |spot: &Spot| (spot.y + self.row_height / 2. - y).abs();
        let has_line = |spot: &Spot| self.row(Place::of(*spot)).is_some_and(|row| row.line(side).is_some());

        let spot = self
            .shown()
            .rows(item, column)
            .filter(has_line)
            .min_by(|a, b| distance(a).total_cmp(&distance(b)))?;

        self.pointed_in(spot, at.x - body.left(), letter)
    }

    fn release(&mut self, at: Point<Pixels>, window: &mut Window, cx: &mut Context<Self>) {
        if std::mem::take(&mut self.is_picking) {
            self.comment(cx);
        }

        if std::mem::take(&mut self.is_selecting) && self.selection.as_ref().is_some_and(Selection::is_empty)
        {
            self.selection = None;
            let pointed = self.pointed(at, px(char_width(window, cx)));

            if let Some(link) = pointed.and_then(|pointed| self.link_at(&pointed, window, cx)) {
                self.follow(link, window, cx);
            }
        }
    }

    /// Asks for a comment on the picked lines; they stay picked only if the file has them now.
    fn comment(&mut self, cx: &mut Context<Self>) {
        let lines = self.picked.as_ref().filter(|picked| picked.side == Side::After).and_then(|picked| {
            let item = &self.items[picked.item];
            Some((item.path.to_string(), item.now.now(picked.lines())?))
        });

        match lines {
            Some((path, lines)) => cx.emit(Asked::Comment { path, lines }),
            None => self.picked = None,
        }

        cx.notify();
    }

    pub(super) fn copy(&mut self, _: &Copy, _: &mut Window, cx: &mut Context<Self>) {
        let Some(selection) = &self.selection else {
            return cx.propagate();
        };

        let Range { start, end } = selection.range();
        let item = &self.items[selection.item];

        let lines = (start.0..=end.0).filter_map(|row| {
            let line = item.rows.get(row)?.line(selection.side)?;
            let line = item.lines(selection.side).get(line - 1)?;
            let place = Place { item: selection.item, row };

            Some(line.text_in(selection.on(place, selection.side, line.painted.len()).unwrap_or(0..0)))
        });

        cx.write_to_clipboard(ClipboardItem::new_string(lines.collect::<Vec<_>>().join("\n")));
    }

    /// How far a file can be scrolled sideways; none if it all fits.
    pub(super) fn across(&self, item: usize, letter: Pixels) -> Option<Across> {
        let file = self.items.get(item)?;
        let (_, width) = column(0, file.sides.len(), self.scroll.bounds().size.width);
        let viewport = width - self.gutter(letter);
        let content = letter * file.widest as f32 + indent(true) * 2.;

        (content > viewport && viewport > px(0.)).then(|| Across {
            from_left: file.across.clone(),
            viewport: size(width, px(self.row_height)),
            content: content + width - viewport,
        })
    }

    pub(super) fn scroll_across(&mut self, event: &ScrollEvent, window: &mut Window, cx: &mut Context<Self>) {
        let mut delta = event.delta.pixel_delta(px(self.row_height));
        self.ongoing.filter(&mut delta, event.touch_phase);

        if delta.x.is_zero() {
            return;
        }

        let y = f32::from(event.position.y - self.scroll.bounds().top());

        if let Some(item) = self.shown().file_at(y)
            && let Some(across) = self.across(item, px(char_width(window, cx)))
        {
            across.set_offset(across.offset() + delta);
            cx.stop_propagation();
            cx.notify();
        }
    }
}

/// Lets a scrollbar move a file sideways.
#[derive(Clone)]
pub struct Across {
    from_left: Rc<Cell<f32>>,
    viewport: Size<Pixels>,
    content: Pixels,
}

impl ScrollbarHandle for Across {
    fn viewport_bounds(&self) -> Bounds<Pixels> {
        Bounds { origin: Point::default(), size: self.viewport }
    }

    fn offset(&self) -> Point<Pixels> {
        point(px(-self.from_left.get()), px(0.))
    }

    fn set_offset(&self, offset: Point<Pixels>) {
        let most = self.content - self.viewport.width;
        self.from_left.set((-offset.x).clamp(px(0.), most).into());
    }

    fn content_size(&self) -> Size<Pixels> {
        size(self.content, self.viewport.height)
    }
}

fn word_at(text: &str, byte: usize) -> Range<usize> {
    let kind = |char: char| (char.is_alphanumeric() || char == '_', char.is_whitespace());
    let (before, after) = text.split_at_checked(byte).unwrap_or((text, ""));

    let Some(here) = after.chars().next().map(kind) else {
        return text.len()..text.len();
    };

    let start = before.char_indices().rev().take_while(|(_, char)| kind(*char) == here).last();
    let end = after.char_indices().find(|(_, char)| kind(*char) != here);

    start.map_or(byte, |(at, _)| at)..end.map_or(text.len(), |(at, _)| byte + at)
}

#[cfg(test)]
mod tests {
    use super::{Place, Selection, Side, Unit, word_at};

    #[test]
    fn a_word_is_found_around_a_letter() {
        let text = "let é_1 = a;";

        let word = |byte| text.get(word_at(text, byte));

        assert_eq!(word(6), Some("é_1"));
        assert_eq!(word(0), Some("let"));
        assert_eq!(word(3), Some(" "));
        assert_eq!(word_at(text, text.len()), text.len()..text.len());
    }

    #[test]
    fn a_selection_dragged_up_has_the_same_lines() {
        let selection = Selection {
            item: 0,
            side: Side::After,
            start: (5, 3)..(5, 3),
            end: (3, 2)..(3, 2),
            unit: Unit::Letter,
        };

        let on = |row| selection.on(Place { item: 0, row }, Side::After, 9);

        assert_eq!([on(2), on(3), on(4), on(5), on(6)], [None, Some(2..9), Some(0..9), Some(0..3), None]);
        assert_eq!(selection.on(Place { item: 0, row: 4 }, Side::Before, 9), None);
    }
}
