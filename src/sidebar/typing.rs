//! Finds a row by the first letters of its name, typed one after another.

use std::time::{Duration, Instant};

/// After this long the next letter begins another name.
const PAUSE: Duration = Duration::from_millis(500);

#[derive(Default)]
pub struct Typing {
    typed: Vec<char>,
    /// The same letter again goes to the next name with it.
    steps: bool,
    last: Option<Instant>,
}

impl Typing {
    /// Which of the names it leads to from the one at `at`.
    pub fn find(&mut self, letter: char, names: &[&str], at: usize, now: Instant) -> Option<usize> {
        if self.last.is_none_or(|last| now.duration_since(last) >= PAUSE) {
            *self = Self::default();
        }

        if letter == ' ' && self.typed.is_empty() {
            return None;
        }

        let letter = lower(letter);
        self.steps = self.typed.last() == Some(&letter) && (self.steps || self.typed.len() == 1);
        self.typed.push(letter);
        self.last = Some(now);

        let from = |typed: &[char], start: usize| {
            let count = names.len();
            (0..count).map(|step| (start + step) % count).find(|at| starts_with(names[*at], typed))
        };

        match &*self.typed {
            [_] => from(&self.typed, at + 1),
            typed if self.steps => from(typed, at).or_else(|| from(&[letter], at + 1)),
            typed => from(typed, at),
        }
    }
}

fn starts_with(name: &str, typed: &[char]) -> bool {
    let mut letters = name.trim().chars().map(lower);
    typed.iter().all(|letter| letters.next() == Some(*letter))
}

fn lower(letter: char) -> char {
    letter.to_lowercase().next().unwrap_or(letter)
}

#[cfg(test)]
mod tests {
    use super::Typing;
    use std::time::{Duration, Instant};

    const NAMES: [&str; 5] = ["apple", "banana", "blueberry", "Bread", "cherry"];

    /// Where each letter leads to, typed at once after the one before it.
    fn typed(letters: &str, mut at: usize) -> Vec<Option<usize>> {
        let mut typing = Typing::default();
        let now = Instant::now();

        let mut find = |letter| {
            let found = typing.find(letter, &NAMES, at, now);
            at = found.unwrap_or(at);
            found
        };

        letters.chars().map(&mut find).collect()
    }

    #[test]
    fn letters_make_up_a_name_whatever_their_case() {
        assert_eq!(typed("BR", 0), [Some(1), Some(3)]);
        assert_eq!(typed("bx", 0), [Some(1), None]);
    }

    #[test]
    fn a_letter_goes_on_from_the_row_it_is_at_and_around() {
        assert_eq!(typed("b", 1), [Some(2)]);
        assert_eq!(typed("a", 0), [Some(0)]);
    }

    #[test]
    fn the_same_letter_steps_through_names() {
        assert_eq!(typed("bbbb", 0), [Some(1), Some(2), Some(3), Some(1)]);
    }

    #[test]
    fn a_pause_begins_another_name() {
        let mut typing = Typing::default();
        let now = Instant::now();

        assert_eq!(typing.find('b', &NAMES, 0, now), Some(1));
        assert_eq!(typing.find('c', &NAMES, 1, now + Duration::from_millis(500)), Some(4));
    }

    #[test]
    fn a_space_begins_nothing() {
        assert_eq!(typed(" b", 0), [None, Some(1)]);
    }
}
