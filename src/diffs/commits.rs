//! A branch's commits, and runs of them.

use super::branch;
use super::cache::Cache;
use super::changed::{CONTEXT, changed_files};
use super::ranges::{PATCH, Range};
use crate::api::{CommitEntry, CommitView, Progress, Run};
use crate::checkout::Checkout;
use crate::reading::prints::{Known, LinePrints, progress_of};
use anyhow::{Context as _, Result, bail};
use rayon::prelude::*;
use std::collections::HashMap;
use std::sync::{Arc, Mutex};

/// Commits listed when there are none of the branch's own to tell from the others, or no `origin/HEAD` to tell them by.
const LAST: usize = 50;

/// Runs whose commits are kept: every request about an open window names its run.
const RUNS: usize = 50;

/// Between the fields of a commit in git's answers; a zero byte stands between commits.
const FIELD: char = '\u{1f}';

pub struct Commits {
    checkout: Checkout,
    /// By hash, for a commit never changes.
    counted: Mutex<Counts>,
    runs: Cache<Run, Arc<Loaded>>,
}

/// Those of what is checked out, and of the other branch listed last.
#[derive(Default)]
struct Counts {
    own: HashMap<String, Arc<Counted>>,
    other: HashMap<String, Arc<Counted>>,
}

struct Counted {
    hash: String,
    subject: String,
    date: String,
    changed: Vec<LinePrints>,
}

struct Loaded {
    commits: Vec<CommitView>,
    range: Range,
}

impl Commits {
    pub fn of(checkout: Checkout) -> Self {
        Self { checkout, counted: Mutex::default(), runs: Cache::of(RUNS) }
    }

    /// A branch's own commits, or those of what is checked out, newest first; the last ones of all for the branch that others leave, once it has none of its own, with how much of each was read.
    pub fn list(&self, branch: Option<&str>, known: &Known) -> Result<Vec<CommitEntry>> {
        let commits = self.counted(branch)?;

        Ok(commits
            .iter()
            .map(|commit| {
                let Progress { seen, total } = progress_of(commit.changed.iter().map(Vec::as_slice), known);

                CommitEntry {
                    hash: commit.hash.clone(),
                    subject: commit.subject.clone(),
                    date: commit.date.clone(),
                    seen,
                    total,
                }
            })
            .collect())
    }

    /// The commits of a run, newest first.
    pub fn view(&self, run: &Run) -> Result<Vec<CommitView>> {
        Ok(self.loaded(run)?.commits.clone())
    }

    /// From the parent of the first commit to the last one; a run can name commits from outside the branch.
    pub fn range(&self, run: &Run) -> Result<Range> {
        Ok(self.loaded(run)?.range.clone())
    }

    /// The commits made here since `from` was the last one (git's empty tree stands for none). None when HEAD moved in another way: a checkout, a pull or a reset.
    pub fn made_since(&self, from: &str) -> Result<Option<Run>> {
        let moves = self.checkout.git(&["log", "--walk-reflogs", "--format=%H%x1f%gs", "HEAD"])?;
        let moves = moves.lines().filter_map(|line| line.split_once(FIELD));
        let mut since = moves.take_while(|(hash, _)| *hash != from).peekable();

        if since.peek().is_none() || !since.all(|(_, how)| how.starts_with("commit")) {
            return Ok(None);
        }

        let before = format!("^{from}");
        let mut args = vec!["rev-list", "--first-parent", "HEAD"];

        if from != self.checkout.nothing()? {
            args.push(&before);
        }

        let hashes = self.checkout.git(&args)?;
        let ends = hashes.lines().next().zip(hashes.lines().last());
        Ok(ends.map(|(last, first)| Run { first: first.to_owned(), last: last.to_owned() }))
    }

