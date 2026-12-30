//! The fonts of the interface and of code, with the axes the design has for them. GPUI can't move an axis, and
//! takes any optical size of a variable font for its regular one: such a font is made into plain ones, which GPUI takes
//! from memory under a name of their own.

mod installed;
mod made;
mod outlines;

pub use installed::{Axis, axes_of, families, look_again};
pub use outlines::outlined;

use super::{Typeface, design};
use anyhow::Result;
use gpui_kit::component::ThemeConfig;
use gpui_kit::*;
use installed::MADE_PREFIX;
use std::collections::HashMap;
use std::sync::{LazyLock, Mutex, PoisonError};

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Letters {
    Interface,
    Code,
}

impl Letters {
    pub const ALL: [Self; 2] = [Self::Interface, Self::Code];

    pub fn label(self) -> &'static str {
        match self {
            Self::Interface => "Interface",
            Self::Code => "Code",
        }
    }

    pub fn typeface(self) -> Typeface {
        let fonts = &design().fonts;

        match self {
            Self::Interface => fonts.interface.clone(),
            Self::Code => fonts.code.clone(),
        }
    }
}

/// Names of the fonts that were made, or of the family itself when they couldn't be. GPUI never lets go of a font.
static MADE: LazyLock<Mutex<HashMap<String, SharedString>>> = LazyLock::new(Mutex::default);

/// The name GPUI knows it by.
pub fn family(letters: Letters, cx: &App) -> SharedString {
    let typeface = letters.typeface();

    let mut all = MADE.lock().unwrap_or_else(PoisonError::into_inner);
    let name = format!("{MADE_PREFIX}{}", all.len());

    let made = all.entry(format!("{typeface:?}")).or_insert_with(|| {
        make(&typeface, &name, cx).unwrap_or_else(|error| {
            eprintln!("{} can't be made: {error:#}", typeface.family);
            typeface.family.clone().into()
        })
    });

    made.clone()
}

fn make(typeface: &Typeface, name: &str, cx: &App) -> Result<SharedString> {
    let files = installed::variable_files(&typeface.family);

    if files.is_empty() {
        return Ok(typeface.family.clone().into());
    }

    let mut fonts = Vec::new();

    for file in files {
        fonts.extend(made::weights(&file, &typeface.axes, name)?);
    }

    cx.text_system().add_fonts(fonts.iter().cloned().map(Into::into).collect())?;
    installed::add(fonts);
    Ok(name.to_owned().into())
}

pub fn put_in(theme: &mut ThemeConfig, cx: &App) {
    theme.font_family = Some(family(Letters::Interface, cx));
    theme.mono_font_family = Some(family(Letters::Code, cx));
}
