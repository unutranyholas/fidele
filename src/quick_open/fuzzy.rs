//! How well pieces of a text match it: the scores of the npm package fuzzysort 4.1. Unlike it, a space or an
//! accented letter in the text is a sign like any other.

/// A letter at the start of a word goes back at most this many times for a better place.
const MOST_RETURNS: usize = 200;

/// For each letter a later word is before the previous one.
const REVERSED: f64 = 3.;

/// Words that match worse than this are not marked in the text.
const GOOD: f64 = 0.5;

pub struct Query {
    words: Vec<Vec<char>>,
}

impl Query {
    pub fn new(typed: &str) -> Self {
        let mut words: Vec<Vec<char>> = Vec::new();

        for word in typed.split_whitespace().map(|word| word.chars().map(lower).collect()) {
            if !words.contains(&word) {
                words.push(word);
            }
        }

        Self { words }
    }

    pub fn is_empty(&self) -> bool {
        self.words.is_empty()
    }
}

/// How well a text matches: from 0 to 1, or more for an exact match.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Match {
    pub score: f64,
    /// Which letters of the text match, counted from 0.
    pub letters: Vec<usize>,
}

pub struct Text {
    letters: Vec<char>,
    /// Where words begin, signs between them too.
    starts: Vec<usize>,
}

impl Text {
    pub fn new(text: &str) -> Self {
        let letters: Vec<char> = text.chars().collect();
        let starts = (0..letters.len()).filter(|at| starts_word(&letters, *at)).collect();

        Self { letters: letters.into_iter().map(lower).collect(), starts }
    }
}

/// Of a query with several words each has to match some of the texts. None if one doesn't.
pub fn match_all<const TEXTS: usize>(query: &Query, texts: [&Text; TEXTS]) -> Option<[Match; TEXTS]> {
    if let [word] = &*query.words {
        let matches = texts.map(|text| {
            find(word, text, &text.starts).map_or_else(Match::default, |found| Match {
                score: normalized(found.score),
                letters: found.letters,
            })
        });

        return matches.iter().any(|each| each.score > 0.).then_some(matches);
    }

    let mut found = texts.map(|text| words_in(query, text));

    for word in 0..query.words.len() {
        let score = |words: &Words| words.found[word].as_ref().map(|found| found.score);
        let mut best = 0;

        for at in 1..TEXTS {
            if score(&found[at]) > score(&found[best]) {
                best = at;
            }
        }

        let letters = found[best].found[word].as_ref()?.letters.clone();
        found[best].marked.extend(letters);
    }

    Some(found.map(|Words { score, mut marked, .. }| {
        marked.sort_unstable();
        marked.dedup();
        Match { score: score.map_or(0., normalized), letters: marked }
    }))
}

struct Found {
    score: f64,
    letters: Vec<usize>,
}

struct Words {
    /// Of all words that match, none if no word does.
    score: Option<f64>,
    found: Vec<Option<Found>>,
    marked: Vec<usize>,
}

fn words_in(query: &Query, text: &Text) -> Words {
    let count = query.words.len();
    let mut starts = text.starts.clone();
    let mut words = Words { score: None, found: Vec::new(), marked: Vec::new() };
    let mut previous = 0;

    for (index, word) in query.words.iter().enumerate() {
        let found = find(word, text, &starts);

        if let Some(Found { score, letters }) = &found {
            let (first, end) = (letters[0], letters[letters.len() - 1] + 1);

            // The rest of a word that matched whole is a word for those that follow.
            if index + 1 < count
                && end - first == letters.len()
                && end < text.letters.len()
                && let Err(at) = starts.binary_search(&end)
            {
                starts.insert(at, end);
            }

            let reversed = previous.max(first) - first;
            *words.score.get_or_insert(0.) += score / count as f64 - reversed as f64 * REVERSED;
            previous = first;

            if *score >= raw(GOOD) {
                words.marked.extend(letters);
            }
        }

        words.found.push(found);
    }

    words
}

fn find(word: &[char], text: &Text, starts: &[usize]) -> Option<Found> {
    let mut letters = in_order(word, &text.letters)?;
    let is_here = |at: &usize| text.letters[*at..].starts_with(word);
    let whole = (letters[0]..text.letters.len()).find(is_here).filter(|_| word.len() > 1);

    // A later place counts for more when a word begins there.
    let at_start =
        whole.and_then(|whole| starts.iter().copied().find(|start| *start >= whole && is_here(start)));

    let by_words = match at_start {
        Some(at) if at == letters[0] => None,
        _ => by_starts(word, &text.letters, starts),
    };

    let is_strict = at_start == Some(letters[0]) || by_words.is_some();

    let whole_at = at_start.or(whole.filter(|_| by_words.is_none()));

    if let Some(at) = whole_at {
        letters = (at..at + word.len()).collect();
    } else if let Some(by_words) = by_words {
        letters = by_words;
    }

    let (first, end) = (letters[0], letters[letters.len() - 1] + 1);

    let is_whole_word = whole.is_some()
        && end - first == word.len()
        && (end == text.letters.len() || starts.binary_search(&end).is_ok());

    let jumps: Vec<usize> =
        letters.windows(2).filter(|pair| pair[1] - pair[0] != 1).map(|pair| pair[1]).collect();

    let skipped = end - first - word.len();
    let mut score = -((jumps.iter().sum::<usize>() + (12 + skipped) * jumps.len()) as f64);

    score -= (first * first) as f64 * 0.2;

    if !is_strict {
        score *= 1000.;
    } else if starts.len() > 24 {
        score *= ((starts.len() - 24) * 10) as f64;
    }

    let too_long = (text.letters.len() - word.len()) as f64 / 2.;
    let bonus = (1 + word.len() * word.len()) as f64;
    score -= too_long;
    score /= if whole.is_some() { bonus } else { 1. };
    score /= if at_start.is_some() { bonus } else { 1. };
    score -= too_long;

    if is_whole_word {
        score += (-score * 0.8).min(4.);
    }

    Some(Found { score, letters })
}

