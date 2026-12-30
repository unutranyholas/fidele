//! Pictures with text. GPUI draws them too, but its renderer has only the fonts of the system, not those that were made.

use super::installed::installed;
use anyhow::Result;
use usvg::{Options, Tree, WriteOptions};

/// The system's font of emoji.
const EMOJI: &str = if cfg!(target_os = "macos") {
    "Apple Color Emoji"
} else if cfg!(windows) {
    "Segoe UI Emoji"
} else {
    "Noto Color Emoji"
};

const FIRST_EMOJI: char = '\u{1F000}';

/// The same picture with outlines in the place of letters.
pub fn outlined(svg: &str) -> Result<String> {
    Ok(tree(&with_emoji(svg))?.to_string(&WriteOptions::default()))
}

fn tree(svg: &str) -> Result<Tree> {
    Ok(Tree::from_str(svg, &Options { fontdb: installed(), ..Options::default() })?)
}

/// Names their font: beside a ligature usvg doesn't find another one for what a font hasn't.
fn with_emoji(svg: &str) -> String {
    let mut named = String::with_capacity(svg.len());
    let mut is_in_tag = false;

    for letter in svg.chars() {
        match letter {
            '<' => is_in_tag = true,
            '>' => is_in_tag = false,
            _ => {}
        }

        if letter >= FIRST_EMOJI && !is_in_tag {
            named.push_str(&format!(r#"<tspan font-family="{EMOJI}">{letter}</tspan>"#));
        } else {
            named.push(letter);
        }
    }

    named
}

#[cfg(test)]
mod tests {
    use super::super::installed::{File, add};
    use super::super::made::weights;
    use super::{EMOJI, tree, with_emoji};

    #[test]
    fn letters_of_a_picture_are_in_a_font_that_was_made() {
        let data =
            std::fs::read(concat!(env!("CARGO_MANIFEST_DIR"), "/fonts/jetbrains-mono/JetBrainsMono.ttf"))
                .unwrap();

        let file = File { data, index: 0, is_italic: false };
        add(weights(&file, &[].into(), "Fidele outlines").unwrap());

        let right_edge = |text| {
            let svg = format!(
                r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 99 99"><text y="20" font-family="Fidele outlines">{text}</text></svg>"#
            );

            tree(&svg).unwrap().root().abs_bounding_box().right()
        };

        // Only where all letters are as wide.
        assert!((right_edge("iiiim") - right_edge("mmmmm")).abs() < 0.01);
    }

    #[test]
    fn emoji_are_in_their_font_only_where_they_are_text() {
        assert_eq!(
            with_emoji(r#"<a href="🐶"><text>Shift 🐶!</text></a>"#),
            format!(r#"<a href="🐶"><text>Shift <tspan font-family="{EMOJI}">🐶</tspan>!</text></a>"#)
        );
    }
}
