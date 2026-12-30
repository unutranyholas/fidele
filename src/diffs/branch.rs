//! What branches did. Without a name, each is about what is checked out.

use super::ranges::Range;
use crate::api::{Branches, Head, HeadKind};
use crate::checkout::Checkout;
use anyhow::{Context as _, Result};

pub fn all(checkout: &Checkout) -> Result<Branches> {
    let names = || {
        checkout.git(&["for-each-ref", "--sort=-committerdate", "--format=%(refname:lstrip=2)", "refs/heads"])
    };

    let (head, names) = rayon::join(|| head(checkout), names);
    Ok(Branches { head: head?, names: names?.lines().map(ToOwned::to_owned).collect() })
}

pub fn head(checkout: &Checkout) -> Result<Head> {
    if let Ok(name) = checkout.hash(&["symbolic-ref", "--quiet", "--short", "HEAD"]) {
        return Ok(Head { kind: HeadKind::Branch, name });
    }

    Ok(Head { kind: HeadKind::Detached, name: checkout.hash(&["rev-parse", "--short", "HEAD"])? })
}

pub fn tip(checkout: &Checkout, name: Option<&str>) -> Result<String> {
    let Some(name) = name else {
        return Ok("HEAD".to_owned());
    };

    // `--verify` takes only a ref's exact name: nothing in it is read as an option or as git's syntax of revisions.
    checkout
        .hash(&["show-ref", "--verify", "--hash", "--", &format!("refs/heads/{name}")])
        .with_context(|| format!("There is no branch {name}"))
}

/// The branch that others leave, by `origin/HEAD`, if there is a local one of that name.
fn main(checkout: &Checkout) -> Option<String> {
    let remote = checkout.hash(&["symbolic-ref", "--quiet", "--short", "refs/remotes/origin/HEAD"]).ok()?;
    let name = remote.strip_prefix("origin/")?;
    tip(checkout, Some(name)).ok()?;
    Some(name.to_owned())
}

fn shown(checkout: &Checkout, name: Option<&str>) -> Option<String> {
    name.map(ToOwned::to_owned).or_else(|| Some(head(checkout).ok()?.name))
}

/// The branch another one left; none for that one itself.
pub fn base(checkout: &Checkout, name: Option<&str>) -> Option<String> {
    main(checkout).filter(|main| Some(main) != shown(checkout, name).as_ref())
}

/// Whether it is the branch that others leave.
pub fn is_main(checkout: &Checkout, name: Option<&str>) -> bool {
    main(checkout).is_some_and(|main| Some(main) == shown(checkout, name))
}

/// All a branch did since it left `origin/HEAD`; what is checked out goes on to the folder on disk.
pub fn range(checkout: &Checkout, name: Option<&str>) -> Result<Range> {
    let end = tip(checkout, name)?;

    // With no `origin/HEAD` everything is the branch's.
    let from = checkout.hash(&["merge-base", "origin/HEAD", &end]).or_else(|_| checkout.nothing())?;

    Ok(Range { from, to: name.map(|_| end), path: None })
}

/// What isn't committed yet in the folder on disk; all of it when there is no commit.
pub fn uncommitted(checkout: &Checkout) -> Result<Range> {
    let from =
        checkout.hash(&["rev-parse", "--verify", "--quiet", "HEAD"]).or_else(|_| checkout.nothing())?;

    Ok(Range { from, to: None, path: None })
}

#[cfg(test)]
mod tests {
    use super::{all, range, uncommitted};
    use crate::api::{BranchFile, Change, DiffLines, Edits, HeadKind, Progress, VersionLines};
    use crate::checkout::Checkout;
    use crate::checkout::fixture::{commit, commit_with, repository, write};
    use crate::diffs::fixture::{Code, lines, text};
    use crate::diffs::ranges::Range;
    use crate::reading::marks::Mark;
    use anyhow::Result;
    use std::collections::HashMap;

    fn change_of(checkout: &Checkout, path: &str, branch: Option<&str>) -> Result<Range> {
        Ok(Range { path: Some(path.to_owned()), ..range(checkout, branch)? })
    }

    fn patch_of(code: &Code, path: &str) -> Result<String> {
        Ok(code.ranges.diff(&change_of(&code.checkout, path, None)?)?.patch)
    }

    /// The numbered lines, with another text on some.
    fn with(changes: &[(usize, &str)]) -> Vec<String> {
        let mut all = lines(40);

        for (line, text) in changes {
            (*text).clone_into(&mut all[line - 1]);
        }

        all
    }