    fn counted(&self, branch: Option<&str>) -> Result<Vec<Arc<Counted>>> {
        let tip = branch::tip(&self.checkout, branch)?;
        let revision = |name: &str| self.checkout.hash(&["rev-parse", "--verify", "--quiet", name]);

        // A repository without a commit.
        if revision(&tip).is_err() {
            return Ok(Vec::new());
        }

        let own = match revision("origin/HEAD") {
            Ok(base) => self.checkout.git(&["rev-list", &format!("{base}..{tip}")]).map(Some)?,
            Err(_) => None,
        };

        let hashes = match own {
            Some(own) if !own.is_empty() || !branch::is_main(&self.checkout, branch) => own,
            Some(_) | None => self.checkout.git(&["rev-list", &format!("--max-count={LAST}"), &tip])?,
        };

        let mut all = {
            let Counts { own, other } = &*self.counted.lock().unwrap();
            let mut all = own.clone();
            all.extend(other.clone());
            all
        };

        let missing: Vec<_> = hashes.lines().filter(|hash| !all.contains_key(*hash)).collect();

        if !missing.is_empty() {
            all.extend(self.count(&missing)?.into_iter().map(|each| (each.hash.clone(), Arc::new(each))));
        }

        let listed: Vec<_> = hashes.lines().filter_map(|hash| all.get(hash).cloned()).collect();
        let kept = listed.iter().map(|each| (each.hash.clone(), each.clone())).collect();
        let mut counted = self.counted.lock().unwrap();

        match branch {
            None => counted.own = kept,
            Some(_) => counted.other = kept,
        }

        Ok(listed)
    }

    fn count(&self, hashes: &[&str]) -> Result<Vec<Counted>> {
        let context = format!("--unified={CONTEXT}");
        let format = ["--format=%x00%H%x1f%aI%x1f%s"];
        let args = [&["log", "--no-walk=unsorted", &context], &PATCH[..], &format, hashes].concat();
        let answer = self.checkout.git(&args)?;
        let commits: Vec<_> = answer.split('\0').skip(1).collect();

        Ok(commits.into_par_iter().map(counted_in).collect())
    }

    fn loaded(&self, run: &Run) -> Result<Arc<Loaded>> {
        self.runs.get(run, || self.load(run).map(Arc::new))
    }

    fn load(&self, Run { first, last }: &Run) -> Result<Loaded> {
        let answer = self.checkout.git(&[
            "log",
            "--format=%H%x1f%P%x1f%an%x1f%aI%x1f%s%x1f%b%x00",
            valid(last)?,
            "--not",
            &format!("{}^@", valid(first)?),
            "--",
        ])?;

        let commits: Vec<_> = answer.split_terminator('\0').filter_map(commit_in).collect();
        let named = |hash: &str| commits.iter().find(|(commit, _)| commit.hash.starts_with(hash));

        let (Some((oldest, parents)), Some((newest, _))) = (named(first), named(last)) else {
            bail!("{last} doesn't come after {first}");
        };

        // A merge by itself has nothing of its own to show: what it brought is in the commits it joined.
        let is_merge = oldest.hash == newest.hash && parents.len() > 1;

        let from = match parents.first() {
            _ if is_merge => oldest.hash.clone(),
            Some(parent) => parent.clone(),
            None => self.checkout.nothing()?,
        };

        let range = Range { from, to: Some(newest.hash.clone()), path: None };
        Ok(Loaded { range, commits: commits.into_iter().map(|(commit, _)| commit).collect() })
    }
}

/// With the hashes of its parents.
fn commit_in(entry: &str) -> Option<(CommitView, Vec<String>)> {
    let mut fields = entry.trim_start().splitn(6, FIELD).map(ToOwned::to_owned);
    let hash = fields.next()?;
    let parents = fields.next()?.split_whitespace().map(ToOwned::to_owned).collect();
    let (author, date, subject) = (fields.next()?, fields.next()?, fields.next()?);
    let body = fields.next()?.trim().to_owned();

    Some((CommitView { hash, subject, body, author, date }, parents))
}

fn counted_in(entry: &str) -> Counted {
    let (about, patch) = entry.split_once('\n').unwrap_or((entry, ""));
    let mut fields = about.splitn(3, FIELD).map(ToOwned::to_owned);
    let mut field = || fields.next().unwrap_or_default();

    Counted {
        hash: field(),
        date: field(),
        subject: field(),
        changed: changed_files(patch).into_iter().flat_map(|file| file.changed).collect(),
    }
}

/// What isn't a hash could be read by git as an option.
fn valid(hash: &str) -> Result<&str> {
    let is_hash =
        (7..=40).contains(&hash.len()) && hash.bytes().all(|byte| matches!(byte, b'0'..=b'9' | b'a'..=b'f'));

    is_hash.then_some(hash).with_context(|| format!("{hash} is not a commit hash"))
}

#[cfg(test)]
mod tests {
    use crate::api::{DiffLines, Progress, Run, VersionLines};
    use crate::checkout::Checkout;
    use crate::checkout::fixture::{commit, commit_with, repository, write};
    use crate::diffs::branch::base;
    use crate::diffs::fixture::{Code, lines, text};
    use crate::diffs::ranges::Range;
    use anyhow::Result;
    use std::collections::HashMap;

