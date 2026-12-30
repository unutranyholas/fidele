//! Draws the rows that are on screen.

use super::*;
use crate::look::code::char_width;
use crate::look::code::{
    self as look, Band, LineState, LineText, LinkState, Mark as Painted, Pen, Tone, Wave,
};
use crate::look::{design, grid, title_buttons};
use crate::mark_menu::Subject;
use crate::screen::Host;
use crate::windows::read_button;
use crate::windows::threads::frame_of;
use gpui_kit::base::{ScrollBounce, ScrollbarMode};
use gpui_kit::component::scroll::Scrollbar;
use gpui_kit::component::{ActiveTheme as _, ElementExt as _};
use gpui_kit::prelude::FluentBuilder as _;
use std::collections::BTreeSet;
use std::rc::Rc;

/// A row in one of the columns.
struct Cell {
    spot: Spot,
    /// How many columns its file has.
    columns: usize,
    gutter: Pixels,
    across: Pixels,
    content: Content,
}

enum Content {
    Line {
        number: usize,
        state: LineState,
        text: LineText,
    },
    /// The text of this side ends without a line break.
    Cut {
        tone: Tone,
    },
}

/// The number of a line that is in the file now, for the threads to start from.
struct Told {
    path: String,
    line: usize,
    /// The column and the row it is in.
    cell: usize,
}

impl CodeView {
    /// The numbers of all files take the same room, so that their code begins at one line.
    fn digits(&self) -> usize {
        self.items.iter().map(|item| item.digits).max().unwrap_or(1)
    }

    pub(super) fn gutter(&self, letter: Pixels) -> Pixels {
        look::gutter(self.digits(), letter)
    }

    fn cells(&self, letter: Pixels) -> (Vec<Cell>, Vec<Told>) {
        let (mut cells, mut told) = (Vec::new(), Vec::new());
        let gutter = self.gutter(letter);

        for spot in self.rows_on_screen() {
            let (item, place, side) = (&self.items[spot.file], Place::of(spot), self.side(spot));

            let Some(row) = self.row(place) else {
                continue;
            };

            let content = match row {
                Row::Gap(_) => continue,
                Row::Cut { .. } => Content::Cut { tone: self.tone_before(place, side) },
                Row::Line { is_changed, .. } => {
                    let Some(line) = row.line(side) else {
                        continue;
                    };

                    if side == Side::After
                        && spot.y + self.row_height > self.under_heading(spot.file)
                        && let Some(now) = item.now.line_now(line)
                    {
                        told.push(Told { path: item.path.to_string(), line: now, cell: cells.len() });
                    }

                    let state = self.line_state(place, row, side, line, *is_changed);
                    Content::Line { number: line, state, text: self.line_text(place, side, line) }
                }
            };

            cells.push(Cell {
                spot,
                columns: item.sides.len(),
                gutter,
                across: px(item.across.get()),
                content,
            });
        }

        (cells, told)
    }

    fn bands(&self) -> Vec<Band> {
        let shown = self.shown();

        shown
            .files()
            .filter(|file| self.items[*file].sides.len() == 2)
            .flat_map(|file| shown.changes(file).map(move |rows| Band { ends: shown.extents(file, rows) }))
            .collect()
    }

    /// With marks over it: where in the whole height the changes of all the files are, and what is read.
    fn scrollbar(&self, cx: &App) -> impl IntoElement + use<> {
        let all = self.stack.whole() + self.info_height;
        let part = |y: f32| (y + self.info_height) / all;
        let parts = |place: &Range<f32>| part(place.start)..part(place.end);

        let changes: Vec<_> = self
            .changes
            .iter()
            .map(|change| {
                let side = self.items[change.file].sides[change.column];
                (tone(side, true), parts(&change.place))
            })
            .collect();

        let marks = look::Along { changes, unread: self.unread.iter().map(parts).collect() };

        let bar = Scrollbar::vertical(&self.scroll).mode(ScrollbarMode::Always);

        div().absolute().inset_0().child(bar.styles(|styles| look::scrollbar(styles, cx))).child(
            canvas(|_, _, _| (), move |inside, (), window, cx| marks.paint(Pen { inside }, window, cx))
                .absolute()
                .inset_0(),
        )
    }

