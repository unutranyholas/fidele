//! What the code under each link read when the doc was saved: a later change to it makes the link stale.

use super::Link;
use crate::checkout::Checkout;
use crate::docs::doc::Offset;
use crate::reading::text_version;
use anyhow::{Context as _, Result};
use indexmap::IndexMap;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Mutex;

#[derive(Serialize, Deserialize)]
struct Snapshot {
    /// Names the doc's text.
    source: String,
    /// By the link's key.
    links: IndexMap<String, String>,
}

pub struct Snapshots {
    folder: PathBuf,
    /// Held from reading a snapshot to writing it: the list of docs and a page may read one doc at once.
    comparing: Mutex<()>,
}

impl Snapshots {
    /// They lie out of the docs' folder: writing them must not look like a change to a doc.
    pub fn of(checkout: &Checkout) -> Self {
        Self { folder: checkout.notes().join("snapshots"), comparing: Mutex::default() }
    }

    /// The old text of links whose code reads differently now. The first read after a save records the code, later ones
    /// compare with it.
    pub fn stale(&self, name: &str, doc: &str, links: &[Link]) -> Result<HashMap<Offset, String>> {
        let _comparing = self.comparing.lock().unwrap();
        let source = text_version(doc);
        let found = links.iter().filter_map(|link| Some((link, link.text.as_ref()?)));

        let Some(saved) = self.load(name)?.filter(|saved| saved.source == source) else {
            let links = found.map(|(link, text)| (link.key.clone(), text.clone())).collect();
            self.save(name, &Snapshot { source, links })?;
            return Ok(HashMap::new());
        };

        let changed = found.filter_map(|(link, text)| {
            let before = saved.links.get(&link.key).filter(|before| *before != text)?;
            Some((link.offset, before.clone()))
        });

        Ok(changed.collect())
    }

    fn load(&self, name: &str) -> Result<Option<Snapshot>> {
        let file = self.folder.join(format!("{name}.json"));

        if !file.exists() {
            return Ok(None);
        }

        let text = std::fs::read_to_string(&file)?;
        serde_json::from_str(&text).with_context(|| format!("snapshots/{name}.json can't be read"))
    }

    /// The file is swapped whole: the command line may read and write it at the same moment.
    fn save(&self, name: &str, snapshot: &Snapshot) -> Result<()> {
        std::fs::create_dir_all(&self.folder)?;
        let next = self.folder.join(format!(".{name}.{}.next", std::process::id()));
        std::fs::write(&next, serde_json::to_string(snapshot)?)?;
        std::fs::rename(next, self.folder.join(format!("{name}.json")))?;
        Ok(())
    }
}
