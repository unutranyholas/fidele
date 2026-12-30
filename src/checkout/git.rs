//! What git tells about the checkout.

use super::{Checkout, is_shown, text_of};
use crate::programs::quiet;
use anyhow::{Context as _, Result, bail};
use std::collections::HashSet;
use std::process::Output;

/// The first keeps a diff from refreshing git's index, which would get in the way of an agent's commit. The reader's own
/// settings would change what is read here: names of files, and empty lines in a patch.
const SETTINGS: [&str; 5] =
    ["--no-optional-locks", "-c", "core.quotePath=false", "-c", "diff.suppressBlankEmpty=false"];

impl Checkout {
    pub fn git(&self, args: &[&str]) -> Result<String> {
        said(args, self.run(args)?)
    }

    fn run(&self, args: &[&str]) -> Result<Output> {
        quiet("git")
            .args(SETTINGS)
            .args(args)
            .current_dir(self.root())
            .output()
            .context("git can't be started")
    }

    /// Scripts that have a whole word, ones git doesn't know yet too.
    pub fn files_with(&self, word: &str) -> Result<Vec<String>> {
        let args = ["grep", "-lwF", "--untracked", "-e", word, "--", "*.ts", "*.tsx"];
        let output = self.run(&args)?;

        // How git says that nothing matches.
        if output.status.code() == Some(1) {
            return Ok(Vec::new());
        }

        Ok(said(&args, output)?.lines().map(ToOwned::to_owned).collect())
    }

    /// Files on disk of the types Fidele shows, ones git doesn't know yet too; ignored ones and notes are left out.
    pub fn files(&self) -> Result<Vec<String>> {
        let (all, deleted) = rayon::join(
            || self.git(&["ls-files", "--cached", "--others", "--exclude-standard", "--deduplicate"]),
            || self.git(&["ls-files", "--deleted"]),
        );

        let deleted = deleted?;
        let gone: HashSet<_> = deleted.lines().collect();

        Ok(all?
            .lines()
            .filter(|path| is_shown(path) && !gone.contains(path))
            .map(ToOwned::to_owned)
            .collect())
    }

    /// Folders with nothing but ignored files, each with a slash at its end.
    pub fn ignored_folders(&self) -> Result<Vec<String>> {
        let ignored =
            self.git(&["ls-files", "--others", "--ignored", "--exclude-standard", "--directory"])?;

        Ok(ignored.lines().filter(|path| path.ends_with('/')).map(ToOwned::to_owned).collect())
    }

    /// Git's empty tree: where a range without a commit before it starts.
    pub fn nothing(&self) -> Result<String> {
        self.hash(&["hash-object", "-t", "tree", "/dev/null"])
    }

    /// For commands that answer with one hash or name.
    pub fn hash(&self, args: &[&str]) -> Result<String> {
        Ok(self.git(args)?.trim().to_owned())
    }
}

fn said(args: &[&str], output: Output) -> Result<String> {
    if output.status.success() {
        return Ok(text_of(output.stdout));
    }

    match text_of(output.stderr).trim() {
        "" => bail!("git {} ended with {}", args.join(" "), output.status),
        problem => bail!("{problem}"),
    }
}

#[cfg(test)]
mod tests {
    use crate::checkout::fixture::{commit, repository, write};

    #[test]
    fn lists_the_files_that_are_on_disk_whether_git_knows_them_or_not() -> anyhow::Result<()> {
        let (folder, checkout) = repository()?;
        write(&checkout, "über.ts", "")?;
        write(&checkout, "logo.png", "")?;
        write(&checkout, "gone.ts", "")?;
        commit(&checkout, "start")?;
        std::fs::remove_file(folder.path().join("gone.ts"))?;
        write(&checkout, ".gitignore", "ignored.ts\n")?;
        write(&checkout, "ignored.ts", "")?;
        write(&checkout, "new.ts", "")?;
        write(&checkout, ".reading/docs/a.md", "")?;

        let mut files = checkout.files()?;
        files.sort_unstable();
        assert_eq!(files, ["new.ts", "über.ts"]);
        Ok(())
    }

    #[test]
    fn lists_a_file_with_conflicts_once() -> anyhow::Result<()> {
        let (_folder, checkout) = repository()?;
        write(&checkout, "a.ts", "start\n")?;
        let start = commit(&checkout, "start")?;
        write(&checkout, "a.ts", "ours\n")?;
        let ours = commit(&checkout, "ours")?;
        checkout.git(&["checkout", "-q", &start])?;
        write(&checkout, "a.ts", "theirs\n")?;
        commit(&checkout, "theirs")?;

        checkout.git(&["merge", &ours]).expect_err("both changed the line");
        assert_eq!(checkout.files()?, ["a.ts"]);
        Ok(())
    }

    #[test]
    fn finds_files_with_a_whole_word_untracked_ones_too() -> anyhow::Result<()> {
        let (folder, checkout) = repository()?;
        write(&checkout, "card.tsx", "export function Card() {}")?;
        commit(&checkout, "start")?;
        write(&checkout, "page.tsx", "<Card />")?;
        write(&checkout, "readme.md", "Card")?;

        assert_eq!(checkout.files_with("Card")?, ["card.tsx", "page.tsx"]);
        assert!(checkout.files_with("Car")?.is_empty());

        std::fs::remove_dir_all(folder.path().join(".git"))?;
        checkout.git(&["status"]).expect_err("there is no repository");
        Ok(())
    }

    #[test]
    fn a_failed_command_fails_with_what_git_says_not_with_an_empty_answer() -> anyhow::Result<()> {
        let (_folder, checkout) = repository()?;
        let error = checkout.git(&["show", "nothing"]).expect_err("there is no such revision");

        assert!(error.to_string().contains("nothing"), "{error}");
        Ok(())
    }
}
