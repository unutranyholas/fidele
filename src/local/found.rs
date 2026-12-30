//! What an agent names on the command line, found in the checkout: a window is only told to show what there is.

use crate::api::{Change, Lines, Run, Thread, ToShow};
use crate::checkout::{Checkout, inside};
use crate::diffs::branch;
use crate::diffs::ranges::{Range, Ranges};
use crate::doc_files::{doc_name, path_of};
use crate::threads::Threads;
use anyhow::{Context as _, Result, ensure};

/// Shorter ones git doesn't take.
const SHORTEST_HASH: usize = 4;

pub struct Found {
    /// With full hashes, and no name for the branch that is checked out.
    pub what: ToShow,
    /// How the agent is told about it.
    pub name: String,
}

pub fn find(checkout: &Checkout, asked: &ToShow) -> Result<Found> {
    match asked {
        ToShow::Code { path, lines } => {
            let path = inside(path)?;

            if let Some(name) = doc_name(&path) {
                return doc(checkout, name, *lines);
            }

            if lines.is_none() && checkout.root().join(&path).is_dir() {
                return folder(checkout, &path);
            }

            let text = checkout.find(&path)?.with_context(|| format!("There is no file {path}"))?;
            let name = place(&path, &text, *lines)?;
            Ok(Found { what: ToShow::Code { path, lines: *lines }, name })
        }
        ToShow::Commits(run) => {
            let run = Run { first: commit(checkout, &run.first)?, last: commit(checkout, &run.last)? };
            let run = in_order(checkout, run)?;
            Ok(Found { name: name_of(checkout, &run)?, what: ToShow::Commits(run) })
        }
        ToShow::Change { path, branch } => change(checkout, &inside(path)?, branch.as_deref()),
        ToShow::Branch { branch } => {
            let name =
                format!("branch {} in the sidebar", branch.as_deref().unwrap_or("that is checked out"));

            Ok(Found { what: ToShow::Branch { branch: chosen(checkout, branch.as_deref())? }, name })
        }
        ToShow::Uncommitted => {
            let files = Ranges::of(checkout.clone()).files(&branch::uncommitted(checkout)?)?;
            ensure!(!files.is_empty(), "Everything is committed");
            Ok(Found { what: ToShow::Uncommitted, name: "what isn't committed".into() })
        }
        ToShow::Tab { tab } => {
            Ok(Found { what: ToShow::Tab { tab: *tab }, name: format!("the {tab:?} tab") })
        }
        ToShow::Folder { path } => folder(checkout, path),
        ToShow::Doc { name, line } => doc(checkout, name, line.map(|line| (line, line))),
        ToShow::Thread { id } => {
            let Thread { path, lines: (from, to), lost, .. } = Threads::look(checkout, id)?;
            ensure!(!lost, "The lines of thread {id} are gone from {path}: `fide move` puts it on others");
            Ok(Found { what: asked.clone(), name: format!("the thread on {path}:{from}-{to}") })
        }
    }
}

/// How a file is named with its lines, which it has to have.
fn place(path: &str, text: &str, lines: Option<Lines>) -> Result<String> {
    let Some((first, last)) = lines else {
        return Ok(path.to_owned());
    };

    let is_there = 1 <= first && first <= last && last <= text.split('\n').count();
    ensure!(is_there, "{path} has no lines {first}-{last}");
    Ok(format!("{path}:{first}-{last}"))
}

fn doc(checkout: &Checkout, name: &str, lines: Option<Lines>) -> Result<Found> {
    let text = checkout.find(&path_of(name))?.with_context(|| format!("There is no doc {name}"))?;
    let line = lines.map(|(from, _)| from);
    let told = place(name, &text, lines)?;
    Ok(Found { what: ToShow::Doc { name: name.to_owned(), line }, name: format!("the doc {told}") })
}

fn folder(checkout: &Checkout, path: &str) -> Result<Found> {
    let path = inside(path)?;

    if path.is_empty() {
        return Ok(Found { what: ToShow::Folder { path }, name: "all files".to_owned() });
    }

    let scope = format!("{path}/");
    let has_files = checkout.files()?.iter().any(|file| file.starts_with(&scope));
    ensure!(has_files, "Fidele has no files to show in {path}");
    Ok(Found { what: ToShow::Folder { path: scope }, name: format!("{path} in the Files tab") })
}

/// As the Branch tab opens it: a file the checked out branch added is code, any other what the branch did to it.
fn change(checkout: &Checkout, path: &str, asked: Option<&str>) -> Result<Found> {
    let branch = chosen(checkout, asked)?;
    let name = asked.unwrap_or("the checked out branch");
    let range = Range { path: Some(path.to_owned()), ..branch::range(checkout, branch.as_deref())? };
    let files = Ranges::of(checkout.clone()).files(&range)?;

    let file = files
        .iter()
        .find(|file| file.path == path)
        .with_context(|| format!("There is no change to {path} in {name}"))?;

    let path = path.to_owned();

    if branch.is_none() && file.change == Change::Added {
        return Ok(Found { name: path.clone(), what: ToShow::Code { path, lines: None } });
    }

    Ok(Found { name: format!("the change to {path} in {name}"), what: ToShow::Change { path, branch } })
}