    fn shown(version: String, path: &str, numbers: &[usize]) -> VersionLines {
        let lines = DiffLines { after: numbers.to_vec(), before: numbers.to_vec() };
        VersionLines { version, files: HashMap::from([(path.to_owned(), lines)]) }
    }

    /// The branch's files by path.
    fn files(code: &Code, branch: Option<&str>) -> Result<Vec<BranchFile>> {
        let known = code.marks.known()?;
        let files = code.ranges.files(&range(&code.checkout, branch)?)?;

        let mut files: Vec<_> = files
            .iter()
            .map(|file| {
                let Progress { seen, total } = Code::progress_in(&file.changed, &known);
                changed(&file.path, file.change, seen, total)
            })
            .collect();

        files.sort_by(|a, b| a.path.cmp(&b.path));
        Ok(files)
    }

    fn changed(path: &str, change: Change, seen: usize, total: usize) -> BranchFile {
        let lines = Progress { seen, total };
        BranchFile { path: path.to_owned(), change, edits: Edits::default(), lines }
    }

    fn branch_progress(code: &Code, paths: &[&str]) -> Result<Progress> {
        code.progress(&code.changed(&range(&code.checkout, None)?, paths)?)
    }

    /// A branch that begins at a commit with a.ts and gone.ts.
    fn begin(checkout: &Checkout) -> Result<()> {
        write(checkout, "a.ts", &text(&lines(40)))?;
        write(checkout, "gone.ts", "one\ntwo\n")?;
        starts_here(checkout)
    }

    fn starts_here(checkout: &Checkout) -> Result<()> {
        let start = commit(checkout, "start")?;
        checkout.git(&["update-ref", "refs/remotes/origin/HEAD", &start])?;
        Ok(())
    }

    #[test]
    fn what_isnt_committed_is_compared_with_the_last_commit_or_with_nothing_before_the_first() -> Result<()> {
        let (_folder, checkout) = repository()?;
        let code = Code::of(&checkout);

        let edits = || -> Result<Vec<(String, usize, usize)>> {
            let files = code.ranges.files(&uncommitted(&checkout)?)?;
            Ok(files.iter().map(|file| (file.path.clone(), file.edits.deleted, file.edits.added)).collect())
        };

        write(&checkout, "a.ts", "one\n\ntwo\n")?;
        assert_eq!(edits()?, [("a.ts".to_owned(), 0, 3)]);
        starts_here(&checkout)?;
        assert_eq!(edits()?, []);
        write(&checkout, "a.ts", "one\n2\n")?;
        commit(&checkout, "change")?;
        write(&checkout, "a.ts", "one\n")?;
        checkout.git(&["add", "."])?;
        write(&checkout, "b.ts", "b\n")?;
        assert_eq!(edits()?, [("a.ts".to_owned(), 1, 0), ("b.ts".to_owned(), 0, 1)]);
        Ok(())
    }

    #[test]
    fn lists_what_differs_from_the_branchs_start_commits_together_edits_and_files_git_doesnt_know_yet()
    -> Result<()> {
        let (folder, checkout) = repository()?;
        let code = Code::of(&checkout);
        begin(&checkout)?;
        write(&checkout, "[id]/new.ts", "const a = 1;\n\nconst b = 2;\n")?;
        write(&checkout, "i/new.ts", "const i = 1;\n")?;
        write(&checkout, "a.ts", &text(&with(&[(20, "first try")])))?;
        commit(&checkout, "one")?;
        write(&checkout, "a.ts", &text(&with(&[(20, "changed")])))?;
        write(&checkout, "untracked.ts", "x\ny\nz\n")?;
        write(&checkout, ".reading/docs/a.md", "Fidele's own.\n")?;
        std::fs::remove_file(folder.path().join("gone.ts"))?;

        assert_eq!(
            files(&code, None)?,
            [
                changed("[id]/new.ts", Change::Added, 0, 2),
                changed("a.ts", Change::Modified, 0, 2),
                changed("gone.ts", Change::Deleted, 0, 2),
                changed("i/new.ts", Change::Added, 0, 1),
                changed("untracked.ts", Change::Added, 0, 3),
            ]
        );

        assert!(patch_of(&code, "a.ts")?.contains("-line 20\n+changed\n"));
        let new = patch_of(&code, "[id]/new.ts")?;
        assert!(new.contains("+const b = 2;") && !new.contains("const i"));
        assert!(patch_of(&code, "untracked.ts")?.contains("+z\n"));
        let gone = code.ranges.file(&range(&checkout, None)?, "gone.ts")?;
        assert_eq!((gone.before.as_str(), gone.after.as_str()), ("one\ntwo\n", ""));

        write(&checkout, "a.ts", &text(&lines(40)))?;
        assert!(files(&code, None)?.iter().all(|file| file.path != "a.ts"));
        assert_eq!(patch_of(&code, "a.ts")?, "");
        Ok(())
    }