    fn waves(&self) -> Vec<Wave> {
        let shown = self.shown();
        let is_gap = |spot: &Spot| matches!(self.row(Place::of(*spot)), Some(Row::Gap(_)));

        let gaps: BTreeSet<_> =
            self.rows_on_screen().filter(is_gap).map(|spot| (spot.file, spot.row)).collect();

        gaps.into_iter()
            .map(|(file, row)| Wave {
                heights: shown
                    .extents(file, &(row..row + 1))
                    .map(|Range { start, end }| f32::midpoint(start, end)),
                is_hovered: self.hovered_gap.is_some_and(|(item, hunk)| {
                    item == file
                        && matches!(self.row(Place { item, row }), Some(Row::Gap(gap)) if gap.hunk == hunk)
                }),
            })
            .collect()
    }

    fn line_state(&self, place: Place, row: &Row, side: Side, line: usize, is_changed: bool) -> LineState {
        let item = &self.items[place.item];

        LineState {
            tone: tone(side, is_changed),
            is_read: item.is_read(row, side),
            is_selected: self.picked.as_ref().is_some_and(|picked| picked.has(place.item, side, line)),
            is_commented: side == Side::After && item.commented.contains(&line),
        }
    }

    /// Of the line above a row without one.
    fn tone_before(&self, place: Place, side: Side) -> Tone {
        let is_changed = place.row.checked_sub(1).and_then(|row| self.row(Place { row, ..place }));

        tone(side, matches!(is_changed, Some(Row::Line { is_changed: true, .. })))
    }

    fn line_text(&self, place: Place, side: Side, line: usize) -> LineText {
        let item = &self.items[place.item];
        let lines = item.lines(side).clone();
        let at = line - 1;
        let words = lines[at].changed.iter().map(|word| (word.clone(), Painted::ChangedWord));

        let selected = self.selection.as_ref().and_then(|selection| {
            selection.on(place, side, lines[at].painted.len()).map(|range| (range, Painted::Selection))
        });

        let marks = words.chain(selected).chain(self.found_on(place.item, side, line)).collect();
        let links = if side == Side::After { item.links.get(&line) } else { None };

        let links = links.into_iter().flatten().enumerate().map(|(at, link)| {
            let is_hovered = self.hovered == Some((place.item, line, at));
            (link.span.clone(), if is_hovered { LinkState::Hovered } else { LinkState::Still })
        });

        LineText { lines, at, marks, links: links.collect() }
    }

    /// The commit over the files of its diff. Its height counts in where the lines are.
    fn commit_info(&self, cx: &Context<Self>) -> impl IntoElement + use<> {
        let measured = cx.weak_entity();

        let info = self.info.as_ref().map(|info| {
            look::commit(info.signed.clone(), &info.body, cx)
                .id("commit")
                .role(Role::Label)
                .aria_label(info.signed.clone())
                .test_support()
        });

        div().flex_none().children(info).on_prepaint(move |bounds, window, _| {
            let height = f32::from(bounds.size.height);

            window.on_next_frame(move |_, cx| {
                _ = measured.update(cx, |this, cx| {
                    if (this.info_height - height).abs() > f32::EPSILON {
                        this.measured_info(height);
                        cx.notify();
                    }
                });
            });
        })
    }

    /// Places a line's number for programs that read the screen, and for tests.
    fn numbers(&self, cells: &[Cell], scrolled: f32, letter: Pixels) -> Vec<AnyElement> {
        cells
            .iter()
            .filter_map(|cell| {
                let Content::Line { number, state, text } = &cell.content else {
                    return None;
                };

                let Spot { file, column, y, .. } = cell.spot;
                let is_old = cell.columns == 2 && column == 0 || state.tone == Tone::Deleted;
                let digits = look::numbers_width(self.digits(), letter);
                let name = if is_old { "Old line" } else { "Line" };

                let comment = state.is_commented.then(|| {
                    div()
                        .id("comment")
                        .size_full()
                        .role(Role::Comment)
                        .aria_label(format!("Comment on line {number}"))
                        .test_support()
                });

                Some(
                    look::in_column(div().absolute(), column, cell.columns)
                        .top(px(scrolled + y))
                        .child(
                            div()
                                .id((SharedString::from(format!("{name} {file}")), *number))
                                .absolute()
                                .map(|this| {
                                    if look::has_numbers_last(column, cell.columns) {
                                        this.right(px(design().code.edge))
                                    } else {
                                        this.left(px(design().code.edge))
                                    }
                                })
                                .w(digits)
                                .h(px(self.row_height))
                                .role(Role::Row)
                                .aria_label(format!("{name} {number}"))
                                .aria_value(text.lines[text.at].text.clone())
                                .aria_selected(state.is_selected)
                                .children(comment)
                                .when_some(state.is_read, |this, is_read| this.aria_toggled(is_read.into()))
                                .test_support(),
                        )
                        .into_any_element(),
                )
            })
            .collect()
    }

