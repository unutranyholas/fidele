//! Plain fonts out of a variable one, with its axes where they were moved to.

use super::installed::{File, REGULAR, has_usual_weights};
use allsorts::binary::read::ReadScope;
use allsorts::error::ParseError;
use allsorts::font_data::FontData;
use allsorts::tables::variable_fonts::fvar::FvarTable;
use allsorts::tables::{Fixed, FontTableProvider};
use allsorts::{tag, variations};
use anyhow::{Context as _, Result};
use rayon::prelude::*;
use std::borrow::Cow;
use std::collections::BTreeMap;

/// The weights the interface asks for.
const WEIGHTS: [u16; 4] = [400, 500, 600, 700];

const TRUE_TYPE: [u8; 4] = [0, 1, 0, 0];

/// A font for each weight. They are all as much lighter or bolder as the regular one is.
pub fn weights(file: &File, axes: &BTreeMap<String, f32>, name: &str) -> Result<Vec<Vec<u8>>> {
    WEIGHTS.into_par_iter().map(|weight| instance(file, axes, name, weight)).collect()
}

fn instance(file: &File, axes: &BTreeMap<String, f32>, name: &str, weight: u16) -> Result<Vec<u8>> {
    let font = ReadScope::new(&file.data).read::<FontData<'_>>()?;
    let tables = font.table_provider(usize::try_from(file.index)?)?;
    let fvar = tables.read_table_data(tag::FVAR)?;
    let fvar = ReadScope::new(&fvar).read::<FvarTable<'_>>()?;

    let place: Vec<_> = fvar
        .axes()
        .map(|axis| {
            let moved = axes.get(&tag::DisplayTag(axis.axis_tag).to_string()).copied();

            let value = if axis.axis_tag == tag::WGHT && has_usual_weights(axis.max_value.into()) {
                moved.unwrap_or(REGULAR) + f32::from(weight) - REGULAR
            } else {
                moved.unwrap_or_else(|| axis.default_value.into())
            };

            Fixed::from(value.clamp(axis.min_value.into(), axis.max_value.into()))
        })
        .collect();

    let italic = if file.is_italic { "Italic" } else { "" };
    let style = format!("{weight}{italic}");
    let named = Named { tables, names: names(name, &style) };
    let (mut made, _) = variations::instance(&named, &place).context("it can't be made")?;
    put_style(&mut made, weight, file.is_italic).context("it has no weight")?;

    // Apple's own mark of a TrueType font, which GPUI takes for something else.
    if made.starts_with(b"true") {
        made[..4].copy_from_slice(&TRUE_TYPE);
    }

    Ok(made)
}

/// The tables of a font under another name.
struct Named<T> {
    tables: T,
    names: Vec<u8>,
}

impl<T: FontTableProvider> FontTableProvider for Named<T> {
    fn table_data(&self, tag: u32) -> Result<Option<Cow<'_, [u8]>>, ParseError> {
        if tag == tag::NAME { Ok(Some(Cow::Borrowed(&self.names))) } else { self.tables.table_data(tag) }
    }

    fn has_table(&self, tag: u32) -> bool {
        self.tables.has_table(tag)
    }

    fn table_tags(&self) -> Option<Vec<u32>> {
        self.tables.table_tags()
    }
}

/// The table `name`: a family, a style, and names no other font has, for GPUI takes only one of each.
fn names(family: &str, style: &str) -> Vec<u8> {
    let whole = format!("{family} {style}");
    let postscript: String = whole.split(' ').collect();

    let records = [
        (1, family),
        (2, "Regular"),
        (3, &whole),
        (4, &whole),
        (6, &postscript),
        (16, family),
        (17, style),
        (25, &postscript),
    ];

    let mut heads = Vec::new();
    let mut texts = Vec::new();

    for (id, text) in records {
        let text: Vec<u8> = text.encode_utf16().flat_map(u16::to_be_bytes).collect();
        // For Windows, in Unicode, in English.
        heads.extend([3, 1, 0x409, id, short(text.len()), short(texts.len())]);
        texts.extend(text);
    }

    let start = [0, short(records.len()), short(6 + heads.len() * 2)];
    start.into_iter().chain(heads).flat_map(u16::to_be_bytes).chain(texts).collect()
}

fn short(length: usize) -> u16 {
    u16::try_from(length).unwrap_or(u16::MAX)
}

/// The weight it is asked for by, which isn't the one it has once the axis was moved.
fn put_style(font: &mut [u8], weight: u16, is_italic: bool) -> Option<()> {
    let (is_bold, is_regular) = (weight >= 600, weight < 600 && !is_italic);
    let bits = |italic: u16, bold: u16| u16::from(is_italic) * italic + u16::from(is_bold) * bold;

    let os2 = table(font, *b"OS/2")?;
    put(font, os2 + 4, weight)?;
    put(font, os2 + 62, bits(1, 1 << 5) + u16::from(is_regular) * (1 << 6))?;

    let head = table(font, *b"head")?;
    put(font, head + 44, bits(2, 1))
}

/// Where a table starts.
fn table(font: &[u8], name: [u8; 4]) -> Option<usize> {
    let record = font.get(12..)?.as_chunks::<16>().0.iter().find(|record| record.starts_with(&name))?;
    usize::try_from(u32::from_be_bytes(record.get(8..12)?.try_into().ok()?)).ok()
}

fn put(font: &mut [u8], at: usize, value: u16) -> Option<()> {
    font.get_mut(at..at + 2)?.copy_from_slice(&value.to_be_bytes());
    Some(())
}

#[cfg(test)]
mod tests {
    use super::{File, TRUE_TYPE, weights};
    use std::collections::BTreeMap;
    use ttf_parser::Face;

    /// The left edge and the width of a letter tell how thick it is.
    fn stem(font: &[u8]) -> Option<i16> {
        let face = Face::parse(font, 0).ok()?;
        let bounds = face.glyph_bounding_box(face.glyph_index('l')?)?;
        Some(bounds.x_max - bounds.x_min)
    }

    #[test]
    fn a_moved_weight_makes_every_weight_bolder_under_the_names_they_are_asked_for_by() -> anyhow::Result<()>
    {
        // The Mac's own font has Apple's mark.
        let data = std::fs::read(if cfg!(target_os = "macos") {
            "/System/Library/Fonts/SFNSMono.ttf"
        } else {
            concat!(env!("CARGO_MANIFEST_DIR"), "/fonts/jetbrains-mono/JetBrainsMono.ttf")
        })?;

        let file = File { data, index: 0, is_italic: false };
        let made = |weight| weights(&file, &BTreeMap::from([("wght".to_owned(), weight)]), "Fidele 1");
        let (own, bolder) = (made(400.)?, made(500.)?);

        for (font, weight) in bolder.iter().zip([400, 500, 600, 700]) {
            assert_eq!(font[..4], TRUE_TYPE);
            let face = Face::parse(font, 0)?;
            assert_eq!(face.weight().to_number(), weight);
            assert!(!face.is_variable());
            let families = face.names().into_iter().filter(|name| name.name_id == 16);
            assert_eq!(families.filter_map(|name| name.to_string()).collect::<Vec<_>>(), ["Fidele 1"]);
        }

        // Each is now what the next one was.
        for (bolder, next) in bolder.iter().zip(&own[1..]) {
            assert_eq!(stem(bolder), stem(next));
        }

        assert!(stem(&own[0]) < stem(&own[3]));
        Ok(())
    }
}
