//! The numbers that were chosen for how Fidele looks. They are in `themes/design.json`, which an open window takes as soon
//! as it is saved, and which the window of `tuner/` writes; what follows from them is counted where it is used.

use super::palette::{STEPS, Tint};
use super::{Letters, Palette, Part};
use crate::files::{can_save_look, files};
use crate::programs::quiet;
use anyhow::{Context as _, Result, ensure};
use indexmap::IndexMap;
use serde::Deserialize;
use std::collections::BTreeMap;
use std::sync::{Arc, LazyLock, PoisonError, RwLock};

const FILE: &str = "design.json";
const BUILT_IN: &str = include_str!("../../themes/design.json");

static DESIGN: LazyLock<RwLock<Arc<Design>>> = LazyLock::new(|| {
    let loaded = on_disk().unwrap_or_else(|error| {
        eprintln!("{FILE} can't be read: {error:#}");
        built_in()
    });

    RwLock::new(Arc::new(loaded))
});

pub fn design() -> Arc<Design> {
    DESIGN.read().unwrap_or_else(PoisonError::into_inner).clone()
}

fn take(loaded: Design) {
    *DESIGN.write().unwrap_or_else(PoisonError::into_inner) = Arc::new(loaded);
}

/// After a mistake in the file everything stays as it was.
pub fn reload_design() {
    match on_disk() {
        Ok(loaded) => take(loaded),
        Err(error) => eprintln!("{FILE} can't be read: {error:#}"),
    }
}

fn on_disk() -> Result<Design> {
    parse(std::fs::read_to_string(files().themes.join(FILE))?)
}

fn built_in() -> Design {
    parse(BUILT_IN.to_owned()).expect("the design the app is built with has everything")
}

/// As last committed, which is what a number goes back to.
pub fn committed_design() -> Design {
    let committed = quiet("git").args(["show", "HEAD:./design.json"]).current_dir(files().themes).output();

    let text =
        committed.ok().filter(|git| git.status.success()).and_then(|git| String::from_utf8(git.stdout).ok());

    text.and_then(|text| parse(text).ok()).unwrap_or_else(built_in)
}

/// Changes one number and leaves the rest of the file as it is written.
pub fn save_number(path: &[&str], value: f32) {
    save(&path.join(" "), |text| with_number(text, path, value));
}

pub fn save_fonts(letters: Letters, typeface: &Typeface) {
    save("fonts", |text| {
        let mut fonts = parse(text.to_owned())?.fonts;

        match letters {
            Letters::Interface => fonts.interface = typeface.clone(),
            Letters::Code => fonts.code = typeface.clone(),
        }

        with_fonts(text, &fonts)
    });
}

fn save(what: &str, change: impl Fn(&str) -> Result<String>) {
    let change = || {
        if !can_save_look() {
            return parse(change(&design().text_of_file)?);
        }

        let changed = parse(change(&on_disk()?.text_of_file)?)?;
        let file = files().themes.join(FILE);
        // Written beside and moved, so that nobody reads half of it.
        let beside = file.with_extension("new");
        std::fs::write(&beside, &changed.text_of_file)?;
        std::fs::rename(beside, file)?;
        Ok(changed)
    };

    match change() {
        Ok(changed) => take(changed),
        Err(error) => eprintln!("{what} can't be saved: {error:#}"),
    }
}

fn with_fonts(text: &str, fonts: &Fonts) -> Result<String> {
    let (before, after) = text.split_once("\"fonts\":").context("There are no fonts")?;
    let mut old = serde_json::Deserializer::from_str(after).into_iter::<serde::de::IgnoredAny>();
    old.next().context("There are no fonts")??;
    let rest = after.get(old.byte_offset()..).unwrap_or_default();

    let line = |Typeface { family, axes }: &Typeface| -> Result<String> {
        let axes: Vec<_> = axes.iter().map(|(tag, value)| format!("\"{tag}\": {value}")).collect();
        let axes = if axes.is_empty() { "{}".to_owned() } else { format!("{{ {} }}", axes.join(", ")) };
        Ok(format!("{{ \"family\": {}, \"axes\": {axes} }}", serde_json::to_string(family)?))
    };

    let (interface, code) = (line(&fonts.interface)?, line(&fonts.code)?);
    Ok(format!("{before}\"fonts\": {{\n    \"interface\": {interface},\n    \"code\": {code}\n  }}{rest}"))
}

fn with_number(text: &str, path: &[&str], value: f32) -> Result<String> {
    let mut before = String::new();
    let mut after = text;

    for name in path {
        let key = format!("\"{name}\":");
        let (passed, rest) = after.split_once(&key).with_context(|| format!("There is no {name}"))?;
        before.push_str(passed);
        before.push_str(&key);
        after = rest;
    }

    let is_of_number = |letter: char| matches!(letter, '-' | '.' | '0'..='9');
    let rest = after.trim_start().trim_start_matches(is_of_number);
    Ok(format!("{before} {value}{rest}"))
}

