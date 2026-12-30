//! Leads from a name to its definition or to where it is used.

use super::usages_menu::{Dismissed, Picked, UsagesMenu};
use super::*;
use crate::api::{Link, Usage};
use crate::look::code::{MENU_GAP, char_width, has_numbers_last, indent, shape, text_left};
use crate::screen::Origin;
use anyhow::Result;
use std::time::Duration;

/// A search shorter than this shows nothing of itself.
const QUIET: Duration = Duration::from_millis(200);

/// A menu and the name it hangs under.
pub struct Hanging {
    menu: Entity<UsagesMenu>,
    link: LinkAt,
}

/// A link's file, line and number on the line.
pub type LinkAt = (usize, usize, usize);

impl CodeView {
    pub(super) fn follow(&mut self, link: LinkAt, window: &mut Window, cx: &mut Context<Self>) {
        let (Some(origin), Some(found)) = (self.origin(link, window, cx), self.link(link)) else {
            return;
        };

        match found.clone() {
            Link::Definition { target, .. } => cx.emit(Asked::Code {
                path: target.path,
                lines: Some((target.line, target.line)),
                origin: Some(origin),
            }),
            Link::Usages { line, from, .. } => self.ask_usages(link, (line, from), origin, window, cx),
        }
    }

    fn link(&self, (item, line, at): LinkAt) -> Option<&Link> {
        self.items.get(item)?.links.get(&line)?.get(at).map(|shown| &shown.link)
    }

    /// The left edge of a name from the window's, and its width.
    fn name_across(&self, (item, line, at): LinkAt, window: &Window, cx: &App) -> Option<(Pixels, Pixels)> {
        let file = self.items.get(item)?;
        let span = &file.links.get(&line)?.get(at)?.span;
        let letter = px(char_width(window, cx));
        let index = file.column_of(Side::After)?;
        let width = self.scroll.bounds().size.width;
        let left = text_left(index, file.sides.len(), width, self.gutter(letter));
        let text = shape(file.after.get(line - 1)?.painted.clone(), window, cx);
        let (from, to) = (text.x_for_index(span.start), text.x_for_index(span.end));
        let start = left + indent(has_numbers_last(index, file.sides.len())) - px(file.across.get());

        Some((start + from, to - from))
    }

    fn origin(&self, link: LinkAt, window: &Window, cx: &App) -> Option<Origin> {
        let (left, width) = self.name_across(link, window, cx)?;
        let file = &self.items[link.0];

        Some(Origin::Name {
            panel: self.panel,
            path: file.path.to_string(),
            line: file.now.line_now(link.1)?,
            left: left.into(),
            width: width.into(),
        })
    }

    fn ask_usages(
        &mut self,
        link: LinkAt,
        (line, from): (usize, usize),
        origin: Origin,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.asked_usages += 1;
        let mine = self.asked_usages;
        let (server, path) = (self.state.server.clone(), self.items[link.0].path.clone());
        let asked = cx.background_spawn(async move { server.usages(&path, line, from) });

        cx.spawn_in(window, async move |this, cx| {
            cx.background_executor().timer(QUIET).await;

            this.update_in(cx, |this, window, cx| {
                if this.asked_usages == mine && this.usages.is_none() {
                    this.show_usages(link, None, window, cx);
                }
            })
        })
        .detach_and_log_err(cx);

        cx.spawn_in(window, async move |this, cx| {
            let found = asked.await;

            this.update_in(cx, |this, window, cx| {
                if this.asked_usages == mine {
                    this.found_usages(link, found, origin, window, cx);
                }
            })
        })
        .detach_and_log_err(cx);
    }

    fn found_usages(
        &mut self,
        link: LinkAt,
        found: Result<Vec<Usage>>,
        origin: Origin,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        // "Loading…" must not come after the answer.
        self.asked_usages += 1;

        match found {
            Ok(usages) => {
                if let [only] = usages.as_slice() {
                    self.close_usages(window, cx);
                    cx.emit(opened(only, origin));
                } else {
                    self.show_usages(link, Some(usages), window, cx);
                }
            }
            Err(error) => {
                eprintln!("{error:#}");
                self.close_usages(window, cx);
            }
        }
    }

    fn show_usages(
        &mut self,
        link: LinkAt,
        usages: Option<Vec<Usage>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(Hanging { menu, link: at }) = &mut self.usages {
            *at = link;
            menu.update(cx, |menu, cx| menu.show(usages, cx));
            return;
        }

        let menu = cx.new(|cx| UsagesMenu::new(usages, cx));

        cx.subscribe_in(&menu, window, |this, _, Picked(usage), window, cx| {
            let origin = this.usages.as_ref().and_then(|hanging| this.origin(hanging.link, window, cx));
            this.close_usages(window, cx);

            if let Some(origin) = origin {
                cx.emit(opened(usage, origin));
            }
        })
        .detach();

        cx.subscribe_in(&menu, window, |this, _, _: &Dismissed, window, cx| {
            // What is still searched for isn't wanted either.
            this.asked_usages += 1;
            this.close_usages(window, cx);
        })
        .detach();

        menu.focus_handle(cx).focus(window, cx);
        self.usages = Some(Hanging { menu, link });
        cx.notify();
    }

    fn close_usages(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.usages.take().is_some() {
            self.focus.focus(window, cx);
            cx.notify();
        }
    }

    /// The menu under its name, or at the edge the name went behind.
    pub(super) fn usages_menu(&self, window: &Window, cx: &App) -> Option<impl IntoElement + use<>> {
        let Hanging { menu, link } = self.usages.as_ref()?;
        let name = self.spot_of(link.0, Side::After, link.1, 0.)?;
        let body = self.scroll.bounds();
        let (left, _) = self.name_across(*link, window, cx)?;
        let top = px(self.shown().top_of(name));
        let under = (top + px(self.row_height)).clamp(px(0.), body.size.height) + MENU_GAP;

        Some(deferred(
            anchored()
                .position(body.origin + point(left, under))
                .snap_to_window_with_margin(px(8.))
                .child(menu.clone()),
        ))
    }
}

fn opened(usage: &Usage, origin: Origin) -> Asked {
    Asked::Code { path: usage.path.clone(), lines: Some((usage.line, usage.line)), origin: Some(origin) }
}
