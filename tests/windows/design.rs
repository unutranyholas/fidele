use crate::fidele::{Fidele, design, expect, whole_design};
use anyhow::Result;
use serde_json::json;
use std::fs;

#[test]
fn an_open_window_takes_a_saved_design_and_keeps_it_when_the_next_one_has_a_mistake() -> Result<()> {
    let fidele = Fidele::open()?;
    let save = |text: &str| fs::write(fidele.themes().join("design.json"), text);
    let tab = || Ok(fidele.one(r#"role:tab label:"Files""#)?.bounds.height);

    let with_tab = |height: f64| {
        let mut changed = whole_design();
        changed["sidebar"]["tab"] = json!(height);
        changed.to_string()
    };

    expect(&design("sidebar.tab"), tab)?;
    save(&with_tab(48.0))?;
    expect(&48.0, tab)?;
    save("{")?;
    fidele.run("wait 500")?;
    assert_eq!(tab()?, 48.0);
    save(&with_tab(56.0))?;
    expect(&56.0, tab)
}