fn parse(text: String) -> Result<Design> {
    let mut design: Design = serde_json::from_str(&text)?;
    design.sizes = sizes_in(&text)?;
    design.text_of_file = text;

    for palette in Palette::ALL {
        design.tints.get(&palette).with_context(|| format!("{palette:?} has no tint"))?;

        for part in palette.parts() {
            let step = design.steps.get(part).with_context(|| format!("{part:?} has no step"))?;
            ensure!((1..=STEPS).contains(step), "{part:?} has the step {step}");
        }
    }

    ensure!(
        design.grid.cell > 0. && design.code.line > 0. && design.sidebar.row > 0.,
        "The grid, a line of code and a row can't have no height"
    );
    Ok(design)
}

/// The numbers that aren't about colours, by their groups, in the order of the file.
pub type Sizes = IndexMap<String, IndexMap<String, f32>>;

#[derive(Deserialize)]
#[serde(untagged)]
enum Group {
    Sizes(IndexMap<String, f32>),
    Tints(serde::de::IgnoredAny),
}

fn sizes_in(text: &str) -> Result<Sizes> {
    let mut groups: IndexMap<String, Group> = serde_json::from_str(text)?;
    groups.shift_remove("steps");

    let sizes = groups.into_iter().filter_map(|(name, group)| match group {
        Group::Sizes(sizes) => Some((name, sizes)),
        Group::Tints(_) => None,
    });

    Ok(sizes.collect())
}

/// What a number can be.
#[derive(Clone, Copy)]
pub struct Range {
    pub least: f32,
    pub most: f32,
    pub step: f32,
}

/// Up to twice what it is, but for what needs other steps or would look like nothing.
pub fn range_of(group: &str, name: &str, committed: f32) -> Range {
    let (least, most, step) = match (group, name) {
        ("text" | "code", "interface" | "docs" | "counts" | "font") => (8., 24., 0.5),
        // In whole pixels, or lines between rows would blur.
        ("code", "line") | ("text", "interfaceLine") | ("sidebar", "row") => (12., 32., 1.),
        ("reading", "mostLines") => (100., 10_000., 100.),
        ("scrollbar", "thumb") => (0., 0.8, 0.01),
        _ if committed < 1. => (0.05, 1., 0.01),
        _ if committed < 4. => (0.5, 8., 0.25),
        _ if committed < 20. => (1., committed * 2., 0.5),
        _ => (1., committed * 2., 1.),
    };

    Range { least, most, step }
}

