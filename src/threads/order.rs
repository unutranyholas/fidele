//! Paths in the order of JavaScript's `localeCompare`, in which threads have always been listed.

/// Marks, digits and letters as Unicode's collation orders them.
const ORDER: &str = " _-,;:!?.'\"()[]{}@*/\\&#%`^+<=>|~$0123456789abcdefghijklmnopqrstuvwxyz";

/// Letters first without their case; where that is all the difference, small ones come first. What isn't ASCII comes
/// last, by its code.
pub fn order_of(path: &str) -> (Vec<usize>, Vec<bool>) {
    let place = |letter: char| ORDER.find(letter).unwrap_or(ORDER.len() + letter as usize);

    (
        path.chars().flat_map(char::to_lowercase).map(place).collect(),
        path.chars().map(char::is_uppercase).collect(),
    )
}