/// Nothing for the branch that is checked out, as the sidebar's picker has it.
fn chosen(checkout: &Checkout, asked: Option<&str>) -> Result<Option<String>> {
    let Some(name) = asked else {
        return Ok(None);
    };

    ensure!(branch::tip(checkout, asked).is_ok(), "There is no branch {name}");
    Ok((branch::head(checkout)?.name != name).then(|| name.to_owned()))
}

fn commit(checkout: &Checkout, hash: &str) -> Result<String> {
    let is_hash = hash.len() >= SHORTEST_HASH && hash.bytes().all(|letter| letter.is_ascii_hexdigit());
    let found = || checkout.hash(&["rev-parse", "--verify", "--quiet", &format!("{hash}^{{commit}}")]).ok();
    is_hash.then(found).flatten().with_context(|| format!("{hash} is not the hash of one commit here"))
}

fn in_order(checkout: &Checkout, Run { first, last }: Run) -> Result<Run> {
    let leads_to = |from: &str, to: &str| checkout.git(&["merge-base", "--is-ancestor", from, to]).is_ok();

    if leads_to(&first, &last) {
        return Ok(Run { first, last });
    }

    ensure!(leads_to(&last, &first), "Neither {} nor {} leads to the other", short(&first), short(&last));
    Ok(Run { first: last, last: first })
}

fn name_of(checkout: &Checkout, run: &Run) -> Result<String> {
    if run.is_one() {
        let subject = checkout.hash(&["log", "-1", "--format=%s", &run.last])?;
        return Ok(format!("commit {} {subject}", short(&run.last)));
    }

    let count = checkout.hash(&["rev-list", "--count", &run.last, "--not", &format!("{}^@", run.first)])?;
    Ok(format!("{count} commits, {}-{}", short(&run.first), short(&run.last)))
}

pub fn short(hash: &str) -> &str {
    hash.get(..7).unwrap_or(hash)
}

#[cfg(test)]
mod tests {
    use super::{find, short};
    use crate::api::{Message, Run, ToShow};
    use crate::checkout::Checkout;
    use crate::checkout::fixture::{commit, repository, write};
    use crate::threads::Threads;
    use anyhow::Result;

    fn code(path: &str, lines: Option<(usize, usize)>) -> ToShow {
        ToShow::Code { path: path.to_owned(), lines }
    }

    fn commits(first: &str, last: &str) -> ToShow {
        ToShow::Commits(Run { first: first.to_owned(), last: last.to_owned() })
    }

    fn change(path: &str, branch: Option<&str>) -> ToShow {
        ToShow::Change { path: path.to_owned(), branch: branch.map(ToOwned::to_owned) }
    }

    fn branch(name: Option<&str>) -> ToShow {
        ToShow::Branch { branch: name.map(ToOwned::to_owned) }
    }

    fn found(checkout: &Checkout, asked: &ToShow) -> Result<(ToShow, String)> {
        let found = find(checkout, asked)?;
        Ok((found.what, found.name))
    }

    fn refusal(checkout: &Checkout, asked: &ToShow) -> Option<String> {
        find(checkout, asked).err().map(|error| error.to_string())
    }

    #[test]
    fn files_are_found_with_the_lines_they_have() -> Result<()> {
        let (_folder, checkout) = repository()?;
        write(&checkout, "src/a.ts", "a\nb\nc")?;

        assert_eq!(
            found(&checkout, &code("./src/a.ts", Some((2, 3))))?,
            (code("src/a.ts", Some((2, 3))), "src/a.ts:2-3".into())
        );
        assert_eq!(refusal(&checkout, &code("src/b.ts", None)).as_deref(), Some("There is no file src/b.ts"));

        for lines in [(0, 1), (3, 2), (3, 4)] {
            assert!(refusal(&checkout, &code("src/a.ts", Some(lines))).is_some(), "{lines:?}");
        }

        Ok(())
    }

    #[test]
    fn a_path_may_be_a_folder_or_a_doc() -> Result<()> {
        let (_folder, checkout) = repository()?;
        write(&checkout, "src/a.ts", "a")?;
        write(&checkout, ".reading/docs/01-start.md", "# Start\n\nText")?;

        let doc = |line| ToShow::Doc { name: "01-start".into(), line };
        let folder = |path: &str| ToShow::Folder { path: path.to_owned() };

        for (path, what, name) in [
            (".reading/docs/01-start.md", doc(None), "the doc 01-start"),
            ("src", folder("src/"), "src in the Files tab"),
            ("./src/", folder("src/"), "src in the Files tab"),
            (".", folder(""), "all files"),
        ] {
            let expected = (what, name.to_owned());
            assert_eq!(found(&checkout, &code(path, None))?, expected, "{path}");
            // The window looks for what the command line has found.
            assert_eq!(found(&checkout, &expected.0)?, expected, "{path}");
        }

        let start = |lines| code(".reading/docs/01-start.md", Some(lines));
        assert_eq!(found(&checkout, &start((3, 3)))?, (doc(Some(3)), "the doc 01-start:3-3".into()));
        assert_eq!(refusal(&checkout, &start((4, 4))).as_deref(), Some("01-start has no lines 4-4"));

        for (path, problem) in [
            (".reading/docs/02.md", "There is no doc 02"),
            (".reading/docs", "Fidele has no files to show in .reading/docs"),
        ] {
            assert_eq!(refusal(&checkout, &code(path, None)).as_deref(), Some(problem));
        }

        Ok(())
    }