    #[test]
    fn a_renamed_file_is_compared_with_what_it_was() -> Result<()> {
        let (_folder, checkout) = repository()?;
        let code = Code::of(&checkout);
        begin(&checkout)?;
        checkout.git(&["mv", "a.ts", "b.ts"])?;
        write(&checkout, "b.ts", &text(&with(&[(20, "changed")])))?;
        commit(&checkout, "move")?;

        assert_eq!(files(&code, None)?, [changed("b.ts", Change::Modified, 0, 2)]);
        assert!(patch_of(&code, "b.ts")?.contains("rename from a.ts"));
        assert_eq!(code.ranges.file(&range(&checkout, None)?, "b.ts")?.before, text(&lines(40)));
        Ok(())
    }

    #[test]
    fn lines_read_in_the_diff_count_unless_the_file_changed_since_it_was_shown() -> Result<()> {
        let (_folder, checkout) = repository()?;
        let code = Code::of(&checkout);
        begin(&checkout)?;
        write(&checkout, "a.ts", &text(&with(&[(20, "changed")])))?;
        let change = change_of(&checkout, "a.ts", None)?;
        let shown = shown(code.ranges.diff(&change)?.version, "a.ts", &[19, 20, 21]);

        write(&checkout, "a.ts", &text(&with(&[(20, "changed again")])))?;
        assert!(!code.mark(&change, &shown)?);
        write(&checkout, "a.ts", &text(&with(&[(20, "changed")])))?;
        assert!(code.mark(&change, &shown)?);
        assert_eq!(code.ranges.lines(&change, &*code.marks.known()?)?, shown);
        assert_eq!(branch_progress(&code, &["a.ts"])?, Progress { seen: 2, total: 2 });
        Ok(())
    }

    /// Git asks its file system monitor what changed before it reads any file: here that program saves the file anew,
    /// whole at once: another git may be reading it.
    #[cfg(unix)]
    #[test]
    fn a_file_saved_while_its_diff_is_made_gives_a_patch_and_a_version_of_the_same_text() -> Result<()> {
        use std::os::unix::fs::PermissionsExt;

        const SAVE: &str = "#!/bin/sh
echo >> .git/saves
sed \"s/^line 20$/save $(wc -l < .git/saves | tr -d ' ')/\" .git/before > .git/saved.$$
mv .git/saved.$$ a.ts
printf '/\\0'
";

        let (folder, checkout) = repository()?;
        let code = Code::of(&checkout);
        begin(&checkout)?;
        write(&checkout, ".git/before", &text(&lines(40)))?;
        write(&checkout, ".git/save.sh", SAVE)?;
        std::fs::set_permissions(folder.path().join(".git/save.sh"), PermissionsExt::from_mode(0o755))?;
        let change = change_of(&checkout, "a.ts", None)?;

        checkout.git(&["config", "core.fsmonitor", ".git/save.sh"])?;
        let made = code.ranges.diff(&change)?;
        checkout.git(&["config", "--unset", "core.fsmonitor"])?;

        let saved =
            made.patch.lines().find_map(|line| line.strip_prefix("+save ")).map(|n| format!("save {n}"));

        let saved = saved.expect("the diff shows a saved text");
        write(&checkout, "a.ts", &text(&with(&[(20, &saved)])))?;
        assert_eq!(code.ranges.diff(&change)?, made);
        Ok(())
    }

    #[test]
    fn a_diff_shows_three_lines_around_each_change_whatever_ends_the_file() -> Result<()> {
        let (_folder, checkout) = repository()?;
        let code = Code::of(&checkout);
        checkout.git(&["config", "diff.suppressBlankEmpty", "true"])?;
        let mut old = lines(60);
        old[17].clear();
        write(&checkout, "a.ts", &old.join("\n"))?;
        starts_here(&checkout)?;

        let edited = |changes: &[usize]| {
            let mut now = old.clone();

            for at in changes {
                "changed".clone_into(&mut now[*at]);
            }

            now
        };

        let mut shorter = edited(&[0]);
        shorter.drain(29..32);
        let longer = [old.clone(), vec![String::new()]].concat();

        for now in [edited(&[19, 24, 39]), shorter, edited(&[57]), edited(&[59]), longer] {
            write(&checkout, "a.ts", &now.join("\n"))?;
            let expected = checkout.git(&["diff", "--unified=3", "origin/HEAD", "--", "a.ts"])?;

            // Git also names the function a hunk is in.
            let expected = expected.lines().map(|line| match line.rsplit_once(" @@ ") {
                Some((header, _)) => format!("{header} @@\n"),
                None => format!("{line}\n"),
            });

            assert_eq!(patch_of(&code, "a.ts")?, expected.collect::<String>());
        }

        Ok(())
    }

