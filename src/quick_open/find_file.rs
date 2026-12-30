//! Finds files by pieces of their paths, those that match by name first.

use super::fuzzy::{Query, Text, match_all};
use std::ops::Range;

/// Worse matches aren't shown.
const LEAST: f64 = 0.2;

#[derive(Clone, Debug, PartialEq)]
pub struct FoundFile {
    pub path: String,
    /// Which letters of the path match, counted from 0.
    pub matched: Vec<usize>,
}

struct File {
    path: String,
    name: Text,
    whole: Text,
    /// How many letters are before the name.
    before_name: usize,
}

#[derive(Default)]
pub struct FileFinder {
    files: Vec<File>,
}

impl FileFinder {
    pub fn new(paths: &[String]) -> Self {
        let file = |path: &String| {
            let (folder, name) = path.split_at(name_start(path));

            File {
                path: path.clone(),
                name: Text::new(name),
                whole: Text::new(path),
                before_name: folder.chars().count(),
            }
        };

        Self { files: paths.iter().map(file).collect() }
    }

    /// The best ones, the first of them on top.
    pub fn find(&self, typed: &str, most: usize) -> Vec<FoundFile> {
        let query = Query::new(typed);
        let mut best = Best::new(most);

        if query.is_empty() {
            return Vec::new();
        }

        for file in &self.files {
            let Some([name, path]) = match_all(&query, [&file.name, &file.whole]) else {
                continue;
            };

            let score = name.score.max(path.score / 2.);

            if score < LEAST {
                continue;
            }

            let matched = if name.score > 0. {
                name.letters.iter().map(|letter| letter + file.before_name).collect()
            } else {
                path.letters
            };

            best.add(score, FoundFile { path: file.path.clone(), matched });
        }

        best.sorted()
    }
}

/// The characters `within` of a found path, cut where those that match begin and end.
pub fn marked_parts(found: &FoundFile, within: Range<usize>) -> Vec<(String, bool)> {
    let mut parts: Vec<(String, bool)> = Vec::new();

    for (at, letter) in found.path.chars().enumerate().take(within.end).skip(within.start) {
        let is_match = found.matched.contains(&at);

        match parts.last_mut() {
            Some((part, same)) if *same == is_match => part.push(letter),
            _ => parts.push((letter.to_string(), is_match)),
        }
    }

    parts
}

pub fn name_start(path: &str) -> usize {
    path.rfind('/').map_or(0, |slash| slash + 1)
}

/// The best of what was found, the worst of them first: a heap that puts equal ones in the same order as fuzzysort's.
struct Best<T> {
    items: Vec<(f64, T)>,
    most: usize,
}

impl<T> Best<T> {
    fn new(most: usize) -> Self {
        Self { items: Vec::new(), most }
    }

    fn add(&mut self, score: f64, item: T) {
        if self.items.len() < self.most {
            self.items.push((score, item));
            self.up(self.items.len() - 1);
        } else if self.items.first().is_some_and(|worst| score > worst.0) {
            self.items[0] = (score, item);
            self.down_and_up(self.items.len());
        }
    }

    fn sorted(mut self) -> Vec<T> {
        for end in (1..self.items.len()).rev() {
            self.items.swap(0, end);
            self.down_and_up(end);
        }

        self.items.into_iter().map(|(_, item)| item).collect()
    }

    fn up(&mut self, mut at: usize) {
        while at > 0 && self.items[at].0 < self.items[(at - 1) / 2].0 {
            self.items.swap(at, (at - 1) / 2);
            at = (at - 1) / 2;
        }
    }

    /// The first one goes to the very end and from there up to its place, which is what decides between equal ones.
    fn down_and_up(&mut self, len: usize) {
        let mut at = 0;

        while 2 * at + 1 < len {
            let left = 2 * at + 1;
            let right = left + 1;
            let child = if right < len && self.items[right].0 < self.items[left].0 { right } else { left };
            self.items.swap(at, child);
            at = child;
        }

        self.up(at);
    }
}

#[cfg(test)]
mod tests {
    use super::{Best, FileFinder, FoundFile, marked_parts};

    const PATHS: [&str; 4] = [
        "src/month-view/index.ts",
        "src/month/month-view-grid.tsx",
        "src/month/month-view.tsx",
        "src/agenda/agenda-view.tsx",
    ];

    fn found(typed: &str) -> Vec<(String, String)> {
        let found = FileFinder::new(&PATHS.map(str::to_owned)).find(typed, 10);

        let marked = |path: &str, matched: Vec<usize>| {
            matched.into_iter().filter_map(|at| path.chars().nth(at)).collect::<String>()
        };

        found.into_iter().map(|file| (marked(&file.path, file.matched), file.path)).collect()
    }

    #[test]
    fn files_that_match_by_name_come_first() {
        let paths = ["src/month/month-view.tsx", "src/month/month-view-grid.tsx", "src/month-view/index.ts"];
        assert_eq!(found("month-view"), paths.map(|path| ("month-view".to_owned(), path.to_owned())));
    }

    #[test]
    fn pieces_of_a_path_find_it_and_are_marked() {
        assert_eq!(found("agenda/view"), [("agenda/view".into(), "src/agenda/agenda-view.tsx".into())]);
    }

    #[test]
    fn a_path_is_cut_where_matches_begin_and_end() {
        let found = FoundFile { path: "src/pear.ts".to_owned(), matched: vec![2, 4, 5] };
        let parts = [("pe".to_owned(), true), ("ar.ts".to_owned(), false)];

        assert_eq!(marked_parts(&found, 4..11), parts);
    }

    #[test]
    fn what_matches_poorly_is_left_out() {
        assert!(found("sxx").is_empty());
        assert!(found("hinx").is_empty());
        assert!(found(" ").is_empty());
    }

    #[test]
    fn the_best_few_stay_and_equal_ones_are_ordered_as_on_the_page() {
        let mut best = Best::new(3);

        for (score, item) in [(1., "a"), (3., "b"), (1., "c"), (2., "d"), (2., "e")] {
            best.add(score, item);
        }

        assert_eq!(best.sorted(), ["b", "e", "d"]);
    }
}