/// The first place of each letter after the one before it.
fn in_order(word: &[char], text: &[char]) -> Option<Vec<usize>> {
    let mut rest = text.iter().enumerate();
    word.iter().map(|letter| rest.find(|(_, each)| *each == letter).map(|(at, _)| at)).collect()
}

/// Letters that go on from starts of words only.
fn by_starts(word: &[char], text: &[char], starts: &[usize]) -> Option<Vec<usize>> {
    let mut letters = Vec::new();
    let mut returns = 0;
    let mut next = 0;

    while next < starts.len() {
        let mut at = starts[next];
        next += 1;

        while text.get(at) == Some(&word[letters.len()]) {
            letters.push(at);
            at += 1;

            if letters.len() == word.len() {
                return Some(letters);
            }
        }

        while next < starts.len() && starts[next] <= at {
            next += 1;
        }

        while next == starts.len() {
            let last = letters.pop()?;
            returns += 1;

            if returns > MOST_RETURNS {
                return None;
            }

            next = starts.partition_point(|start| *start <= last);
        }
    }

    None
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    Sign,
    Lower,
    Upper,
    Other,
}

fn kind(letter: char) -> Kind {
    match letter {
        _ if letter.is_lowercase() => Kind::Lower,
        _ if letter.is_uppercase() => Kind::Upper,
        _ if letter.is_alphanumeric() => Kind::Other,
        _ => Kind::Sign,
    }
}

/// `month-view` and `monthView` have two words, `HTTPServer` too.
fn starts_word(text: &[char], at: usize) -> bool {
    let before = |by: usize| at.checked_sub(by).map_or(Kind::Sign, |at| kind(text[at]));

    match (before(1), kind(text[at])) {
        (Kind::Sign, _) | (_, Kind::Sign) => true,
        (Kind::Upper, Kind::Upper) => {
            before(2) == Kind::Upper && text.get(at + 1).is_some_and(|next| kind(*next) == Kind::Lower)
        }
        (_, kind) => kind == Kind::Upper,
    }
}

fn lower(letter: char) -> char {
    letter.to_lowercase().next().unwrap_or(letter)
}

fn normalized(score: f64) -> f64 {
    if score > 1. { score } else { (((1. - score).powf(0.04307) - 1.) * -2.).exp() }
}

fn raw(normalized: f64) -> f64 {
    1. - (normalized.ln() / -2. + 1.).powf(1. / 0.04307)
}

#[cfg(test)]
mod tests {
    use super::{Match, Query, Text, match_all};

    const SCORES: &[(&str, &str, f64)] = &[
        ("mv", "month-view.tsx", 0.7162112133813928),
        ("month-view", "month-view.tsx", 0.9712249215179818),
        ("view", "month-view.tsx", 0.9394482894294617),
        ("iew", "month-view.tsx", 0.5010544718180546),
        ("mgt", "MonthViewGrid.test.ts", 0.6519916717702989),
        ("onhvw", "month-view.tsx", 0.292847169138045),
        ("g", "month-view-grid.tsx", 0.7031545800195017),
        ("agenda/view", "src/agenda/agenda-view.tsx", 0.684557999428046),
        ("hs", "HTTPServer.ts", 0.7270222893385029),
        ("ts", "tests.ts", 0.955733887621854),
        ("view month", "month-view.tsx", 0.7593432010139048),
        ("abc", "ab-abd-bc-abc.ts", 0.889119813994418),
        ("fic", "f-i-f-c-fi-x-fic", 0.8862033227553257),
        ("aab", "a-ab-aab", 0.9645381190777153),
        ("index", "index.ts", 0.9774990430991605),
        ("x", "a/b/c/d/e/f/g/h/i/j/k/l/m/n/o/p/q/r/s/t/u/v/w/x.ts", 0.2747549352555974),
        ("wx", "a/b/c/d/e/f/g/h/i/j/k/l/m/n/o/p/q/r/s/t/u/v/w/x.ts", 0.27270001249450976),
    ];

    fn one(typed: &str, text: &str) -> Option<Match> {
        match_all(&Query::new(typed), [&Text::new(text)]).map(|[found]| found)
    }

    /// Scores of fuzzysort itself.
    #[test]
    fn scores_are_those_of_the_page() {
        for &(typed, text, score) in SCORES {
            let found = one(typed, text).unwrap_or_default().score;
            assert!((found - score).abs() < 1e-9, "{typed} in {text}: {found}, not {score}");
        }
    }

    #[test]
    fn a_text_without_some_letter_does_not_match() {
        assert_eq!(one("pear", "part"), None);
        assert_eq!(one("month pear", "month-view"), None);
    }

    #[test]
    fn each_word_matches_the_text_it_is_better_in() {
        let (name, path) = (Text::new("grid.tsx"), Text::new("src/month/grid.tsx"));
        let found = match_all(&Query::new("grid month"), [&name, &path]);
        let letters = found.map(|[name, path]| (name.letters, path.letters));

        assert_eq!(letters, Some(((0..4).collect(), (4..9).chain(10..14).collect())));
    }
}
