//! What can be asked on the command line, and how it is told about.

use crate::api::{Lines, Run, Status, ToShow};
use crate::screen::Tab;
use anyhow::{Context as _, Error, Result, anyhow, bail, ensure};
use std::path::Path;

#[derive(Debug, PartialEq, Eq)]
pub enum Command {
    /// A folder of the repository to open.
    Open(String),
    Show(ToShow),
    Comments {
        all: bool,
        wait: bool,
    },
    Reply {
        id: String,
        text: String,
    },
    SetStatus {
        id: String,
        status: Status,
    },
    Move {
        id: String,
        path: String,
        lines: Lines,
    },
    Docs,
    /// Of the diagrams in this doc.
    Pictures(String),
}

#[derive(Debug)]
pub enum Asked {
    Run(Command),
    Help(Option<&'static Usage>),
    Version,
}

/// A command that can't be run, with what would be right.
#[derive(Debug)]
pub struct Misuse {
    pub usage: Option<&'static Usage>,
    pub problem: Error,
}

#[derive(Debug)]
pub struct Usage {
    name: &'static str,
    about: &'static str,
    /// Names with what is told about them; the text of a reply takes all that is left.
    arguments: &'static [(&'static str, &'static str)],
    /// How many of them can't be left out.
    needed: usize,
    flags: &'static [Flag],
}

#[derive(Debug)]
pub struct Flag {
    name: &'static str,
    /// What has to stand after it, if anything.
    value: Option<&'static str>,
    about: &'static str,
}

const ID: (&str, &str) = ("id", "The thread, as `comments` names it");

const PLACE: (&str, &str) = ("place", "src/page.ts, src/page.ts:10 or src/page.ts:10-20");

const TEXT: &str = "text...";

const COMMIT: &str = "--commit";

const BRANCH: &str = "--branch";

const UNCOMMITTED: &str = "--uncommitted";

const TAB: &str = "--tab";

const THREAD: &str = "--thread";

const PICTURES: &str = "--pictures";

const USAGES: [Usage; 8] = [
    Usage {
        name: "open",
        about: "Open Fidele on a repository",
        arguments: &[("folder", "In the repository; the current one when left out")],
        needed: 0,
        flags: &[],
    },
    Usage {
        name: "show",
        about: "Show code, a doc, changes or anything else in Fidele, which opens if it is closed",
        arguments: &[(
            "place",
            "src/page.ts, src/page.ts:10-20, a folder, or a doc as .reading/docs/page.md:10",
        )],
        needed: 0,
        flags: &[
            Flag { name: COMMIT, value: Some("hash"), about: "A commit, or a run of them as oldest-newest" },
            Flag {
                name: BRANCH,
                value: Some("name"),
                about: "A branch's changes in the sidebar, or with a path what it did to the file",
            },
            Flag { name: UNCOMMITTED, value: None, about: "What isn't committed yet" },
            Flag { name: THREAD, value: Some("id"), about: "A thread of comments, beside its lines" },
            Flag {
                name: TAB,
                value: Some("name"),
                about: "A tab of the sidebar: files, changes, commits or docs",
            },
        ],
    },
    Usage {
        name: "comments",
        about: "List open threads of comments",
        arguments: &[],
        needed: 0,
        flags: &[
            Flag { name: "--all", value: None, about: "Resolved threads too" },
            Flag {
                name: "--wait",
                value: None,
                about: "Wait until a thread has no answer from the agent, and print such threads",
            },
        ],
    },
    Usage {
        name: "reply",
        about: "Answer a thread as the agent",
        arguments: &[ID, (TEXT, "")],
        needed: 2,
        flags: &[],
    },
    Usage { name: "resolve", about: "Close a thread", arguments: &[ID], needed: 1, flags: &[] },
    Usage { name: "reopen", about: "Open a resolved thread again", arguments: &[ID], needed: 1, flags: &[] },
    Usage {
        name: "move",
        about: "Put a thread on other lines",
        arguments: &[ID, PLACE],
        needed: 2,
        flags: &[],
    },
    Usage {
        name: "docs",
        about: "List links of docs whose file or text is gone, and diagrams that can't be drawn",
        arguments: &[],
        needed: 0,
        flags: &[Flag {
            name: PICTURES,
            value: Some("doc"),
            about: "Draw the diagrams of this doc as Fidele shows them, and print where the pictures are",
        }],
    },
];

const EVERYWHERE: [(&str, &str); 2] =
    [("--help, -h", "Show help information"), ("--version, -v", "Show version information")];

pub fn parse(args: &[String]) -> Result<Asked, Misuse> {
    // An answer may start with a dash, like a list: nothing in it is taken for a flag.
    let (words, plain) = match args {
        [name, id, text @ ..] if name == "reply" && !text.is_empty() => {
            (vec![name, id], text.strip_prefix(&["--".to_owned()]).unwrap_or(text))
        }
        _ => {
            let end = args.iter().position(|arg| arg == "--").unwrap_or(args.len());
            (args[..end].iter().collect(), args.get(end + 1..).unwrap_or_default())
        }
    };

    let mut split = split(words);
    split.words.extend(plain.iter().map(String::as_str));
    let is_asked = |names: [&str; 2]| split.flags.iter().any(|(flag, _)| names.contains(flag));
    let name = split.words.first().copied();
    let usage = name.and_then(|name| USAGES.iter().find(|usage| usage.name == name));

    if is_asked(["--help", "-h"]) || (name.is_none() && split.flags.is_empty()) {
        return Ok(Asked::Help(usage));
    }

    if is_asked(["--version", "-v"]) {
        return Ok(Asked::Version);
    }

    let misused = |problem: Error| Misuse { usage, problem };

    let Some(usage) = usage else {
        let flags: Vec<_> = split.flags.iter().map(|(flag, _)| *flag).collect();

        return Err(misused(match name {
            Some(name) => anyhow!("Unknown subcommand \"{name}\" for \"fide\""),
            None => anyhow!("Unrecognized flag: {} in command fide", flags.join(" ")),
        }));
    };

    for (flag, value) in &split.flags {
        let Some(known) = usage.flags.iter().find(|known| known.name == *flag) else {
            return Err(misused(anyhow!("Unrecognized flag: {flag} in command fide {}", usage.name)));
        };

        if let (Some(kind), None) = (known.value, value) {
            return Err(misused(anyhow!("Missing value for flag: {flag} <{kind}>")));
        }
    }

    command(usage, &split.words[1..], &split.flags).map(Asked::Run).map_err(misused)
}

/// A flag with its value, if it was given one.
type Given<'a> = (&'a str, Option<&'a str>);

#[derive(Default)]
struct Split<'a> {
    words: Vec<&'a str>,
    flags: Vec<Given<'a>>,
}