    /// The rows of left-out lines: a click anywhere in one shows more of them.
    fn gaps(&self, scrolled: f32, cx: &Context<Self>) -> Vec<AnyElement> {
        self.rows_on_screen()
            .filter_map(|spot| {
                let Some(Row::Gap(gap)) = self.row(Place::of(spot)) else {
                    return None;
                };

                let (item, gap) = (spot.file, *gap);
                let at = (item, gap.hunk);

                let bar = look::gap(spot.column, self.items[item].sides.len(), cx)
                    .id((if spot.column == 0 { "gap" } else { "right gap" }, item * 10_000 + gap.hunk))
                    .top(px(scrolled + spot.y))
                    .on_hover(cx.listener(move |this, is_hovered: &bool, _, cx| {
                        if *is_hovered {
                            this.hovered_gap = Some(at);
                        } else if this.hovered_gap == Some(at) {
                            this.hovered_gap = None;
                        }

                        cx.notify();
                    }))
                    .on_click(cx.listener(move |this, event: &ClickEvent, _, cx| {
                        this.open_gap(item, gap, event.modifiers().shift, cx);
                    }));

                if spot.column == 1 {
                    return Some(bar.into_any_element());
                }

                let words = match gap.hidden {
                    None => "More unchanged context may be available".to_owned(),
                    Some(1) => "1 line".to_owned(),
                    Some(hidden) => format!("{hidden} lines"),
                };

                Some(
                    bar.role(Role::Button)
                        .aria_label(words.clone())
                        .child(look::gap_words(words, cx))
                        .test_support()
                        .into_any_element(),
                )
            })
            .collect()
    }

    /// What is behind the rows of the files on screen.
    fn sheets(&self, scrolled: f32, letter: Pixels) -> Vec<AnyElement> {
        let shown = self.shown();

        shown
            .files()
            .map(|at| {
                let inside = self.scroll.clone();

                let sheet = canvas(
                    |_, _, _| (),
                    move |place, (), window, cx| {
                        look::paint_sheet(Pen { inside: inside.bounds() }, place, window, cx);
                    },
                );

                div()
                    .absolute()
                    .left_0()
                    .top(px(scrolled + shown.top(at)))
                    .w_full()
                    .h(px(shown.bottom(at) - shown.top(at)))
                    .child(sheet.absolute().inset_0())
                    .children(self.across_bar(at, letter))
                    .into_any_element()
            })
            .collect()
    }

    fn over_rows(
        &self,
        cells: &[Cell],
        scrolled: f32,
        letter: Pixels,
        cx: &Context<Self>,
    ) -> impl Iterator<Item = AnyElement> + use<> {
        let (gaps, numbers) = (self.gaps(scrolled, cx), self.numbers(cells, scrolled, letter));
        gaps.into_iter().chain(numbers).chain(self.headings(scrolled, cx))
    }

    /// Over all else, for the rows go under them.
    fn headings(&self, scrolled: f32, cx: &Context<Self>) -> Vec<AnyElement> {
        let shown = self.shown();

        shown
            .files()
            .filter_map(|at| {
                let item = &self.items[at];
                let diff = item.diff.as_ref().filter(|_| item.has_heading)?;
                let y = shown.heading(at);

                // The title of a window with one file has all this.
                let counts = (self.items.len() > 1).then(|| {
                    title_buttons()
                        .child(look::edits_line(diff.file.edits(), cx))
                        // A press on the circle must not collapse the file.
                        .child(
                            div()
                                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                                .children(self.read_button(at, cx)),
                        )
                });

                let is_open = !item.is_collapsed;

                Some(
                    look::heading(&diff.file, is_open, counts, y > shown.top(at), cx)
                        .id(("file", at))
                        .top(px(scrolled + y))
                        .block_mouse_except_scroll()
                        .on_click(cx.listener(move |this, _, _, cx| this.toggle_file(at, cx)))
                        .role(Role::Heading)
                        .aria_label(item.path.clone())
                        .aria_expanded(is_open)
                        .test_support()
                        .into_any_element(),
                )
            })
            .collect()
    }

