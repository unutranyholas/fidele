//! The fonts this computer has, and with them those that were made.

use super::super::{Range, words};
use anyhow::{Context as _, Result};

use std::collections::BTreeMap;
use std::sync::{Arc, LazyLock, PoisonError, RwLock};
use ttf_parser::{Face, Tag};
use usvg::fontdb::{Database, FaceInfo, Source, Style};

/// What the names of fonts that were made start with.
pub const MADE_PREFIX: &str = "Fidele ";

/// The weight of text that isn't bold in any way.
pub const REGULAR: f32 = 400.;

/// The first variable fonts of the Mac count weights from one.
pub fn has_usual_weights(boldest: f32) -> bool {
    boldest >= REGULAR
}

static INSTALLED: LazyLock<RwLock<Arc<Database>>> = LazyLock::new(|| RwLock::new(Arc::new(read())));

fn read() -> Database {
    let mut database = Database::new();
    database.load_system_fonts();
    add_missing(&mut database);
    database
}

/// The fonts Fidele was drawn with, which few computers have.
const OWN: [(&str, [&[u8]; 2]); 2] = [
    (
        "Inter Variable",
        [
            include_bytes!("../../../fonts/inter/InterVariable.ttf"),
            include_bytes!("../../../fonts/inter/InterVariable-Italic.ttf"),
        ],
    ),
    (
        "JetBrains Mono",
        [
            include_bytes!("../../../fonts/jetbrains-mono/JetBrainsMono.ttf"),
            include_bytes!("../../../fonts/jetbrains-mono/JetBrainsMono-Italic.ttf"),
        ],
    ),
];

fn add_missing(database: &mut Database) {
    for (family, files) in OWN {
        if !database.faces().any(|face| name_of(face) == Some(family)) {
            for file in files {
                database.load_font_source(Source::Binary(Arc::new(file)));
            }
        }
    }
}

pub fn installed() -> Arc<Database> {
    INSTALLED.read().unwrap_or_else(PoisonError::into_inner).clone()
}

/// A font may have been installed since.
pub fn look_again() {
    let mut found = read();

    for face in installed().faces().filter(|face| is_made(face)) {
        found.load_font_source(face.source.clone());
    }

    *INSTALLED.write().unwrap_or_else(PoisonError::into_inner) = Arc::new(found);
}

pub fn add(made: Vec<Vec<u8>>) {
    let mut fonts = INSTALLED.write().unwrap_or_else(PoisonError::into_inner);

    for font in made {
        Arc::make_mut(&mut fonts).load_font_data(font);
    }
}

/// By the name `family` in the module above gives them.
fn is_made(face: &FaceInfo) -> bool {
    name_of(face).is_some_and(|name| name.starts_with(MADE_PREFIX))
}

/// Those with letters, by name; for code only those whose letters are all as wide.
pub fn families(for_code: bool) -> Vec<String> {
    let database = installed();
    let mut first_faces = BTreeMap::new();

    for face in database.faces().filter(|face| !is_made(face)) {
        // The system's own ones have names with a dot in front, and can't be asked for.
        if let Some(name) = name_of(face).filter(|name| !name.starts_with('.')) {
            first_faces.entry(name).or_insert(face.id);
        }
    }

    let is_wanted = |id| {
        let is_even = database.with_face_data(id, |data, index| is_even(&Face::parse(data, index).ok()?));
        is_even.flatten().is_some_and(|is_even| is_even || !for_code)
    };

    let mut names: Vec<_> =
        first_faces.into_iter().filter(|(_, id)| is_wanted(*id)).map(|(name, _)| name.to_owned()).collect();

    names.sort_by_key(|name| name.to_lowercase());
    names
}

/// By the letters themselves: many fonts for code don't say that they are.
fn is_even(face: &Face) -> Option<bool> {
    let width = |letter| face.glyph_hor_advance(face.glyph_index(letter)?);
    let widths = [width('i')?, width('m')?, width('W')?];
    Some(widths[0] == widths[1] && widths[1] == widths[2])
}

fn name_of(face: &FaceInfo) -> Option<&str> {
    face.families.first().map(|(name, _)| name.as_str())
}

pub struct File {
    pub data: Vec<u8>,
    pub index: u32,
    pub is_italic: bool,
}

/// The upright letters of a family and its italics, if they are variable.
pub fn variable_files(family: &str) -> Vec<File> {
    let database = installed();

    database
        .faces()
        .filter(|face| name_of(face) == Some(family))
        .filter_map(|face| {
            let read = database.with_face_data(face.id, |data, index| {
                Face::parse(data, index).is_ok_and(|face| face.is_variable()).then(|| data.to_vec())
            });

            let is_italic = face.style != Style::Normal;
            Some(File { data: read.flatten()?, index: face.index, is_italic })
        })
        .collect()
}

/// What can be moved in a variable font.
pub struct Axis {
    pub tag: String,
    pub name: String,
    pub range: Range,
    /// Where it stands unless it is moved.
    pub own: f32,
}

/// None in a font that isn't variable.
pub fn axes_of(family: &str) -> Vec<Axis> {
    let files = variable_files(family);

    files.iter().find(|file| !file.is_italic).and_then(|file| axes_in(file).ok()).unwrap_or_default()
}

fn axes_in(file: &File) -> Result<Vec<Axis>> {
    let face = Face::parse(&file.data, file.index).context("it can't be read")?;

    let axes = face.variation_axes().into_iter().filter(|axis| !axis.hidden).map(|axis| {
        let names = face.names().into_iter().filter(|name| name.name_id == axis.name_id);

        // Old fonts have them in letters of the Mac, which are the same in English.
        let mut names =
            names.filter_map(|name| name.to_string().or_else(|| String::from_utf8(name.name.to_vec()).ok()));

        let name = names.next();
        let (least, most) = (axis.min_value, axis.max_value);

        let is_weight = axis.tag == Tag::from_bytes(b"wght") && has_usual_weights(most);
        let own = if is_weight { REGULAR } else { axis.def_value };

        let step = match most - least {
            wide if wide >= 500. => 10.,
            wide if wide >= 10. => 1.,
            _ => 0.05,
        };

        Axis {
            name: words(&name.unwrap_or_else(|| axis.tag.to_string())),
            tag: axis.tag.to_string(),
            range: Range { least, most, step },
            own: own.clamp(least, most),
        }
    });

    Ok(axes.collect())
}

#[cfg(test)]
mod tests {
    use super::{add_missing, name_of};
    use usvg::fontdb::Database;

    #[test]
    fn a_computer_without_our_fonts_gets_each_file_once() {
        let mut database = Database::new();
        add_missing(&mut database);
        add_missing(&mut database);
        let mut names: Vec<_> = database.faces().filter_map(name_of).collect();
        names.sort_unstable();

        assert_eq!(names, ["Inter Variable", "Inter Variable", "JetBrains Mono", "JetBrains Mono"]);
    }
}
