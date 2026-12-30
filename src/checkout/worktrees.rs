//! The folders a repository is checked out in.

use super::Checkout;
use crate::api::Worktree;
use anyhow::Result;

impl Checkout {
    /// The main one first. Those without files are left out: a bare repository, and folders that are gone.
    pub fn worktrees(&self) -> Result<Vec<Worktree>> {
        Ok(listed(&self.git(&["worktree", "list", "--porcelain"])?))
    }
}

fn listed(told: &str) -> Vec<Worktree> {
    told.split("\n\n").filter_map(worktree).collect()
}

fn worktree(told: &str) -> Option<Worktree> {
    let about = |name: &str| {
        told.lines().find_map(|line| {
            let (first, rest) = line.split_once(' ').unwrap_or((line, ""));
            (first == name).then_some(rest)
        })
    };

    if about("bare").or_else(|| about("prunable")).is_some() {
        return None;
    }

    let branch = about("branch").map(|name| name.trim_start_matches("refs/heads/").to_owned());
    Some(Worktree { folder: about("worktree")?.into(), branch })
}

#[cfg(test)]
mod tests {
    use crate::checkout::fixture::{commit, repository, write};
    use anyhow::Result;

    #[test]
    fn worktrees_are_listed_from_any_of_them_without_those_that_are_gone() -> Result<()> {
        let (_folder, checkout) = repository()?;
        write(&checkout, "a.ts", "1\n")?;
        commit(&checkout, "One")?;
        checkout.git(&["branch", "-M", "main"])?;

        let beside = tempfile::tempdir()?;
        let root = dunce::canonicalize(beside.path())?;
        let at = |name: &str| root.join(name).to_string_lossy().into_owned();
        checkout.git(&["worktree", "add", "-q", "-b", "team/new", &at("with space")])?;
        checkout.git(&["worktree", "add", "-q", "--detach", &at("detached")])?;
        checkout.git(&["worktree", "add", "-q", "-b", "gone", &at("gone")])?;
        std::fs::remove_dir_all(root.join("gone"))?;

        let expected = [
            (checkout.root().to_path_buf(), Some("main".to_owned())),
            (root.join("detached"), None),
            (root.join("with space"), Some("team/new".to_owned())),
        ];

        for from in [checkout.root(), &root.join("detached")] {
            let listed = super::Checkout::at(from).worktrees()?;
            let listed: Vec<_> = listed.into_iter().map(|each| (each.folder, each.branch)).collect();
            assert_eq!(listed, expected);
        }

        Ok(())
    }
}
