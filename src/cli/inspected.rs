//! Answers printed as Node.js prints an object, which is how the command line has always shown them.

use crate::api::{Message, Status, Thread};

const LINE_WIDTH: usize = 80;

/// More of a list, or of a text, is only counted.
const MOST_ITEMS: usize = 100;

const MOST_LETTERS: usize = 10_000;

pub fn thread(Thread { id, path, lines: (first, last), snippet, status, lost, messages }: &Thread) -> String {
    let status = match status {
        Status::Open => "open",
        Status::Resolved => "resolved",
    };

    broken(
        ["{", "}"],
        0,
        &[
            format!("id: {}", text(id, 2)),
            format!("path: {}", text(path, 2)),
            format!("lines: [ {first}, {last} ]"),
            format!("snippet: {}", text(snippet, 2)),
            format!("status: '{status}'"),
            format!("lost: {lost}"),
            format!("messages: {}", list(messages)),
        ],
    )
}

fn list(messages: &[Message]) -> String {
    let mut items: Vec<_> = messages.iter().take(MOST_ITEMS).map(message).collect();

    match messages.len().saturating_sub(MOST_ITEMS) {
        0 => {}
        1 => items.push("... 1 more item".to_owned()),
        more => items.push(format!("... {more} more items")),
    }

    if items.is_empty() { "[]".to_owned() } else { together(["[", "]"], 2, &items) }
}

fn message(Message { author, at, text: said }: &Message) -> String {
    let fields = [
        format!("author: {}", text(author, 6)),
        format!("at: {}", text(at, 6)),
        format!("text: {}", text(said, 6)),
    ];

    together(["{", "}"], 4, &fields)
}

/// On one line when it is short enough. Node.js counts ten letters more than there are, and each comma twice.
fn together(brackets: [&str; 2], indent: usize, items: &[String]) -> String {
    let [open, close] = brackets;
    let length: usize = items.iter().map(|item| width(item)).sum();
    let is_short = length + 2 * items.len() + indent + open.len() + 10 <= LINE_WIDTH;

    if is_short && !items.iter().any(|item| item.contains('\n')) {
        format!("{open} {} {close}", items.join(", "))
    } else {
        broken(brackets, indent, items)
    }
}

fn broken([open, close]: [&str; 2], indent: usize, items: &[String]) -> String {
    let start = format!("\n{}", " ".repeat(indent));
    format!("{open}{start}  {}{start}{close}", items.join(&format!(",{start}  ")))
}

/// Long text is broken after each of its lines.
fn text(text: &str, indent: usize) -> String {
    let length = width(text);
    let more = length.saturating_sub(MOST_LETTERS);

    if more > 0 {
        let units: Vec<_> = text.encode_utf16().take(MOST_LETTERS).collect();
        let ending = if more > 1 { "s" } else { "" };

        return format!(
            "{}... {more} more character{ending}",
            lines(&String::from_utf16_lossy(&units), indent)
        );
    }

    if length > LINE_WIDTH - indent - 4 { lines(text, indent) } else { quoted(text) }
}

fn lines(text: &str, indent: usize) -> String {
    let lines: Vec<_> = text.split_inclusive('\n').map(quoted).collect();
    lines.join(&format!(" +\n{}", " ".repeat(indent + 2)))
}

fn quoted(text: &str) -> String {
    let quote = match text {
        text if !text.contains('\'') => '\'',
        text if !text.contains('"') => '"',
        text if !text.contains('`') && !text.contains("${") => '`',
        _ => '\'',
    };

    let mut out = String::from(quote);

    for letter in text.chars() {
        match letter {
            '\n' => out.push_str(r"\n"),
            '\t' => out.push_str(r"\t"),
            '\r' => out.push_str(r"\r"),
            '\u{8}' => out.push_str(r"\b"),
            '\u{c}' => out.push_str(r"\f"),
            '\\' => out.push_str(r"\\"),
            '\'' if quote == '\'' => out.push_str(r"\'"),
            letter if letter.is_control() => out.push_str(&format!(r"\x{:02X}", u32::from(letter))),
            letter => out.push(letter),
        }
    }

    out.push(quote);
    out
}

fn width(text: &str) -> usize {
    text.encode_utf16().count()
}

#[cfg(test)]
mod tests {
    use super::thread;
    use crate::api::Thread;

    #[test]
    fn threads_are_printed_as_node_prints_them() -> anyhow::Result<()> {
        let cases: Vec<(Thread, String)> = serde_json::from_str(include_str!("inspected.json"))?;
        assert!(!cases.is_empty());

        for (given, printed) in cases {
            assert_eq!(thread(&given), printed);
        }

        Ok(())
    }
}
