//! What was read, known by its text: it doesn't matter where the code was read, or where it stands now.

pub mod files;
pub mod marks;
pub mod prints;

/// Names the text of a file or of a patch: line numbers belong to it.
pub fn text_version(text: &str) -> String {
    sha1_smol::Sha1::from(text).digest().to_string()
}