    const BEFORE: &str = "one\ntwo\nthree\n\nfour\nfive\nsix\n";
    const AFTER: &str = "one\ntwo\nthree\n\nFOUR\nfour and a half\nfive\nsix\n";

    fn save(checkout: &Checkout, message: &str, text: &str) -> Result<String> {
        write(checkout, "a.ts", text)?;
        commit(checkout, message)
    }

    /// Subjects with read and all changed lines.
    fn list(code: &Code, branch: Option<&str>) -> Result<Vec<(String, usize, usize)>> {
        let commits = code.commits.list(branch, &*code.marks.known()?)?;
        Ok(commits.into_iter().map(|commit| (commit.subject, commit.seen, commit.total)).collect())
    }

    fn texts(code: &Code, range: &Range, path: &str) -> Result<(String, String)> {
        let texts = code.ranges.file(range, path)?;
        Ok((texts.before, texts.after))
    }

    fn shown(version: &str, after: &[usize], before: &[usize]) -> VersionLines {
        let lines = DiffLines { after: after.to_vec(), before: before.to_vec() };
        VersionLines { version: version.to_owned(), files: HashMap::from([("a.ts".to_owned(), lines)]) }
    }

    #[test]
    fn tells_the_commits_made_since_one_but_not_what_a_checkout_brought() -> Result<()> {
        let (_folder, checkout) = repository()?;
        let code = Code::of(&checkout);
        let since = |from: &str| code.commits.made_since(from);
        let run = |first: &str, last: &str| Some(Run { first: first.to_owned(), last: last.to_owned() });

        let one = save(&checkout, "one", "1\n")?;
        assert_eq!(since(&checkout.nothing()?)?, run(&one, &one));
        assert_eq!(since(&one)?, None);
        let two = save(&checkout, "two", "2\n")?;
        let three = save(&checkout, "three", "3\n")?;
        assert_eq!(since(&one)?, run(&two, &three));

        write(&checkout, "a.ts", "4\n")?;
        let amended = commit_with(&checkout, "three again", &["--amend"])?;
        assert_eq!(since(&three)?, run(&amended, &amended));

        checkout.git(&["checkout", "-q", "--detach", &one])?;
        assert_eq!(since(&amended)?, None);
        checkout.git(&["checkout", "-q", &amended])?;
        assert_eq!(since(&one)?, None);
        Ok(())
    }

    #[test]
    fn the_branch_that_others_leave_lists_its_last_commits_once_it_has_none_of_its_own() -> Result<()> {
        let (_folder, checkout) = repository()?;
        let code = Code::of(&checkout);
        let subjects = |branch| Ok::<_, anyhow::Error>(list(&code, branch)?.into_iter().map(|each| each.0));
        save(&checkout, "one", "1\n")?;
        checkout.git(&["branch", "-M", "main"])?;
        checkout.git(&["update-ref", "refs/remotes/origin/main", "main"])?;
        checkout.git(&["symbolic-ref", "refs/remotes/origin/HEAD", "refs/remotes/origin/main"])?;
        checkout.git(&["branch", "other"])?;
        assert!(subjects(None)?.eq(["one"]));
        assert!(subjects(Some("other"))?.eq([""; 0]));
        assert_eq!(base(&checkout, None), None);
        assert_eq!(base(&checkout, Some("other")).as_deref(), Some("main"));

        save(&checkout, "two", "2\n")?;
        assert!(subjects(None)?.eq(["two"]));
        checkout.git(&["switch", "-q", "other"])?;
        assert_eq!(base(&checkout, None).as_deref(), Some("main"));
        assert!(subjects(Some("main"))?.eq(["two"]));
        Ok(())
    }

    #[test]
    fn a_repository_without_a_commit_has_none_to_list() -> Result<()> {
        let (_folder, checkout) = repository()?;
        assert!(list(&Code::of(&checkout), None)?.is_empty());
        Ok(())
    }