    #[test]
    fn a_thread_is_found_where_its_lines_are_now() -> Result<()> {
        let (_folder, checkout) = repository()?;
        write(&checkout, "a.ts", "a\nb")?;

        let message =
            Message { author: "Ihar".into(), at: "2026-12-28T10:00:00.000Z".into(), text: "why?".into() };

        let id = Threads::of(checkout.clone())?.start("a.ts", (2, 2), message)?.id;
        let asked = ToShow::Thread { id: id.clone() };
        let file = checkout.notes().join(format!("comments/{id}.md"));
        let before = std::fs::read_to_string(&file)?;

        write(&checkout, "a.ts", "new\na\nb")?;
        assert_eq!(found(&checkout, &asked)?, (asked.clone(), "the thread on a.ts:3-3".into()));
        assert_eq!(std::fs::read_to_string(&file)?, before);

        write(&checkout, "a.ts", "a")?;
        let problem = format!("The lines of thread {id} are gone from a.ts: `fide move` puts it on others");
        assert_eq!(refusal(&checkout, &asked), Some(problem));

        for id in ["nope", "../docs/01-start"] {
            let problem = refusal(&checkout, &ToShow::Thread { id: id.into() });
            assert_eq!(problem, Some(format!("There is no thread {id}")));
        }

        Ok(())
    }

    #[test]
    fn uncommitted_changes_are_shown_only_when_there_are_some() -> Result<()> {
        let (_folder, checkout) = repository()?;
        write(&checkout, "a.ts", "a")?;
        commit(&checkout, "a")?;
        let problem = refusal(&checkout, &ToShow::Uncommitted);
        assert_eq!(problem.as_deref(), Some("Everything is committed"));

        write(&checkout, "b.ts", "b")?;
        assert_eq!(found(&checkout, &ToShow::Uncommitted)?.0, ToShow::Uncommitted);
        Ok(())
    }

    #[test]
    fn commits_are_found_by_short_hashes_in_either_order() -> Result<()> {
        let (_folder, checkout) = repository()?;
        let mut hashes = Vec::new();

        for text in ["one", "two", "three"] {
            write(&checkout, "a.ts", text)?;
            hashes.push(commit(&checkout, text)?);
        }

        let [one, two, three] = [&hashes[0], &hashes[1], &hashes[2]];
        let expected = format!("commit {} two", short(two));
        assert_eq!(found(&checkout, &commits(short(two), short(two)))?, (commits(two, two), expected));

        let run = (commits(one, three), format!("3 commits, {}-{}", short(one), short(three)));
        assert_eq!(found(&checkout, &commits(short(one), short(three)))?, run);
        assert_eq!(found(&checkout, &commits(short(three), short(one)))?, run);

        let blob = checkout.hash(&["rev-parse", "HEAD:a.ts"])?;

        for wrong in ["0123456", "HEAD", "--all", "", &blob] {
            let refused = format!("{wrong} is not the hash of one commit here");
            assert_eq!(refusal(&checkout, &commits(wrong, wrong)), Some(refused));
        }

        Ok(())
    }

    #[test]
    fn branches_are_found_with_what_they_changed() -> Result<()> {
        let (_folder, checkout) = repository()?;
        write(&checkout, "a.ts", "a")?;
        write(&checkout, "same.ts", "a")?;
        let start = commit(&checkout, "start")?;
        checkout.git(&["update-ref", "refs/remotes/origin/HEAD", &start])?;
        checkout.git(&["checkout", "-qb", "other"])?;
        write(&checkout, "a.ts", "b")?;
        write(&checkout, "new.ts", "new")?;
        commit(&checkout, "other")?;

        let on_other = (change("a.ts", None), "the change to a.ts in other".into());
        assert_eq!(found(&checkout, &change("a.ts", Some("other")))?, on_other);
        assert_eq!(found(&checkout, &change("new.ts", Some("other")))?.0, code("new.ts", None));
        assert_eq!(found(&checkout, &branch(Some("other")))?.0, branch(None));

        checkout.git(&["checkout", "-qb", "mine", &start])?;
        let asked = change("new.ts", Some("other"));
        assert_eq!(found(&checkout, &asked)?.0, asked);
        let asked = branch(Some("other"));
        assert_eq!(found(&checkout, &asked)?, (asked, "branch other in the sidebar".into()));

        assert_eq!(
            refusal(&checkout, &change("same.ts", Some("other"))).as_deref(),
            Some("There is no change to same.ts in other")
        );
        assert_eq!(refusal(&checkout, &branch(Some("nope"))).as_deref(), Some("There is no branch nope"));
        assert_eq!(refusal(&checkout, &branch(Some("--all"))).as_deref(), Some("There is no branch --all"));
        Ok(())
    }
}
