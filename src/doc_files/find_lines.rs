//! Finds code by the text on its lines.

use crate::docs::doc::Anchor;

/// First line containing `find`, and with `to` the first line after it containing `to`.
pub fn find_lines(text: &str, find: &str, to: Option<&str>) -> Anchor {
    let mut lines = (1..).zip(text.split('\n'));
    let mut next_with = |what: &str| lines.find(|(_, line)| line.contains(what)).map(|(number, _)| number);
    let gone = |text: &str| Anchor::NoMatch { text: text.to_owned() };

    let Some(first) = next_with(find) else {
        return gone(find);
    };

    match to {
        None => Anchor::Found { lines: (first, first) },
        Some(to) => next_with(to).map_or_else(|| gone(to), |last| Anchor::Found { lines: (first, last) }),
    }
}

#[cfg(test)]
mod tests {
    use super::find_lines;
    use crate::docs::doc::Anchor;

    const TEXT: &str = "const a = 1;\nconst database = get(id);\nreturn x;\nconst database =\n  other;";

    #[test]
    fn to_is_looked_for_below_the_found_line_so_both_can_share_text() {
        let found = find_lines(TEXT, "const database = get", Some("const database ="));
        assert_eq!(found, Anchor::Found { lines: (2, 4) });
    }

    #[test]
    fn a_missing_find_or_to_says_which_text_is_gone() {
        assert_eq!(find_lines(TEXT, "nothing", None), Anchor::NoMatch { text: "nothing".into() });
        assert_eq!(find_lines(TEXT, "const a", Some("nowhere")), Anchor::NoMatch { text: "nowhere".into() });
    }
}