    #[test]
    fn a_file_a_change_and_a_commit_are_marked_read_and_unread_at_once_also_after_a_restart() -> Result<()> {
        let (_folder, checkout) = repository()?;
        let code = Code::of(&checkout);
        begin(&checkout)?;
        let new: Vec<_> = lines(10).iter().map(|line| format!("new {line}")).collect();
        write(&checkout, "new.ts", &text(&new))?;
        write(&checkout, "a.ts", &text(&with(&[(20, "changed")])))?;
        let of_commit = code.range(&commit(&checkout, "change")?)?;
        let mark = |lines: Vec<Vec<_>>, mark| code.marks.mark_all(lines.concat(), mark);

        mark(code.files.printed(&["new.ts".to_owned()])?, Mark::Read)?;
        assert_eq!(branch_progress(&code, &["new.ts"])?, Progress { seen: 10, total: 10 });
        mark(code.changed(&of_commit, &[])?, Mark::Read)?;
        assert_eq!(code.progress(&code.changed(&of_commit, &[])?)?, Progress { seen: 12, total: 12 });
        mark(code.changed(&range(&checkout, None)?, &["a.ts"])?, Mark::Unread)?;
        assert_eq!(code.progress(&code.changed(&of_commit, &[])?)?, Progress { seen: 10, total: 12 });

        let restarted = Code::of(&checkout);

        assert_eq!(
            files(&restarted, None)?,
            [changed("a.ts", Change::Modified, 0, 2), changed("new.ts", Change::Added, 10, 10)]
        );

        mark(code.files.printed(&["new.ts".to_owned()])?, Mark::Unread)?;
        assert!(code.seen("new.ts")?.is_empty());
        Ok(())
    }

    #[test]
    fn taking_back_a_mark_leaves_what_was_read_before_it_and_gives_back_what_was_forgotten() -> Result<()> {
        let (_folder, checkout) = repository()?;
        let code = Code::of(&checkout);
        let paths = ["a.ts", "b.ts"].map(ToOwned::to_owned);

        for name in ["a", "b"] {
            let named: Vec<_> = lines(10).iter().map(|line| format!("{name} {line}")).collect();
            write(&checkout, &format!("{name}.ts"), &text(&named))?;
        }

        let read = |code: &Code| code.files.progress(&paths, &*code.marks.known()?);
        code.read("a.ts", &[1, 2, 3, 4])?;
        let before = read(&code)?;

        code.marks.mark_all(code.files.printed(&paths)?.concat(), Mark::Read)?;
        let all = read(&code)?;
        assert_eq!(all, paths.clone().map(|path| (path, Progress { seen: 10, total: 10 })).into());
        let of_a = code.files.printed(&paths[..1])?.concat();
        assert!(code.marks.mark_all(of_a.clone(), Mark::Unread)?);
        assert!(!code.marks.mark_all(of_a, Mark::Unread)?);

        assert!(code.marks.undo()?);
        assert_eq!(read(&code)?, all);
        assert!(code.marks.undo()?);
        assert_eq!(read(&code)?, before);
        assert_eq!(before["a.ts"].seen, 4);

        assert_eq!(read(&Code::of(&checkout))?, before);
        assert!(!code.marks.undo()?);
        Ok(())
    }

    #[test]
    fn changes_are_marked_without_the_rest_of_their_files_and_other_files_not_at_all() -> Result<()> {
        let (_folder, checkout) = repository()?;
        let code = Code::of(&checkout);
        write(&checkout, "src/a.ts", &text(&lines(40)))?;
        write(&checkout, "src/same.ts", "one\ntwo\nthree\n")?;
        write(&checkout, "src-old/b.ts", "x\n")?;
        starts_here(&checkout)?;
        write(&checkout, "src/a.ts", &text(&with(&[(20, "changed")])))?;
        write(&checkout, "src/untracked.ts", "new one\nnew two\nnew three\n")?;
        write(&checkout, "src-old/b.ts", "y\n")?;

        let marked = ["src/a.ts", "src/untracked.ts"];
        let lines = code.changed(&range(&checkout, None)?, &marked)?;
        code.marks.mark_all(lines.concat(), Mark::Read)?;
        assert_eq!(branch_progress(&code, &marked)?, Progress { seen: 5, total: 5 });
        assert_eq!(branch_progress(&code, &["src-old/b.ts"])?, Progress { seen: 0, total: 2 });
        // A print holds three lines, so the changed one brings two neighbours on each side.
        assert_eq!(code.seen("src/a.ts")?, [18, 19, 20, 21, 22]);
        assert!(code.seen("src/same.ts")?.is_empty());
        Ok(())
    }

