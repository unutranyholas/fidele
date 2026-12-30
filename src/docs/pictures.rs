//! The diagrams of a doc as files, drawn as the window draws them but without one, for an agent to look at.

use super::doc::Diagram;
use super::drawing::{Shown, asked_for, draw, fit_in, ink};
use crate::doc_files::{Docs, Drawable, FoundDiagram};
use crate::files::files;
use crate::look::{self, docs::DIAGRAM_ROOM};
use anyhow::{Context as _, Result};
use gpui_kit::component::{Theme, ThemeMode, ThemeRegistry};
use gpui_kit::{App, assets, platform, size};
use std::io::Write as _;
use std::path::Path;

/// Prints where the picture of each diagram is, or why there is none, and ends the program.
#[expect(clippy::exit, clippy::disallowed_methods, reason = "the platform's loop has no other end")]
pub fn print_pictures(docs: Docs, name: String) {
    platform::headless().with_assets(assets::AllAssets).run(move |cx| {
        let printed = saved(&docs, &name, cx)
            .and_then(|lines| Ok(std::io::stdout().write_all(lines.concat().as_bytes())?));

        std::process::exit(match printed {
            Ok(()) => 0,
            Err(error) => {
                eprintln!("{error:#}");
                1
            }
        })
    });
}

fn saved(docs: &Docs, name: &str, cx: &mut App) -> Result<Vec<String>> {
    gpui_kit::init(cx);
    use_light_theme(cx)?;
    let Drawable { diagrams, links } = docs.drawable(name)?;
    let folder = tempfile::Builder::new().prefix("fidele-").tempdir()?.keep();
    let mut lines = Vec::new();

    for (index, FoundDiagram { text, line }) in diagrams.iter().enumerate() {
        let told = match docs.draw(&asked_for(text, DIAGRAM_ROOM, cx))? {
            Diagram::Failed { problem } => {
                format!("diagram: {}", problem.split_whitespace().collect::<Vec<_>>().join(" "))
            }
            Diagram::Drawn { svg, width, height } => {
                let shown =
                    Shown { ink: ink(cx), part: None, fit: fit_in(DIAGRAM_ROOM, size(width, height)) };

                let file = folder.join(format!("{name}-{}.png", index + 1));
                save(&draw(&svg, &links, shown, cx)?.image, &file)?;
                file.display().to_string()
            }
        };

        lines.push(format!("{name}.md:{line} {told}\n"));
    }

    if lines.is_empty() {
        lines.push(format!("{name}.md has no diagrams.\n"));
    }

    Ok(lines)
}

/// The system's own one would make pictures differ from one evening to the next.
fn use_light_theme(cx: &mut App) -> Result<()> {
    let themes = std::fs::read_to_string(files().themes.join("fidele.json"))?;
    let registry = ThemeRegistry::global_mut(cx);
    registry.load_themes_from_str(&themes)?;
    look::put_themes(cx);
    Theme::change(ThemeMode::Light, None, cx);
    Ok(())
}

fn save(image: &gpui_kit::RenderImage, file: &Path) -> Result<()> {
    let mut pixels = image.as_bytes(0).context("The picture is empty")?.to_vec();
    let size = image.size(0);

    // Red and blue change places on the way to the screen.
    for pixel in pixels.as_chunks_mut::<4>().0 {
        pixel.swap(0, 2);
    }

    Ok(image::save_buffer(file, &pixels, size.width.into(), size.height.into(), image::ColorType::Rgba8)?)
}
