//! The grid over the interface, to see what keeps to it. Each block that stretches has its own, from its
//! upper left corner.

use super::design;
use gpui_kit::*;

/// One pixel of the screen.
const LINE: Pixels = px(0.5);

#[derive(Default)]
struct Grid {
    is_on: bool,
}

impl Global for Grid {}

pub fn toggle_grid(cx: &mut App) {
    let grid = cx.default_global::<Grid>();
    grid.is_on = !grid.is_on;
    cx.refresh_windows();
}

/// Over what is in a block already. The block has to be placed, for the grid fills it.
pub fn grid(cx: &App) -> Option<Canvas<()>> {
    let is_on = cx.try_global::<Grid>().is_some_and(|grid| grid.is_on);
    is_on.then(|| canvas(|_, _, _| (), |block, (), window, _| paint(block, window)).absolute().inset_0())
}

fn paint(block: Bounds<Pixels>, window: &mut Window) {
    let seen = block.intersect(&window.content_mask().bounds);
    let color = hsla(0.92, 1., 0.5, 0.35);

    // A file can be much longer than the screen.
    let lines = |start: Pixels, from: Pixels, to: Pixels| {
        let count = |to: Pixels| ((to - start) / px(design().grid.cell)).ceil().max(0.) as usize;
        (count(from)..count(to)).map(move |at| start + px(design().grid.cell * at as f32))
    };

    for x in lines(block.left(), seen.left(), seen.right()) {
        window.paint_quad(fill(Bounds::new(point(x, seen.top()), size(LINE, seen.size.height)), color));
    }

    for y in lines(block.top(), seen.top(), seen.bottom()) {
        window.paint_quad(fill(Bounds::new(point(seen.left(), y), size(seen.size.width, LINE)), color));
    }
}
