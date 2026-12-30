use crate::fidele::{Fidele, Setup, design, expect, expect_so, within};
use crate::lines::HERE;
use crate::repository::numbered;
use anyhow::Result;
use std::time::Duration;

const PLUM: &str = "src/plum.ts";

fn setup() -> Setup {
    Setup::default().file(PLUM, &numbered("plum", 1..=120))
}

fn row() -> f64 {
    design("code.line")
}

/// Adds lines after another, and changes one in every six so that nothing is left out.
fn grow(fidele: &Fidele, after: usize, count: usize) -> Result<()> {
    fidele.edit(PLUM, |text| {
        let changed = |(index, line): (usize, &str)| {
            let line = if index % 6 == 5 { line.replace("= ", "= 1") } else { line.to_owned() };
            format!("{line}\n")
        };

        let old: Vec<_> = text.lines().enumerate().map(changed).collect();
        [old[..after].concat(), numbered("prune", 1..=count), old[after..].concat()].concat()
    })
}

fn scroll(fidele: &Fidele, down: f64) -> Result<()> {
    fidele.run(&format!("scroll 700 300 0 {}", -down))
}

/// Scrolls until a third of the window is over the middle of ten lines that were added after line 40.
fn open_at_added() -> Result<Fidele> {
    let fidele = setup().open()?;
    grow(&fidele, 40, 10)?;
    fidele.open_change(PLUM, HERE)?;
    fidele.expect_line(PLUM, "Line 3", "plum3")?;
    scroll(&fidele, 38.0 * row())?;
    fidele.expect_line(PLUM, "Line 46", "prune6")?;
    Ok(fidele)
}

#[test]
fn a_side_with_fewer_lines_stands_still_while_the_other_goes_by_then_both_go_on_together() -> Result<()> {
    let fidele = open_at_added()?;
    let height = |label: &str| fidele.height_of(PLUM, label);
    let place = height("Old line 41")?;
    let added = height("Line 41")?;
    let title = design("title.height");
    assert!((place - (HERE.y + title + (HERE.height - title) / 3.0)).abs() < 3.0);
    assert!(added < place);
    scroll(&fidele, row())?;
    expect(&(added - row()), || height("Line 41"))?;
    assert_eq!(height("Old line 41")?, place);
    scroll(&fidele, 10.0 * row())?;
    expect_so("the old lines go on", || Ok(height("Old line 41")? < place))?;
    assert_eq!(height("Old line 41")?, height("Line 51")?);
    assert_eq!(height("Old line 50")?, height("Line 60")?);
    Ok(())
}

#[test]
fn a_line_takes_a_comment_where_it_is_drawn_and_the_comment_is_tied_to_it_there() -> Result<()> {
    let fidele = open_at_added()?;
    let [old, now] = ["Old line 45", "Line 55"].map(|label| fidele.height_of(PLUM, label));
    let now = now?;
    assert!(now > old?);
    fidele.click_number(PLUM, "Line 55")?;
    fidele.expect_windows(&[PLUM, "New comment on line 55"])?;
    // It opens beside the place that its thread is drawn from.
    assert_eq!(fidele.window("New comment on line 55")?.bounds.y, now - 8.0);
    Ok(())
}

#[test]
fn a_readers_old_line_is_read_while_the_new_one_in_its_place_is_still_below() -> Result<()> {
    let fidele = setup().env("FIDELE_READS", "1").open()?;
    grow(&fidele, 3, 30)?;
    fidele.open_change(PLUM, HERE)?;
    fidele.expect_line(PLUM, "Line 3", "plum3")?;
    assert!(fidele.lines_of(PLUM, "Line 36")?.is_empty());

    // A line looks read only once it has left the screen.
    within(Duration::from_secs(20), &(), || {
        fidele.run("wait 2500")?;
        scroll(&fidele, 45.0 * row())?;
        fidele.expect_no_line(PLUM, "Old line 6")?;
        scroll(&fidele, -45.0 * row())?;

        within(Duration::from_secs(1), &Some(Some(true)), || {
            Ok(fidele.lines_of(PLUM, "Old line 6")?.first().map(|line| line.checked))
        })
    })?;

    scroll(&fidele, 25.0 * row())?;
    fidele.expect_read(PLUM, "Line 36", false)
}
