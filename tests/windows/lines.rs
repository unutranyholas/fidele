//! What a reader does with lines of code and diffs.

use crate::driver::{Bounds, Element, bounds};
use crate::fidele::{Fidele, expect, expect_so, frame_json, within};
use anyhow::{Context as _, Result};
use serde_json::{Value, json};
use std::time::Duration;

pub const OVEN: &str = "src/oven.ts";
pub const PIE: &str = "src/pie.ts";

/// Files whose names lead from one to another.
pub const LINKED: &[(&str, &str)] = &[
    (
        PIE,
        r#"import { apple1 } from "./apple.ts";
import { banana2 } from "./banana.ts";

export const filling = apple1 + banana2;

export function bake(minutes: number) {
  return filling * minutes;
}

export const crust = 1;
export const crumbs = 2;
"#,
    ),
    (
        OVEN,
        r#"import { bake, crust } from "./pie.ts";

export function dinner() {
  return bake(10);
}

export function supper() {
  return bake(20) + crust;
}
"#,
    ),
];

pub const USAGES: &str = r#"role:menu label:"Usages""#;

/// Where a window opens when a test doesn't care.
pub const HERE: Bounds = bounds(300.0, 40.0, 900.0, 500.0);

impl Fidele {
    pub fn commit(&self, message: &str, paths: &[&str]) -> Result<()> {
        self.git(&[&["commit", "-qm", message, "--"], paths].concat())?;
        Ok(())
    }

    fn hash_of(&self, subject: &str) -> Result<String> {
        self.git(&["log", "--format=%H", &format!("--grep=^{subject}$")])
    }

    fn opened(&self, content: &Value, frame: Bounds) -> Result<()> {
        let panel = json!({ "id": 1, "content": content, "frame": frame_json(frame) });
        self.restart_with(&json!({ "view": { "tab": "Files" }, "panels": [panel] }))
    }

    /// Starts again with a window of the commits from the first to the last of these, by their subjects.
    pub fn open_commits(&self, first: &str, last: &str, frame: Bounds) -> Result<()> {
        let run = json!({ "first": self.hash_of(first)?, "last": self.hash_of(last)? });
        self.opened(&json!({ "Commits": run }), frame)
    }

    /// Starts again with a window of what the branch did to a file.
    pub fn open_change(&self, path: &str, frame: Bounds) -> Result<()> {
        self.opened(&json!({ "Change": { "path": path, "branch": null } }), frame)
    }

    /// Starts again with a window of what another branch did to a file.
    pub fn open_theirs(&self, branch: &str, path: &str, frame: Bounds) -> Result<()> {
        self.opened(&json!({ "Change": { "path": path, "branch": branch } }), frame)
    }

    /// The numbers of a window's lines: in a diff, `Old line` is on the left.
    pub fn lines_of(&self, window: &str, label: &str) -> Result<Vec<Element>> {
        let outer = self.window(window)?;
        let mut lines = self.find(&format!(r#"role:row label:"{label}""#))?;
        lines.retain(|line| line.path.iter().any(|id| id == outer.id()));
        Ok(lines)
    }

    fn first_line(&self, window: &str, label: &str) -> Result<Element> {
        let lines = self.lines_of(window, label)?;
        lines.into_iter().next().with_context(|| format!("no {label} of {window}"))
    }

    /// Waits until a line is there, with this in its text.
    pub fn expect_line(&self, window: &str, label: &str, text: &str) -> Result<()> {
        expect_so(&format!("{label} of {window} has {text}"), || {
            Ok(self.first_line(window, label)?.value().contains(text))
        })
    }

    pub fn expect_no_line(&self, window: &str, label: &str) -> Result<()> {
        expect(&0, || Ok(self.lines_of(window, label)?.len())).with_context(|| format!("no {label}"))
    }

    /// Waits until the server has said whether a line is read, and it is so.
    pub fn expect_read(&self, window: &str, label: &str, is_read: bool) -> Result<()> {
        expect(&Some(is_read), || Ok(self.first_line(window, label)?.checked))
            .with_context(|| format!("{label} of {window}"))
    }

    /// Where a line is from the top of the screen.
    pub fn height_of(&self, window: &str, label: &str) -> Result<f64> {
        Ok(self.first_line(window, label)?.bounds.y)
    }

    pub fn expect_marked(&self, line: usize) -> Result<()> {
        self.one(&format!(r#"role:comment label:"Comment on line {line}""#))?;
        Ok(())
    }

    pub fn expect_unmarked(&self, line: usize) -> Result<()> {
        expect(&0, || Ok(self.find(&format!(r#"role:comment label:"Comment on line {line}""#))?.len()))
    }

    /// Clicks a name until so many of these are there: the server may still be looking for the links.
    pub fn follow(&self, window: &str, line: usize, name: &str, selector: &str, count: usize) -> Result<()> {
        within(Duration::from_secs(15), &(), || {
            let row = self.first_line(window, &format!("Line {line}"))?;
            let letter = row.value().find(name).with_context(|| format!("no {name}"))?;
            self.click_code(window, line, u16::try_from(letter)?)?;
            // A click that came before the links does nothing, however long one waits.
            within(Duration::from_secs(1), &count, || Ok(self.find(selector)?.len()))
        })
    }

    /// Clicks the number of a line.
    pub fn click_number(&self, window: &str, label: &str) -> Result<()> {
        expect(&1, || Ok(self.lines_of(window, label)?.len()))?;
        self.run(&format!("click {}", self.first_line(window, label)?.bounds.center()))
    }
}