/// `mostLines` as "Most lines".
pub fn words(name: &str) -> String {
    let mut words = String::new();

    for letter in name.chars() {
        if words.is_empty() {
            words.extend(letter.to_uppercase());
        } else if letter.is_uppercase() {
            words.push(' ');
            words.extend(letter.to_lowercase());
        } else {
            words.push(letter);
        }
    }

    words
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Design {
    #[serde(skip)]
    text_of_file: String,
    #[serde(skip)]
    pub sizes: Sizes,
    pub tints: BTreeMap<Palette, Tint>,
    pub steps: BTreeMap<Part, usize>,
    pub fonts: Fonts,
    pub grid: Grid,
    pub text: Text,
    pub icons: Icons,
    pub title: Title,
    pub window: Window,
    pub note: Note,
    pub code: Code,
    pub wave: Wave,
    pub scrollbar: Scrollbar,
    pub reading: Reading,
    pub sidebar: Sidebar,
    pub thread: Thread,
}

#[derive(Debug, Deserialize)]
pub struct Fonts {
    pub interface: Typeface,
    pub code: Typeface,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Typeface {
    pub family: String,
    /// Those that were moved, by the tags they have in the font.
    pub axes: BTreeMap<String, f32>,
}

#[derive(Debug, Deserialize)]
pub struct Grid {
    /// Its side.
    pub cell: f32,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Text {
    pub interface: f32,
    pub interface_line: f32,
    pub docs: f32,
    pub counts: f32,
}

/// Those in rows of trees have a size of their own.
#[derive(Debug, Deserialize)]
pub struct Icons {
    pub button: f32,
    pub menu: f32,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Title {
    pub height: f32,
    /// From a window's edge to the words.
    pub side: f32,
    /// Also of the project, the worktree and the branch.
    pub button: f32,
    /// Between groups, and at the sides of a count.
    pub gap: f32,
    pub widest_name: f32,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Window {
    /// From the edges of the screen.
    pub margin: f32,
    /// From what it was opened from.
    pub apart: f32,
    pub narrowest: f32,
    pub lowest: f32,
    pub opens_narrowest: f32,
    pub opens_lowest: f32,
    pub opens_tallest: f32,
    /// Of the screen.
    pub opens_widest_part: f32,
    /// Between windows that were opened from nowhere.
    pub cascade: f32,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Note {
    pub width: f32,
    pub apart: f32,
    /// How high a comment that isn't sent opens.
    pub draft: f32,
    /// What each message adds to a thread's height.
    pub message: f32,
    pub tallest: f32,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Code {
    pub font: f32,
    pub line: f32,
    /// From an edge of a column to what is in it.
    pub edge: f32,
    /// Between a line's number and where its code has its background.
    pub number_gap: f32,
    /// Over and under a file that has no heading.
    pub padding: f32,
    /// Between the two sides of a diff, where bands go from one to the other.
    pub divider: f32,
    pub file_heading: f32,
    /// Under a file of a diff. The name of the next one stands closer to its own lines.
    pub files_apart: f32,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Wave {
    pub length: f32,
    pub height: f32,
    pub line: f32,
    pub hovered_line: f32,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Scrollbar {
    pub width: f32,
    pub inset: f32,
    /// How dark it is.
    pub thumb: f32,
    pub mark: f32,
    /// From one lane of marks to the next.
    pub mark_step: f32,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Reading {
    pub strip: f32,
    pub least_circle: f32,
    pub most_circle: f32,
    /// In a file with the smallest circle.
    pub least_lines: f32,
    /// In a file with the largest circle.
    pub most_lines: f32,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Sidebar {
    pub width: f32,
    pub narrowest: f32,
    /// Of the whole window.
    pub widest_part: f32,
    pub tab: f32,
    pub tab_line: f32,
    pub side: f32,
    /// The column of a sign: a chevron, an icon or a circle has its middle in it, and may be larger.
    pub sign: f32,
    pub gap: f32,
    /// How far a row stands in from the folder it is in: its sign is under the folder's name.
    pub step: f32,
    pub icon: f32,
    /// The height of a file's or a commit's row.
    pub row: f32,
    /// Over and under rows.
    pub list_padding: f32,
    pub corner: f32,
    /// The most they take at first, when they are many.
    pub commits: f32,
    pub fewest_commits: f32,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Thread {
    pub line: f32,
    pub start: f32,
    pub end: f32,
}

#[cfg(test)]
mod tests {
    use super::{BUILT_IN, Typeface, parse, with_fonts, with_number};

    #[test]
    fn a_design_with_a_mistake_isnt_taken() -> anyhow::Result<()> {
        let is_taken = |text: &str| parse(text.to_owned()).is_ok();
        assert!(is_taken(BUILT_IN));

        for (group, name) in [("title", "\"height\""), ("steps", "\"Unread\""), ("scrollbar", "\"thumb\"")] {
            let (before, after) = BUILT_IN.split_once(&format!("\"{group}\"")).unwrap_or_default();
            let misspelt = format!("{before}\"{group}\"{}", after.replacen(name, "\"thier\"", 1));
            assert!(!is_taken(&misspelt), "{group} {name}");
        }

        for (path, value) in [(["steps", "Unread"], 13.), (["code", "line"], 0.), (["sidebar", "row"], 0.)] {
            let wrong = with_number(BUILT_IN, &path, value)?;
            assert!(!is_taken(&wrong), "{path:?}");
        }

        Ok(())
    }

    #[test]
    fn fonts_are_changed_and_the_rest_stays_as_written() -> anyhow::Result<()> {
        let mut fonts = parse(BUILT_IN.to_owned())?.fonts;
        assert_eq!(with_fonts(BUILT_IN, &fonts)?, BUILT_IN);

        let axes = [("ROND".to_owned(), 80.), ("opsz".to_owned(), 12.5)].into();
        fonts.code = Typeface { family: "Allo \"Variable\"".to_owned(), axes };
        let changed = with_fonts(BUILT_IN, &fonts)?;
        assert_eq!(parse(changed.clone())?.fonts.code, fonts.code);
        assert_eq!(changed.lines().count(), BUILT_IN.lines().count());
        Ok(())
    }

    #[test]
    fn a_number_is_changed_in_its_own_group_and_the_rest_stays_as_written() -> anyhow::Result<()> {
        let text = "{\n  \"wave\": { \"line\": 1, \"height\": 1.5 },\n  \"code\": {\n    \"font\": 12,\n    \"line\": 16\n  }\n}\n";

        assert_eq!(with_number(text, &["code", "line"], 20.)?, text.replace("16", "20"));
        assert_eq!(with_number(text, &["wave", "height"], 0.25)?, text.replace("1.5", "0.25"));
        with_number(text, &["code", "height"], 1.).unwrap_err();
        Ok(())
    }
}