    /// Marks a file and goes on to the next one.
    fn read_button(&self, file: usize, cx: &Context<Self>) -> Option<impl IntoElement + use<>> {
        let item = &self.items[file];
        let view = cx.weak_entity();

        let mark = Rc::new(move |mark: Mark, cx: &mut App| {
            _ = view.update(cx, |this, cx| this.mark_file(file, mark, cx));
        });

        let subject = Subject { lines: item.progress()?, mark, focus: None };
        read_button(("reading", file).into(), Some(&item.path), subject, cx)
    }

    /// Every column of a file has a grid of its own.
    fn grids(&self, scrolled: f32, cx: &App) -> Vec<Div> {
        let (shown, width) = (self.shown(), self.scroll.bounds().size.width);

        let columns = |file: usize| {
            let count = self.items[file].sides.len();
            let (top, bottom) = (shown.top(file), shown.bottom(file));

            (0..count).filter_map(move |at| {
                let (left, width) = look::column(at, count, width);
                let block = div().absolute().left(left).top(px(scrolled + top)).w(width).h(px(bottom - top));
                Some(block.child(grid(cx)?))
            })
        };

        shown.files().flat_map(columns).collect()
    }

    /// The thin scrollbar under a file whose lines don't fit.
    fn across_bar(&self, item: usize, letter: Pixels) -> Option<impl IntoElement + use<>> {
        let columns = self.items[item].sides.len();
        let handle = self.across(item, letter).filter(|_| !self.items[item].is_collapsed)?;
        let [_, foot] = self.items[item].ends();

        let bar = |at: usize| {
            let (left, width) = look::column(at, columns, self.scroll.bounds().size.width);

            div()
                .absolute()
                .bottom(px(foot - design().code.padding))
                .left(left)
                .w(width)
                .h(px(design().code.padding))
                .child(
                    Scrollbar::horizontal(&handle).id(("across", item * 2 + at)).styles(look::thin_scrollbar),
                )
        };

        Some(div().children((0..columns).map(bar)))
    }
}

fn tone(side: Side, is_changed: bool) -> Tone {
    match (is_changed, side) {
        (false, _) => Tone::Same,
        (true, Side::Before) => Tone::Deleted,
        (true, Side::After) => Tone::Added,
    }
}

impl Cell {
    fn bounds(&self, all: Bounds<Pixels>) -> Bounds<Pixels> {
        let (left, width) = look::column(self.spot.column, self.columns, all.size.width);
        Bounds::new(all.origin + point(left, px(self.spot.y)), size(width, look::row_height()))
    }

    /// Of its bounds.
    fn parts(&self, bounds: Bounds<Pixels>) -> (Bounds<Pixels>, Bounds<Pixels>) {
        look::parts(bounds, self.gutter, look::has_numbers_last(self.spot.column, self.columns))
    }

    fn paint(&self, all: Bounds<Pixels>, pen: Pen, window: &mut Window, cx: &mut App) {
        let bounds = self.bounds(all);

        let is_last = look::has_numbers_last(self.spot.column, self.columns);

        match &self.content {
            Content::Cut { tone } => look::paint_cut(*tone, self.parts(bounds), is_last, pen, window, cx),
            Content::Line { number, state, text } => {
                let (number_place, text_place) = self.parts(bounds);
                let start = look::indent(is_last) - self.across;
                look::paint_number(*number, *state, number_place, is_last, pen, window, cx);
                look::paint_line(text, *state, text_place, start, pen, window, cx);
            }
        }
    }

    fn paint_unread_strip(&self, all: Bounds<Pixels>, pen: Pen, window: &mut Window, cx: &App) {
        if let Content::Line { state: LineState { is_read: Some(false), .. }, .. } = self.content {
            let (number, _) = self.parts(self.bounds(all));
            let is_last = look::has_numbers_last(self.spot.column, self.columns);
            look::paint_unread_strip(number, is_last, pen, window, cx);
        }
    }
}

