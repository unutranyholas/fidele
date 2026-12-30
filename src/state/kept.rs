//! What is remembered between runs, one file for each checkout and one for the app.

use serde::{Serialize, de::DeserializeOwned};
use serde_json::{Map, Value};
use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Rc;

#[derive(Clone)]
pub struct Kept(Rc<Inner>);

struct Inner {
    file: PathBuf,
    values: RefCell<Map<String, Value>>,
}

impl Kept {
    pub fn of(root: &str) -> Self {
        Self::named(&root.replace(['/', ':'], "%"))
    }

    /// `FIDELE_DATA` puts the files elsewhere, for tests.
    pub fn named(name: &str) -> Self {
        let folder = std::env::var_os("FIDELE_DATA").map(PathBuf::from).unwrap_or_else(|| {
            let home = std::env::home_dir().unwrap_or_default();
            home.join(".code-harness/native-data")
        });

        Self::in_file(folder.join(format!("{name}.json")))
    }

    fn in_file(file: PathBuf) -> Self {
        let values = std::fs::read(&file).ok().and_then(|text| serde_json::from_slice(&text).ok());
        Self(Rc::new(Inner { file, values: RefCell::new(values.unwrap_or_default()) }))
    }

    pub fn get<T: DeserializeOwned>(&self, name: &str) -> Option<T> {
        serde_json::from_value(self.0.values.borrow().get(name)?.clone()).ok()
    }

    pub fn set(&self, name: &str, value: &impl Serialize) {
        if let Err(error) = self.write(name, value) {
            eprintln!("{name} can't be remembered: {error:#}");
        }
    }

    fn write(&self, name: &str, value: &impl Serialize) -> anyhow::Result<()> {
        let value = serde_json::to_value(value)?;
        let mut values = self.0.values.borrow_mut();

        if values.get(name) == Some(&value) {
            return Ok(());
        }

        values.insert(name.to_owned(), value);
        let text = serde_json::to_vec(&*values)?;

        if let Some(folder) = self.0.file.parent() {
            std::fs::create_dir_all(folder)?;
        }

        // Written beside and moved, so that a stop in the middle leaves the old file.
        let beside = self.0.file.with_extension("new");
        std::fs::write(&beside, text)?;
        Ok(std::fs::rename(beside, &self.0.file)?)
    }
}

#[cfg(test)]
mod tests {
    use super::Kept;

    #[test]
    fn what_was_set_is_there_in_the_next_run() -> anyhow::Result<()> {
        let folder = tempfile::tempdir()?;
        let file = folder.path().join("deep/checkout.json");
        Kept::in_file(file.clone()).set("width", &300);
        let kept = Kept::in_file(file);

        assert_eq!(kept.get::<u32>("width"), Some(300));
        assert_eq!(kept.get::<u32>("height"), None);
        assert_eq!(kept.get::<Vec<String>>("width"), None);
        Ok(())
    }
}