fn split(args: Vec<&String>) -> Split<'_> {
    let takes_value = |name: &str| {
        USAGES.iter().flat_map(|usage| usage.flags).any(|flag| flag.name == name && flag.value.is_some())
    };

    let mut split = Split::default();
    let mut args = args.into_iter().map(String::as_str);

    while let Some(arg) = args.next() {
        if !arg.starts_with('-') || arg == "-" {
            split.words.push(arg);
        } else if takes_value(arg) {
            split.flags.push((arg, args.next()));
        } else {
            match arg.split_once('=') {
                Some((name, value)) if takes_value(name) => split.flags.push((name, Some(value))),
                _ => split.flags.push((arg, None)),
            }
        }
    }

    split
}

fn command(usage: &Usage, words: &[&str], flags: &[Given<'_>]) -> Result<Command> {
    if let Some((missing, _)) = usage.arguments[..usage.needed].get(words.len()) {
        bail!("Missing required argument: {}", missing.trim_end_matches("..."));
    }

    let takes_text = usage.arguments.last().is_some_and(|(name, _)| *name == TEXT);

    if let Some(extra) = words.get(usage.arguments.len()).filter(|_| !takes_text) {
        bail!("Unexpected positional argument: \"{extra}\"");
    }

    let given = |name: &str| flags.iter().find(|(flag, _)| *flag == name);

    let value = |name: &str| {
        let (_, value) = given(name)?;
        *value
    };

    Ok(match (usage.name, words) {
        ("open", folder) => Command::Open(folder.first().copied().unwrap_or(".").to_owned()),
        ("show", place) if [UNCOMMITTED, TAB, THREAD].iter().any(|flag| given(flag).is_some()) => {
            let is_alone = place.is_empty() && flags.len() == 1;
            ensure!(is_alone, "{UNCOMMITTED}, {TAB} and {THREAD} are each shown by themselves");

            Command::Show(match (value(TAB), value(THREAD)) {
                (Some(name), _) => tab(name)?,
                (None, Some(id)) => ToShow::Thread { id: id.to_owned() },
                (None, None) => ToShow::Uncommitted,
            })
        }
        ("show", place) => Command::Show(to_show(place.first().copied(), value(COMMIT), value(BRANCH))?),
        ("docs", _) => match given(PICTURES) {
            Some((_, doc)) => {
                let doc = doc.and_then(|doc| Path::new(doc).file_name()?.to_str());

                let doc = doc
                    .with_context(|| format!("Invalid value for flag {PICTURES}. Expected: a doc's name"))?;

                Command::Pictures(doc.strip_suffix(".md").unwrap_or(doc).to_owned())
            }
            None => Command::Docs,
        },
        ("reply", [id, text @ ..]) => Command::Reply { id: (*id).to_owned(), text: text.join(" ") },
        ("resolve", [id]) => Command::SetStatus { id: (*id).to_owned(), status: Status::Resolved },
        ("reopen", [id]) => Command::SetStatus { id: (*id).to_owned(), status: Status::Open },
        ("move", [id, place]) => {
            let found = place_in(place).and_then(|(path, lines)| Some((path, lines?)));
            let (path, lines) = found.with_context(|| wrong_place(place, "a path with lines"))?;
            Command::Move { id: (*id).to_owned(), path, lines }
        }
        _ => Command::Comments { all: given("--all").is_some(), wait: given("--wait").is_some() },
    })
}

fn to_show(place: Option<&str>, commit: Option<&str>, branch: Option<&str>) -> Result<ToShow> {
    match (commit, branch, place) {
        (None, None, None) => bail!("Missing required argument: place"),
        (Some(hashes), None, None) => {
            let (first, last) = hashes.split_once('-').unwrap_or((hashes, hashes));
            Ok(ToShow::Commits(Run { first: first.to_owned(), last: last.to_owned() }))
        }
        (None, Some(name), None) => Ok(ToShow::Branch { branch: Some(name.to_owned()) }),
        (None, Some(name), Some(place)) => match place_in(place) {
            Some((path, None)) => Ok(ToShow::Change { path, branch: Some(name.to_owned()) }),
            _ => bail!(wrong_place(place, "a path without lines, for the whole change is shown")),
        },
        (None, None, Some(place)) => {
            let expected = || wrong_place(place, "a path, with lines or without");
            let (path, lines) = place_in(place).with_context(expected)?;
            Ok(ToShow::Code { path, lines })
        }
        (Some(_), ..) => bail!("A commit is shown by itself, without a place or a branch"),
    }
}

fn tab(name: &str) -> Result<ToShow> {
    let tab = match name.to_lowercase().as_str() {
        "files" => Tab::Files,
        "changes" => Tab::Changes,
        "commits" => Tab::Commits,
        "docs" => Tab::Docs,
        _ => bail!("Invalid value for flag {TAB}: \"{name}\". Expected: files, changes, commits or docs"),
    };

    Ok(ToShow::Tab { tab })
}

fn wrong_place(place: &str, expected: &str) -> String {
    format!("Invalid value for argument <place>: \"{place}\". Expected: {expected}")
}

/// `path`, `path:line` or `path:from-to`.
fn place_in(place: &str) -> Option<(String, Option<Lines>)> {
    let number = |text: &str| {
        let is_number = text.bytes().all(|digit| digit.is_ascii_digit());
        text.parse::<usize>().ok().filter(|_| is_number)
    };

    let (path, lines) = match place.split_once(':') {
        None => (place, None),
        Some((path, lines)) => {
            let (from, to) = lines.split_once('-').unwrap_or((lines, lines));
            (path, Some((number(from)?, number(to)?)))
        }
    };

    (!path.is_empty()).then(|| (path.to_owned(), lines))
}

/// Laid out as the command line written in TypeScript does it.
pub fn help(usage: Option<&Usage>) -> String {
    let mut parts = Vec::new();

    if let Some(Usage { name, about, arguments, needed, flags }) = usage {
        let asked = arguments.iter().enumerate().map(|(index, (name, _))| {
            if index < *needed { format!(" <{name}>") } else { format!(" [<{name}>]") }
        });

        let asked: Vec<_> = asked.collect();

        let typed: Vec<_> =
            arguments.iter().map(|(name, about)| (format!("{name} string"), *about)).collect();

        let flags: Vec<_> = flags
            .iter()
            .map(|Flag { name, value, about }| {
                (value.map_or((*name).to_owned(), |value| format!("{name} <{value}>")), *about)
            })
            .collect();

        parts.push(format!("DESCRIPTION\n  {about}"));
        parts.push(format!("USAGE\n  fide {name} [flags]{}", asked.concat()));
        parts.push(table("ARGUMENTS", &typed));
        parts.push(table("FLAGS", &flags));
    } else {
        parts.push("USAGE\n  fide <subcommand> [flags]".to_owned());
    }

    parts.push(table("GLOBAL FLAGS", &EVERYWHERE));

    if usage.is_none() {
        parts.push(table("SUBCOMMANDS", &USAGES.each_ref().map(|usage| (usage.name, usage.about))));
    }

    parts.retain(|part| !part.is_empty());
    parts.join("\n\n")
}

/// Nothing when there are no rows.
fn table(title: &str, rows: &[(impl AsRef<str>, &str)]) -> String {
    let Some(width) = rows.iter().map(|(name, _)| name.as_ref().len()).max() else {
        return String::new();
    };

    let rows: Vec<_> =
        rows.iter().map(|(name, about)| format!("  {:width$}    {about}", name.as_ref())).collect();

    format!("{title}\n{}", rows.join("\n"))
}

#[cfg(test)]
mod tests {
    use super::{Asked, Command, Misuse, parse};
    use crate::api::{Run, Status, ToShow};
    use crate::screen::Tab;

    fn asked(line: &str) -> Result<Asked, Misuse> {
        let args: Vec<_> = line.split(' ').map(ToOwned::to_owned).collect();
        parse(&args)
    }

    fn command(line: &str) -> Option<Command> {
        match asked(line) {
            Ok(Asked::Run(command)) => Some(command),
            Ok(Asked::Help(_) | Asked::Version) | Err(_) => None,
        }
    }

    #[test]
    fn places_are_a_path_a_line_or_lines() {
        let show = |lines| Some(Command::Show(ToShow::Code { path: "a.ts".into(), lines }));
        assert_eq!(command("show a.ts"), show(None));
        assert_eq!(command("show a.ts:3"), show(Some((3, 3))));
        assert_eq!(command("show a.ts:3-5"), show(Some((3, 5))));

        for wrong in ["show a.ts:", "show a.ts:x", "show a.ts:3-", "show a.ts:+3", "show :3", "move t a.ts"] {
            assert_eq!(command(wrong), None, "{wrong}");
        }
    }

    #[test]
    fn commits_and_branches_are_shown_by_flags_that_take_what_stands_after_them() {
        let commits = |first: &str, last: &str| {
            Some(Command::Show(ToShow::Commits(Run { first: first.into(), last: last.into() })))
        };

        assert_eq!(command("show --commit abcd"), commits("abcd", "abcd"));
        assert_eq!(command("show --commit=abcd-ef01"), commits("abcd", "ef01"));

        let branch = || Some("team/x-1".to_owned());
        assert_eq!(
            command("show --branch team/x-1"),
            Some(Command::Show(ToShow::Branch { branch: branch() }))
        );
        let change = Some(Command::Show(ToShow::Change { path: "a.ts".into(), branch: branch() }));
        assert_eq!(command("show --branch team/x-1 a.ts"), change);
        assert_eq!(command("show a.ts --branch=team/x-1"), change);

        for wrong in [
            "show",
            "show --commit",
            "show --commit ab a.ts",
            "show --commit ab --branch b",
            "show --branch b a.ts:3",
        ] {
            assert_eq!(command(wrong), None, "{wrong}");
        }
    }

    #[test]
    fn a_tab_a_thread_and_uncommitted_changes_are_shown_by_themselves() {
        let thread = ToShow::Thread { id: "t-1".into() };
        assert_eq!(command("show --thread t-1"), Some(Command::Show(thread)));
        assert_eq!(command("show --uncommitted"), Some(Command::Show(ToShow::Uncommitted)));
        assert_eq!(command("show --tab docs"), Some(Command::Show(ToShow::Tab { tab: Tab::Docs })));
        assert_eq!(command("show --tab=Files"), Some(Command::Show(ToShow::Tab { tab: Tab::Files })));

        for wrong in [
            "show --tab",
            "show --thread",
            "show --thread t-1 a.ts",
            "show --tab trees",
            "show --tab docs a.ts",
            "show --uncommitted a.ts",
            "show --uncommitted --tab docs",
            "show --uncommitted --branch b",
        ] {
            assert_eq!(command(wrong), None, "{wrong}");
        }
    }

    #[test]
    fn a_doc_is_named_with_its_ending_and_folder_or_without() {
        let pictures = Some(Command::Pictures("01-one".into()));
        assert_eq!(command("docs --pictures 01-one"), pictures);
        assert_eq!(command("docs --pictures=.reading/docs/01-one.md"), pictures);
        assert_eq!(command("docs"), Some(Command::Docs));
        assert_eq!(command("docs --pictures"), None);
    }

    #[test]
    fn an_answer_may_look_like_flags() {
        let reply = |text: &str| Some(Command::Reply { id: "t".into(), text: text.into() });
        assert_eq!(command("reply t - one --help"), reply("- one --help"));
        assert_eq!(command("reply t -- --all"), reply("--all"));
        assert_eq!(
            command("resolve t"),
            Some(Command::SetStatus { id: "t".into(), status: Status::Resolved })
        );
    }

    #[test]
    fn what_is_wrong_is_told() {
        let problem = |line| asked(line).err().map(|misuse| misuse.problem.to_string());
        assert_eq!(problem("nope").as_deref(), Some("Unknown subcommand \"nope\" for \"fide\""));
        assert_eq!(problem("reply t").as_deref(), Some("Missing required argument: text"));
        assert_eq!(problem("resolve a b").as_deref(), Some("Unexpected positional argument: \"b\""));
        assert_eq!(
            problem("comments --nope").as_deref(),
            Some("Unrecognized flag: --nope in command fide comments")
        );
    }
}