impl Render for CodeView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let letter = px(char_width(window, cx));
        // Not known in the first frame.
        let height = if self.height() > 0. { self.height() } else { window.viewport_size().height.into() };
        self.fit(height, code_row());
        self.note_on_screen(cx);

        let scrolled = self.scrolled();
        let (cells, told) = self.cells(letter);
        let bands = self.bands();
        let waves = self.waves();
        let sheets = self.sheets(scrolled, letter);
        let over = self.over_rows(&cells, scrolled, letter, cx);
        let host = Host::Window(self.panel);
        let (body_host, body_places) = (host.clone(), self.places.clone());
        let (places, inside) = (self.places.clone(), self.scroll.clone());
        let (view, bounced) = (cx.weak_entity(), cx.weak_entity());

        let rows = canvas(
            move |bounds, _, _| {
                let mut places = places.borrow_mut();

                for told in told {
                    let cell = &cells[told.cell];
                    let (number, _) = cell.parts(cell.bounds(bounds));
                    places.line_at(&host, &told.path, told.line, frame_of(number));
                }

                cells
            },
            move |bounds, cells, window, cx| {
                let pen = Pen { inside: inside.bounds() };

                for cell in &cells {
                    cell.paint(bounds, pen, window, cx);
                }

                for band in &bands {
                    look::paint_band(band, bounds, pen, window, cx);
                }

                for cell in &cells {
                    cell.paint_unread_strip(bounds, pen, window, cx);
                }

                for wave in &waves {
                    wave.paint(bounds, window, cx);
                }

                Self::follow_drag(view, window);
            },
        )
        .absolute()
        .left_0()
        .top(px(scrolled))
        .w_full()
        .h(px(height));

        let lines = div()
            .id("lines")
            .size_full()
            .flex()
            .flex_col()
            // `ScrollBounce` has the wheel; this one only moves what is in it.
            .overflow_hidden()
            .track_scroll(&self.scroll)
            .cursor(self.cursor)
            .on_mouse_down(MouseButton::Left, cx.listener(Self::press))
            .on_mouse_move(cx.listener(Self::point_at))
            .on_scroll(cx.listener(Self::scroll_across))
            .on_hover(cx.listener(|this, is_hovered: &bool, _, cx| {
                if !is_hovered {
                    this.point_away(cx);
                }
            }))
            .child(self.commit_info(cx))
            .child(
                div()
                    .relative()
                    .flex_none()
                    .w_full()
                    .h(px((self.stack.end() + height).max(0.)))
                    .children(sheets)
                    .child(rows)
                    .children(over)
                    .children(self.grids(scrolled, cx)),
            );

        div()
            .key_context(CONTEXT)
            .track_focus(&self.focus)
            .relative()
            .size_full()
            .bg(cx.theme().background)
            .rounded_b(cx.theme().radius_lg)
            .on_action(cx.listener(Self::open_find))
            .on_action(cx.listener(Self::close_find))
            .on_action(cx.listener(Self::copy))
            .on_action(cx.listener(|this, _: &LineUp, _, cx| this.scroll_by(-KEY_STEP, cx)))
            .on_action(cx.listener(|this, _: &LineDown, _, cx| this.scroll_by(KEY_STEP, cx)))
            .on_action(cx.listener(|this, _: &PageUp, _, cx| this.scroll_by(-this.page(), cx)))
            .on_action(cx.listener(|this, _: &PageDown, _, cx| this.scroll_by(this.page(), cx)))
            .on_action(cx.listener(|this, _: &ToStart, _, cx| this.scroll_by(f32::MIN, cx)))
            .on_action(cx.listener(|this, _: &ToEnd, _, cx| this.scroll_by(f32::MAX, cx)))
            .child(div().absolute().inset_0().on_prepaint(move |bounds, _, _| {
                body_places.borrow_mut().begin_host(body_host.clone(), frame_of(bounds));
            }))
            .child(ScrollBounce::new("bounce", &self.scroll, lines).on_scroll(move |_, cx| {
                _ = bounced.update(cx, |_, cx| cx.notify());
            }))
            .child(self.scrollbar(cx))
            .children(self.find_bar(window, cx))
            .children(self.usages_menu(window, cx))
    }
}
