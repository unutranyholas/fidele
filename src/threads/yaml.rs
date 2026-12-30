//! Text as a value in YAML, written to the byte as the npm package `yaml` does, which wrote
//! the files there are. Only what a thread needs: a value under a key at the top level, with no line folded, for the package reads
//! some folded texts back changed.

use regex::Regex;
use std::sync::LazyLock;

const INDENT: &str = "  ";

/// Shorter quoted text keeps its line ends as `\n`.
const MULTI_LINE_LENGTH: usize = 40;

static MARKED: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"^[\n\t ,\[\]{}#&*!|>'"%@`]|^[?-]$|^[?-][ \t]|[\n:][ \t]|[ \t]\n|[\n\t ]#|[\n\t :]$"#)
        .expect("the pattern of text that YAML would read as its own marks is valid")
});

/// What YAML reads as nothing, a truth value or a number.
static OF_ANOTHER_TYPE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"(?x)^(?: ~ | [Nn]ull | NULL | [Tt]rue | TRUE | [Ff]alse | FALSE
            | 0o[0-7]+ | [-+]?[0-9]+ | 0x[0-9a-fA-F]+
            | [-+]?\.(?:inf|Inf|INF) | \.nan | \.NaN | \.NAN
            | [-+]?(?:\.[0-9]+ | [0-9]+(?:\.[0-9]*)?)[eE][-+]?[0-9]+
            | [-+]?(?:\.[0-9]+ | [0-9]+\.[0-9]*)
        )?$",
    )
    .expect("the pattern of values that aren't text is valid")
});

/// The value as it stands after `key: `.
pub fn value(text: &str) -> String {
    if text.chars().any(|letter| letter.is_control() && !matches!(letter, '\n' | '\t')) {
        double_quoted(text)
    } else if text.contains('\n') {
        block(text)
    } else if MARKED.is_match(text) || OF_ANOTHER_TYPE.is_match(text) {
        quoted(text)
    } else {
        text.to_owned()
    }
}

fn quoted(text: &str) -> String {
    if text.contains('"') && !text.contains('\'') { format!("'{text}'") } else { double_quoted(text) }
}

fn double_quoted(text: &str) -> String {
    let json = serde_json::Value::from(text).to_string();
    let has_lines = json.encode_utf16().count() >= MULTI_LINE_LENGTH;
    let is_line_end = |rest: &str| rest.starts_with(r"\n") && !rest.starts_with(r#"\n""#);
    let mut out = String::new();
    let mut letters = json.chars();

    loop {
        let rest = letters.as_str();

        if rest.starts_with(r" \n") {
            // A space at the end of a line would be lost.
            letters.next();
            out.push_str(r"\ ");
        } else if rest.starts_with(r"\u") {
            let code: String = letters.by_ref().skip(2).take(4).collect();
            out.push_str(&short_escape(&code));
        } else if has_lines && is_line_end(rest) {
            // YAML takes the first line end for a space.
            out.push('\n');

            while is_line_end(letters.as_str()) {
                letters.nth(1);
                out.push('\n');
            }

            out.push_str(INDENT);

            if letters.as_str().starts_with(' ') {
                out.push('\\');
            }
        } else if let Some(letter) = letters.next() {
            out.push(letter);

            if letter == '\\' {
                out.extend(letters.next());
            }
        } else {
            return out;
        }
    }
}

fn short_escape(code: &str) -> String {
    match code {
        "0000" => r"\0".to_owned(),
        "0007" => r"\a".to_owned(),
        "000b" => r"\v".to_owned(),
        "001b" => r"\e".to_owned(),
        code => match code.strip_prefix("00") {
            Some(short) => format!(r"\x{short}"),
            None => format!(r"\u{code}"),
        },
    }
}

/// Text of several lines, after `|` as it is.
fn block(text: &str) -> String {
    let (body, end) = text.split_at(text.trim_end_matches(['\n', '\t', ' ']).len());

    if end.contains('\n') && !end.ends_with('\n') {
        return double_quoted(text);
    }

    let chomp = match end.find('\n') {
        None => "-",
        Some(first) if !body.is_empty() && first == end.len() - 1 => "",
        Some(_) => "+",
    };

    let end = indented(end.strip_suffix('\n').unwrap_or(end));
    let lead_length = body.len() - body.trim_start_matches(['\n', ' ']).len();
    let (lead, _) = body.split_at(lead_length);
    let (empty_lines, body) = body.split_at(lead.rfind('\n').map_or(0, |last| last + 1));
    let empty_lines = line_ends_indented(empty_lines);
    let header = format!("{}{chomp}", if lead.contains(' ') { "2" } else { "" });

    format!("|{header}\n{INDENT}{empty_lines}{}{end}", line_ends_indented(body))
}

/// Puts the indent after every run of line ends.
fn line_ends_indented(text: &str) -> String {
    let mut out = indented(text);

    if text.ends_with('\n') {
        out.push_str(INDENT);
    }

    out
}

/// The same, but not after line ends that nothing follows.
fn indented(text: &str) -> String {
    let mut out = String::new();
    let mut before = None;

    for letter in text.chars() {
        if before == Some('\n') && letter != '\n' {
            out.push_str(INDENT);
        }

        out.push(letter);
        before = Some(letter);
    }

    out
}

#[cfg(test)]
mod tests {
    use super::value;
    use anyhow::Context as _;
    use std::collections::HashMap;

    /// Texts, and how the npm package `yaml` 2.9.1 writes them under the key `snippet`.
    const WRITTEN: &str = include_str!("yaml.json");

    /// How it wrote long texts when it still folded them, and what it reads there.
    const FOLDED: &str = include_str!("folded.json");

    fn pairs(fixture: &str) -> serde_json::Result<Vec<(String, String)>> {
        serde_json::from_str(fixture)
    }

    fn read(written: &str) -> anyhow::Result<String> {
        let source = format!("snippet: {written}\nstatus: open\n");
        let mut values: HashMap<String, String> = serde_saphyr::from_str(&source)?;
        values.remove("snippet").context(source)
    }

    #[test]
    fn text_is_written_as_the_package_writes_it_and_read_back_the_same() -> anyhow::Result<()> {
        for (text, written) in pairs(WRITTEN)? {
            assert_eq!(value(&text), written, "{text:?}");
            assert_eq!(read(&written)?, text, "{written}");
        }

        Ok(())
    }

    #[test]
    fn text_folded_by_earlier_versions_is_read_as_the_package_reads_it() -> anyhow::Result<()> {
        for (written, text) in pairs(FOLDED)? {
            assert_eq!(read(&written)?, text, "{written}");
        }

        Ok(())
    }
}