    #[test]
    fn a_diff_read_on_screen_counts_for_the_commit_and_for_the_file_and_survives_a_reworded_commit()
    -> Result<()> {
        let (_folder, checkout) = repository()?;
        let code = Code::of(&checkout);
        save(&checkout, "start", BEFORE)?;
        let range = code.range(&save(&checkout, "change", AFTER)?)?;
        assert_eq!(list(&code, None)?[0], ("change".to_owned(), 0, 3));

        let version = code.ranges.diff(&range)?.version;
        let (after, before) = ([2, 3, 4, 5, 6, 7], [2, 3, 4, 5, 6]);
        assert!(!code.mark(&range, &shown("another", &after, &before))?);
        let shown = shown(&version, &after, &before);
        assert!(code.mark(&range, &shown)?);
        assert!(!code.mark(&range, &shown)?);
        assert_eq!(code.ranges.lines(&range, &*code.marks.known()?)?, shown);
        assert_eq!(code.file_progress("a.ts")?, Progress { seen: 5, total: 7 });

        commit_with(&checkout, "reworded", &["--amend"])?;
        assert_eq!(list(&code, None)?, [("reworded".to_owned(), 3, 3), ("start".to_owned(), 0, 6)]);
        Ok(())
    }

    #[test]
    fn reading_the_file_reads_what_the_commit_added_not_what_it_deleted() -> Result<()> {
        let (_folder, checkout) = repository()?;
        let code = Code::of(&checkout);
        save(&checkout, "start", BEFORE)?;
        code.read("a.ts", &[1, 2, 3, 4, 5, 6, 7])?;
        save(&checkout, "change", AFTER)?;
        assert_eq!(list(&code, None)?[0], ("change".to_owned(), 0, 3));
        code.read("a.ts", &[1, 2, 3, 4, 5, 6, 7, 8])?;
        assert_eq!(list(&code, None)?[0], ("change".to_owned(), 2, 3));
        Ok(())
    }

    #[test]
    fn code_around_a_change_shown_on_request_is_read_too() -> Result<()> {
        let (_folder, checkout) = repository()?;
        let code = Code::of(&checkout);
        let mut far = lines(40);
        save(&checkout, "start", &text(&far))?;
        "changed".clone_into(&mut far[0]);
        let range = code.range(&save(&checkout, "change", &text(&far))?)?;
        let version = code.ranges.diff(&range)?.version;

        code.mark(&range, &shown(&version, &[30, 31, 32], &[]))?;
        assert_eq!(code.seen("a.ts")?, [30, 31, 32]);
        assert_eq!(code.ranges.lines(&range, &*code.marks.known()?)?.files["a.ts"].after, [30, 31, 32]);
        let (before, after) = texts(&code, &range, "a.ts")?;
        assert!(before.starts_with("line 1\n") && after.starts_with("changed\n"));
        Ok(())
    }

    #[test]
    fn a_commit_gives_both_texts_of_a_file_it_added_deleted_or_renamed() -> Result<()> {
        let (_folder, checkout) = repository()?;
        let code = Code::of(&checkout);
        let texts = |hash: &str, path| texts(&code, &code.range(hash)?, path);
        let both = |before: &str, after: &str| (before.to_owned(), after.to_owned());

        let first = save(&checkout, "start", BEFORE)?;
        assert_eq!(texts(&first, "a.ts")?, both("", BEFORE));

        checkout.git(&["mv", "a.ts", "b.ts"])?;
        write(&checkout, "b.ts", AFTER)?;
        write(&checkout, "c.ts", "new\n")?;
        let second = commit(&checkout, "move and add")?;
        assert_eq!(texts(&second, "b.ts")?, both(BEFORE, AFTER));
        assert_eq!(texts(&second, "c.ts")?, both("", "new\n"));

        checkout.git(&["rm", "-q", "c.ts"])?;
        let third = commit(&checkout, "delete")?;
        assert_eq!(texts(&third, "c.ts")?, both("new\n", ""));
        Ok(())
    }

    #[test]
    fn lines_of_a_file_now_are_found_in_an_older_commit_except_those_that_came_later() -> Result<()> {
        let (_folder, checkout) = repository()?;
        let code = Code::of(&checkout);
        let old = lines(30);
        let range = code.range(&save(&checkout, "start", &text(&old))?)?;

        let mut now = [vec!["new".to_owned()], old.clone()].concat();
        "changed".clone_into(&mut now[10]);
        now.drain(21..23);
        write(&checkout, "a.ts", &text(&now))?;

        let then = now.iter().map(|line| old.iter().position(|each| each == line).map(|at| at + 1));
        // The last one is the empty line after the final line break.
        let expected: Vec<_> = then.chain([Some(31)]).collect();
        assert_eq!(code.ranges.lines_then(&range, "a.ts")?, expected);
        Ok(())
    }

