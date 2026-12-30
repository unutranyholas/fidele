//! Diagrams as pictures: for the window, and for an agent that looks at what it wrote.

use super::doc::{DiagramAsked, DiagramLink};
use super::picture::{Ink, Node, framed, painted};
use super::zoom::{Fit, Part};
use crate::look::{docs as look, outlined};
use gpui_kit::component::{ActiveTheme as _, Colorize as _};
use gpui_kit::*;
use std::collections::HashMap;
use std::sync::Arc;

#[derive(Clone, PartialEq)]
pub struct Shown {
    pub ink: Ink,
    pub part: Option<Part>,
    pub fit: Fit,
}

/// The diagram as an image, and the places in it that lead to code.
pub struct Picture {
    pub shown: Shown,
    pub image: Arc<RenderImage>,
    pub nodes: Vec<(Node, Bounds<f32>)>,
}

pub fn asked_for(text: &str, max_width: f32, cx: &App) -> DiagramAsked {
    DiagramAsked {
        text: text.to_owned(),
        font_size: look::DIAGRAM_TEXT.into(),
        max_width,
        letters: letters_of(text, cx),
    }
}

pub fn fit_in(room: f32, whole: Size<f32>) -> Fit {
    if whole.width <= room {
        return Fit { whole, shown: whole, room: whole };
    }

    let across = room - look::ZOOM_ROOM;
    let down = whole.height * across / whole.width;
    Fit { whole, shown: size(across, down), room: size(room, down) }
}

pub fn draw(svg: &str, links: &HashMap<String, DiagramLink>, shown: Shown, cx: &App) -> Result<Picture> {
    let (svg, nodes) = painted(svg, &shown.ink, links);
    let tree = usvg::Tree::from_str(&svg, &usvg::Options::default())?;

    let place = |node: Node| {
        let bounds = tree.node_by_id(&node.id)?.abs_bounding_box();
        let corner = point(bounds.x(), bounds.y());

        Some((node, Bounds::new(corner, size(bounds.width(), bounds.height()))))
    };

    let Fit { whole, shown: fitting, room } = shown.fit;

    let (part, size) = match shown.part {
        None => (Bounds::new(point(0., 0.), whole), fitting),
        Some(Part { scale, corner }) => (Bounds::new(corner, room.map(|side| side / scale)), room),
    };

    let svg = outlined(&framed(&svg, part, size, &shown.ink.background))?;

    Ok(Picture {
        image: cx.svg_renderer().render_single_frame(svg.as_bytes(), 1.)?,
        nodes: nodes.into_iter().filter_map(place).collect(),
        shown,
    })
}

pub fn ink(cx: &App) -> Ink {
    let theme = cx.theme();

    Ink {
        background: theme.background.to_hex(),
        foreground: theme.foreground.to_hex(),
        muted: theme.muted_foreground.to_hex(),
        surface: theme.secondary.to_hex(),
        surface_alt: theme.background.to_hex(),
        border: theme.border.to_hex(),
        accent: theme.primary_foreground.to_hex(),
        broken: theme.danger.to_hex(),
        font: theme.font_family.to_string(),
        code_font: theme.mono_font_family.to_string(),
    }
}

/// How wide the letters of a text are, and those that Mermaid may add to them.
fn letters_of(text: &str, cx: &App) -> HashMap<char, [f32; 3]> {
    let theme = cx.theme();
    let system = cx.text_system();

    let fonts = [
        font(theme.font_family.clone()),
        font(theme.font_family.clone()).bold(),
        font(theme.mono_font_family.clone()),
    ]
    .map(|font| system.resolve_font(&font));

    text.chars()
        .chain(' '..='~')
        .filter_map(|letter| {
            let [regular, bold, code] =
                fonts.map(|font| system.advance(font, px(1.), letter).ok().map(|size| f32::from(size.width)));

            Some((letter, [regular?, bold?, code?]))
        })
        .collect()
}
