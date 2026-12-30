//! A thread as a markdown file: where it is in frontmatter, then a heading and a text for each message.

use super::yaml;
use crate::api::{Lines, Message, Status, Thread};
use anyhow::{Context as _, Result};
use serde::Deserialize;

#[derive(Deserialize)]
struct Front {
    id: String,
    path: String,
    lines: Lines,
    snippet: String,
    status: Status,
    #[serde(default)]
    lost: bool,
}

pub fn thread_in(name: &str, source: &str) -> Result<Thread> {
    let (front, body) = source
        .strip_prefix("---\n")
        .and_then(|rest| rest.split_once("\n---"))
        .with_context(|| format!("comments/{name} has no frontmatter"))?;

    let Front { id, path, lines, snippet, status, lost } =
        serde_saphyr::from_str(front).with_context(|| format!("comments/{name}"))?;

    Ok(Thread { id, path, lines, snippet, status, lost, messages: messages_in(body) })
}

pub fn file_of(
    Thread { id, path, lines: (first, last), snippet, status, lost, messages }: &Thread,
) -> String {
    let status = match status {
        Status::Open => "open",
        Status::Resolved => "resolved",
    };

    let front = [
        format!("id: {}", yaml::value(id)),
        format!("path: {}", yaml::value(path)),
        format!("lines:\n  - {first}\n  - {last}"),
        format!("snippet: {}", yaml::value(snippet)),
        format!("status: {status}{}", if *lost { "\nlost: true" } else { "" }),
    ];

    let messages: Vec<_> = messages
        .iter()
        .map(|Message { author, at, text }| format!("### {author} · {at}\n\n{text}\n"))
        .collect();

    format!("---\n{}\n---\n\n{}", front.join("\n"), messages.join("\n"))
}

fn messages_in(body: &str) -> Vec<Message> {
    let mut messages: Vec<Message> = Vec::new();

    for line in body.split('\n') {
        if let Some((author, at)) = heading(line) {
            messages.push(Message { author: author.to_owned(), at: at.to_owned(), text: String::new() });
        } else if let Some(Message { text, .. }) = messages.last_mut() {
            text.push_str(line);
            text.push('\n');
        }
    }

    for message in &mut messages {
        message.text = message.text.trim().to_owned();
    }

    messages
}

/// `### author · time`
fn heading(line: &str) -> Option<(&str, &str)> {
    let (author, at) = line.strip_prefix("### ")?.trim_end().rsplit_once(" · ")?;
    let is_heading = !author.is_empty() && !at.is_empty() && !at.contains(char::is_whitespace);
    is_heading.then_some((author, at))
}