    #[test]
    fn the_message_and_the_patch_of_a_commit() -> Result<()> {
        let (_folder, checkout) = repository()?;
        let code = Code::of(&checkout);
        save(&checkout, "start", BEFORE)?;
        let hash = save(&checkout, "change\n\nBecause.\nReally.", AFTER)?;
        let (short, _) = hash.split_at(10);

        let commits = code.commits.view(&Run::of_one(short))?;

        let [commit] = &*commits else {
            panic!("{commits:?}");
        };

        assert_eq!((&commit.hash, commit.subject.as_str()), (&hash, "change"));
        assert_eq!((commit.body.as_str(), commit.author.as_str()), ("Because.\nReally.", "t"));
        assert!(code.ranges.diff(&code.range(short)?)?.patch.starts_with("diff --git a/a.ts b/a.ts"));

        let refusal = code.commits.view(&Run { first: hash, last: "--output=x".to_owned() });
        assert!(refusal.expect_err("it is an option").to_string().contains("not a commit hash"));
        Ok(())
    }

    #[test]
    fn a_file_that_is_gone_is_left_out_of_what_is_read() -> Result<()> {
        let (_folder, checkout) = repository()?;
        let code = Code::of(&checkout);
        write(&checkout, "a.ts", AFTER)?;
        code.read("a.ts", &[1, 2, 3])?;
        let known = code.marks.known()?;
        let both = ["a.ts", "gone.ts"].map(ToOwned::to_owned);
        let expected = HashMap::from([("a.ts".to_owned(), Progress { seen: 3, total: 7 })]);
        assert_eq!(code.files.progress(&both, &known)?, expected);
        Ok(())
    }

    #[test]
    fn neighbouring_commits_give_one_diff_from_the_parent_of_the_first_or_from_nothing() -> Result<()> {
        let (_folder, checkout) = repository()?;
        let code = Code::of(&checkout);
        let first = save(&checkout, "start", "one\n")?;
        let second = save(&checkout, "draft", "one\ntwo\n")?;
        let third = save(&checkout, "final", "one\nTWO\n")?;
        let run = |first: &String, last: &String| Run { first: first.clone(), last: last.clone() };
        let all = code.commits.range(&run(&first, &third))?;
        let later = code.commits.range(&run(&second, &third))?;

        let commits = code.commits.view(&run(&second, &third))?;
        assert_eq!(commits.iter().map(|commit| &*commit.subject).collect::<Vec<_>>(), ["final", "draft"]);
        assert!(code.ranges.diff(&later)?.patch.ends_with("\n one\n+TWO\n"));
        assert!(code.ranges.diff(&all)?.patch.contains("new file mode"));
        assert_eq!(texts(&code, &later, "a.ts")?, ("one\n".to_owned(), "one\nTWO\n".to_owned()));
        assert_eq!(texts(&code, &all, "a.ts")?, (String::new(), "one\nTWO\n".to_owned()));

        let error = code.commits.range(&run(&third, &second)).expect_err("they are the wrong way round");
        assert!(error.to_string().contains("doesn't come after"));
        Ok(())
    }

    #[test]
    fn the_commits_of_another_branch_with_nothing_checked_out() -> Result<()> {
        let (_folder, checkout) = repository()?;
        let code = Code::of(&checkout);
        let start = save(&checkout, "start", BEFORE)?;
        checkout.git(&["update-ref", "refs/remotes/origin/HEAD", &start])?;
        checkout.git(&["switch", "-qc", "other"])?;
        save(&checkout, "theirs", AFTER)?;
        checkout.git(&["switch", "-qc", "mine", "origin/HEAD"])?;
        write(&checkout, "b.ts", "b\n")?;
        commit(&checkout, "ours")?;

        for _ in ["first", "again"] {
            assert_eq!(list(&code, Some("other"))?, [("theirs".to_owned(), 0, 3)]);
            assert_eq!(list(&code, None)?, [("ours".to_owned(), 0, 1)]);
        }

        assert_eq!(checkout.hash(&["branch", "--show-current"])?, "mine");
        assert!(list(&code, Some("gone")).expect_err("there is no such branch").to_string().contains("gone"));
        Ok(())
    }

    #[test]
    fn a_file_on_disk_that_git_doesnt_track_has_no_lines_of_a_commit() -> Result<()> {
        let (_folder, checkout) = repository()?;
        let code = Code::of(&checkout);
        let range = code.range(&save(&checkout, "start", "one\ntwo\n")?)?;
        checkout.git(&["rm", "-q", "--cached", "a.ts"])?;
        assert_eq!(code.ranges.lines_then(&range, "a.ts")?, [None, None, None]);
        Ok(())
    }
}
