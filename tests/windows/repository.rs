//! Repositories for windows to show.

use anyhow::{Context as _, Result, ensure};
use std::fs;
use std::path::Path;
use std::process::Command;

pub const APPLE: &str = "src/apple.ts";
pub const BANANA: &str = "src/banana.ts";
pub const BLUEBERRY: &str = "src/blueberry.ts";
pub const CHERRY: &str = "src/cherry.ts";

/// Gives what git prints, without the last line's end.
pub fn git(folder: &Path, args: &[&str]) -> Result<String> {
    let author = ["-c", "user.name=t", "-c", "user.email=t@t", "-c", "commit.gpgsign=false"];
    let output = Command::new("git").args(author).args(args).current_dir(folder).output()?;
    ensure!(output.status.success(), "git {args:?}: {}", String::from_utf8_lossy(&output.stderr));
    Ok(String::from_utf8(output.stdout)?.trim().to_owned())
}

pub fn write(root: &Path, path: &str, text: &str) -> Result<()> {
    let file = root.join(path);
    fs::create_dir_all(file.parent().context("a file lies in a folder")?)?;
    Ok(fs::write(file, text)?)
}

/// `export const apple1 = 1;` and so on, a line for each.
pub fn numbered(name: &str, numbers: impl IntoIterator<Item = usize>) -> String {
    let lines: Vec<_> =
        numbers.into_iter().map(|number| format!("export const {name}{number} = {number};\n")).collect();

    lines.concat()
}

/// A repository whose branch has three commits, one added file and one change that isn't committed; `files` are in it
/// from the start.
pub fn write_repository(root: &Path, files: &[(String, String)]) -> Result<()> {
    let commit = |message: &str| {
        git(root, &["add", "."])?;
        git(root, &["commit", "-qm", message])
    };

    fs::create_dir_all(root)?;
    git(root, &["init", "-q"])?;
    let config = r#"{"compilerOptions": {"strict": true, "noEmit": true, "types": []}}"#;
    write(root, "tsconfig.json", &format!("{config}\n"))?;
    write(root, APPLE, &numbered("apple", 1..=30))?;
    write(root, BANANA, &numbered("banana", 1..=30))?;
    write(root, CHERRY, &numbered("cherry", 1..=200))?;

    for (path, text) in files {
        write(root, path, text)?;
    }

    commit("Start")?;
    git(root, &["update-ref", "refs/remotes/origin/master", "HEAD"])?;
    git(root, &["symbolic-ref", "refs/remotes/origin/HEAD", "refs/remotes/origin/master"])?;
    write(root, APPLE, &numbered("apple", 1..=32))?;
    commit("Grow apples")?;
    write(root, BLUEBERRY, &numbered("blueberry", 1..=10))?;
    commit("Plant blueberries")?;
    write(root, CHERRY, &numbered("cherry", 1..=205))?;
    commit("Grow cherries")?;
    write(root, CHERRY, &numbered("cherry", 1..=206))
}

/// Adds a commit to another branch without a checkout, as an agent in another worktree does.
pub fn commit_to(root: &Path, branch: &str, message: &str, files: &[(&str, &str)]) -> Result<()> {
    let worktree = root.with_file_name("other");
    let place = worktree.to_str().context("the folder's name is text")?;

    if git(root, &["branch", "--list", branch])?.is_empty() {
        git(root, &["worktree", "add", "-q", "-b", branch, place, "origin/HEAD"])?;
    } else {
        git(root, &["worktree", "add", "-q", place, branch])?;
    }

    for (path, text) in files {
        write(&worktree, path, text)?;
    }

    git(&worktree, &["add", "."])?;
    git(&worktree, &["commit", "-qm", message])?;
    git(root, &["worktree", "remove", place])?;
    Ok(())
}