    #[test]
    fn another_branch_is_read_from_its_commits_whatever_is_on_disk_and_nothing_is_checked_out() -> Result<()>
    {
        let (_folder, checkout) = repository()?;
        let code = Code::of(&checkout);
        begin(&checkout)?;
        let start = checkout.hash(&["branch", "--show-current"])?;
        checkout.git(&["switch", "-qc", "feature/x"])?;
        checkout.git(&["mv", "a.ts", "b.ts"])?;
        write(&checkout, "b.ts", &text(&with(&[(20, "changed")])))?;
        write(&checkout, "new.ts", "x\n")?;
        commit(&checkout, "theirs")?;
        checkout.git(&["switch", "-q", &start])?;
        write(&checkout, "a.ts", &format!("top\n{}", text(&lines(40))))?;
        write(&checkout, "untracked.ts", "z\n")?;

        let state = || -> Result<_> {
            let commands: [&[&str]; 3] = [&["status", "--porcelain"], &["rev-parse", "HEAD"], &["reflog"]];
            commands.iter().map(|command| checkout.git(command)).collect::<Result<Vec<_>>>()
        };

        let before = state()?;
        let theirs = Some("feature/x");
        let new = changed("new.ts", Change::Added, 0, 1);
        assert_eq!(files(&code, theirs)?, [changed("b.ts", Change::Modified, 0, 2), new.clone()]);

        let change = change_of(&checkout, "b.ts", theirs)?;
        let of_new = change_of(&checkout, "new.ts", theirs)?;
        let diff = code.ranges.diff(&change)?;
        assert!(diff.patch.contains("rename from a.ts") && !diff.patch.contains("new.ts"));
        assert_ne!(code.ranges.diff(&of_new)?.version, diff.version);
        assert_eq!(code.ranges.file(&change, "b.ts")?.before, text(&lines(40)));
        let texts = code.ranges.file(&of_new, "new.ts")?;
        assert_eq!((texts.before.as_str(), texts.after.as_str()), ("", "x\n"));
        assert!(code.ranges.lines_then(&change, "b.ts")?.is_empty());

        assert!(code.mark(&change, &shown(diff.version, "b.ts", &[19, 20, 21]))?);
        assert_eq!(files(&code, theirs)?, [changed("b.ts", Change::Modified, 2, 2), new]);
        let own: Vec<_> = files(&code, None)?.into_iter().map(|file| file.path).collect();
        assert_eq!(own, ["a.ts", "untracked.ts"]);
        assert_eq!(state()?, before);
        Ok(())
    }

    #[test]
    fn branches_are_listed_by_their_last_commit_with_what_is_checked_out_a_commit_too() -> Result<()> {
        let (_folder, checkout) = repository()?;
        write(&checkout, "a.ts", "a\n")?;
        let start = commit_with(&checkout, "start", &["--date=2020-01-01T00:00:00Z"])?;
        let old = checkout.hash(&["branch", "--show-current"])?;
        let tree = checkout.hash(&["log", "-1", "--format=%T"])?;
        let who = "t <t@t> 4000000000 +0000";
        write(&checkout, ".git/later", &format!("tree {tree}\nauthor {who}\ncommitter {who}\n\nlater\n"))?;
        let later = checkout.hash(&["hash-object", "-t", "commit", "-w", ".git/later"])?;
        checkout.git(&["branch", "team/new", &later])?;

        let branches = all(&checkout)?;
        assert_eq!((branches.head.kind, &branches.head.name), (HeadKind::Branch, &old));
        assert_eq!(branches.names, ["team/new".to_owned(), old]);

        checkout.git(&["switch", "-q", "--detach"])?;
        let head = all(&checkout)?.head;
        assert_eq!(head.kind, HeadKind::Detached);
        assert!(start.starts_with(&head.name));
        Ok(())
    }

    #[test]
    fn a_branchs_name_is_only_a_name() -> Result<()> {
        let (_folder, checkout) = repository()?;
        begin(&checkout)?;

        for name in ["gone", "--help", "../remotes/origin/HEAD", "HEAD", "", "xxx^", "a b"] {
            let error = range(&checkout, Some(name)).expect_err("there is no such branch");
            assert_eq!(error.to_string(), format!("There is no branch {name}"));
        }

        Ok(())
    }
}
