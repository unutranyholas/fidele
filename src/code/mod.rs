//! Windows of code and of diffs.

mod code_window;
mod diff_window;
mod held;
mod item;
pub mod lines;
mod lines_now;
mod matches;
mod reading;
pub mod rows;
mod sides;
mod view;
mod words;

pub use code_window::{CodeWindow, Shown};
pub use diff_window::DiffWindow;
pub use item::{Room, room};

pub fn init(cx: &mut gpui_kit::App) {
    lines::register_languages();
    view::init(cx);
}
