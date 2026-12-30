//! The last few answers that never change.

use anyhow::Result;
use std::collections::VecDeque;
use std::sync::{Arc, Mutex};

type Slot<V> = Arc<Mutex<Option<V>>>;

/// Those who ask for the same at once wait for one answer; a failure isn't kept.
pub struct Cache<K, V> {
    capacity: usize,
    /// The one asked for last is at the back.
    slots: Mutex<VecDeque<(K, Slot<V>)>>,
}

impl<K: Clone + PartialEq, V: Clone> Cache<K, V> {
    pub fn of(capacity: usize) -> Self {
        Self { capacity, slots: Mutex::default() }
    }

    pub fn get(&self, key: &K, make: impl FnOnce() -> Result<V>) -> Result<V> {
        let slot = self.slot(key);
        let mut kept = slot.lock().unwrap();

        if let Some(value) = &*kept {
            return Ok(value.clone());
        }

        let value = make()?;
        *kept = Some(value.clone());
        Ok(value)
    }

    fn slot(&self, key: &K) -> Slot<V> {
        let mut slots = self.slots.lock().unwrap();
        let at = slots.iter().position(|(each, _)| each == key);
        let (_, slot) = at.and_then(|at| slots.remove(at)).unwrap_or_else(|| (key.clone(), Slot::default()));

        if slots.len() == self.capacity {
            slots.pop_front();
        }

        slots.push_back((key.clone(), slot.clone()));
        slot
    }
}
