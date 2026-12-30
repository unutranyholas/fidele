//! What a reader does in the sidebar.

use crate::driver::Element;
use crate::fidele::{Fidele, expect, expect_so};
use anyhow::{Context as _, Result};

/// The row over a tree, of all it shows.
pub const TOTAL: &str = "id:total";

/// The row of what isn't committed yet.
pub const UNCOMMITTED: &str = "Uncommitted";

/// The circle in the title of the window in front.
pub const CIRCLE: &str = "id:reading";

/// A row of the open tab, by its file, folder or commit's hash.
pub fn item(path: &str) -> String {
    format!(r#"role:tree-item id:"{path}""#)
}

fn labels(elements: &[Element]) -> Vec<String> {
    elements.iter().map(|element| element.label().to_owned()).collect()
}

fn ids(elements: &[Element]) -> Vec<String> {
    elements.iter().map(|element| element.id().to_owned()).collect()
}

fn owned(names: &[&str]) -> Vec<String> {
    names.iter().map(ToString::to_string).collect()
}

impl Fidele {
    /// Files, Changes, Commits or Docs.
    pub fn open_tab(&self, name: &str) -> Result<()> {
        self.click(&format!("role:tab label:{name}"))?;
        self.expect_tab(name)
    }

    pub fn expect_tab(&self, name: &str) -> Result<()> {
        self.expect_of(&format!("role:tab label:{name}"), &true, Element::is_selected)
    }

    fn rows(&self, is_of_commits: bool) -> Result<Vec<Element>> {
        let mut rows = self.find("role:tree-item")?;
        rows.retain(|row| row.visible && row.path.iter().any(|id| id == "Commits") == is_of_commits);
        Ok(rows)
    }

    fn chosen(&self, is_of_commits: bool) -> Result<Vec<Element>> {
        let mut rows = self.rows(is_of_commits)?;
        rows.retain(Element::is_selected);
        Ok(rows)
    }

    /// The files on screen from top to bottom.
    pub fn expect_rows(&self, paths: &[&str]) -> Result<()> {
        expect(&owned(paths), || Ok(ids(&self.rows(false)?)))
    }

    /// The list of commits from top to bottom, with where the branch began.
    pub fn expect_commits(&self, names: &[&str]) -> Result<()> {
        expect(&owned(names), || Ok(labels(&self.rows(true)?)))
    }

    /// The front window's file.
    pub fn expect_front(&self, paths: &[&str]) -> Result<()> {
        expect(&owned(paths), || Ok(ids(&self.chosen(false)?)))
    }

    /// The commits whose files are listed.
    pub fn expect_chosen(&self, names: &[&str]) -> Result<()> {
        expect(&owned(names), || Ok(labels(&self.chosen(true)?)))
    }

    /// What rows say was read, by their paths; an empty one is the total.
    pub fn expect_counts(&self, counts: &[(&str, &str)]) -> Result<()> {
        counts.iter().try_for_each(|(path, count)| {
            let selector = if path.is_empty() { TOTAL.to_owned() } else { item(path) };
            self.expect_of(&selector, &Some((*count).to_owned()), |row| row.value.clone())
        })
    }

    pub fn expect_share(&self, share: &str) -> Result<()> {
        self.expect_of(TOTAL, &share.to_owned(), |total| {
            total.label().split(' ').next().unwrap_or_default().to_owned()
        })
    }

    /// Gives a row the keyboard without opening it.
    pub fn focus_row(&self, selector: &str) -> Result<()> {
        self.click_with(selector, "right")?;
        self.one("role:menu")?;
        self.key("escape")?;
        self.expect_gone("role:menu")
    }

    /// `read` or `unread`, from a row's menu.
    pub fn mark(&self, selector: &str, state: &str) -> Result<()> {
        self.click_with(selector, "right")?;
        self.choose_mark(state)
    }

    /// `read` or `unread`, from the menu under a circle.
    pub fn mark_under(&self, circle: &str, state: &str) -> Result<()> {
        self.click(circle)?;
        self.choose_mark(state)
    }

    fn choose_mark(&self, state: &str) -> Result<()> {
        self.click(&format!(r#"role:menu-item label:"Mark as {state}""#))?;
        self.expect_gone("role:menu")
    }

    /// What the menu under a circle has to offer.
    pub fn expect_offered(&self, circle: &str, read: bool, unread: bool) -> Result<()> {
        // The menu has what the circle knows when it opens.
        expect_so("the circle knows what is read", || {
            let circle = self.one(circle)?;
            let share = circle.label().split("% read").next().and_then(|start| start.rsplit(' ').next());
            let share: u32 = share.context("no percent")?.parse()?;

            Ok(match (read, unread) {
                (true, true) => share < 100,
                (false, true) => share == 100,
                (_, false) => share == 0,
            })
        })?;

        self.click(circle)?;

        for (state, is_offered) in [("read", read), ("unread", unread)] {
            self.expect_of(&format!(r#"role:menu-item label:"Mark as {state}""#), &is_offered, |entry| {
                entry.disabled != Some(true)
            })?;
        }

        self.key("escape")?;
        self.expect_gone("role:menu")
    }

    /// Waits until a list to choose from has these.
    pub fn expect_options(&self, names: &[&str]) -> Result<()> {
        expect(&owned(names), || Ok(labels(&self.find("role:list-box-option")?)))
    }

    /// One end of the slider, `At least` or `At most`, goes all the way out.
    pub fn widen(&self, end: &str) -> Result<()> {
        let button = if end == "At least" { "From 0" } else { "To 100" };
        self.click(&format!(r#"role:button label:"{button}""#))
    }

    /// It goes a percent towards the other from there.
    pub fn narrow(&self, end: &str) -> Result<()> {
        self.widen(end)?;
        self.key(if end == "At least" { "tab right" } else { "shift-tab left" })
    }

    pub fn expect_percent(&self, end: &str, percent: &str) -> Result<()> {
        self.expect_of(&format!(r#"role:slider label:"{end}""#), &percent.to_owned(), |slider| {
            slider.value().to_owned()
        })
    }
}
