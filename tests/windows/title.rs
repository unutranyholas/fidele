use crate::fidele::{Fidele, expect_so};
use anyhow::{Context as _, Result};

const PROJECT: &str = r#"role:button label:"Project repository""#;

fn worktree(name: &str) -> String {
    format!(r#"role:button label:"Worktree {name}""#)
}

/// Commands go to the window with this title from then on.
fn turn_to(fidele: &Fidele, title: &str) -> Result<()> {
    expect_so(title, || Ok(fidele.run(&format!("target {title}")).is_ok()))
}

#[test]
fn a_worktree_has_a_window_of_its_own_and_the_title_leads_there_and_back() -> Result<()> {
    let fidele = Fidele::open()?;
    let beside = fidele.root.with_file_name("repository-ovens");
    let [main, beside] = [&fidele.root, &beside].map(|folder| folder.to_str());
    let (main, beside) = main.zip(beside).context("the folders' names are text")?;
    fidele.one(PROJECT)?;
    fidele.expect_gone(&worktree("repository"))?;

    fidele.git(&["worktree", "add", "-q", "-b", "team/ovens", beside])?;
    fidele.click(&worktree("repository"))?;
    fidele.expect_options(&[main, beside])?;
    fidele.type_text("ovens")?;
    fidele.key("enter")?;

    turn_to(&fidele, "repository-ovens")?;
    fidele.one(PROJECT)?;
    fidele.one(r#"role:button label:"Branch team/ovens""#)?;
    fidele.click(&worktree("ovens"))?;
    fidele.click(&format!(r#"role:list-box-option label:"{main}""#))?;

    turn_to(&fidele, "repository")?;
    fidele.one(&worktree("repository"))?;
    let branch = fidele.git(&["branch", "--show-current"])?;
    fidele.one(&format!(r#"role:button label:"Branch {branch}""#))?;
    Ok(())
}
