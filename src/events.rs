//! What changed, for the windows that show it.

use crate::api::Event;
use futures::channel::mpsc::UnboundedSender;
use std::sync::Mutex;

#[derive(Default)]
pub struct Events {
    listeners: Mutex<Vec<UnboundedSender<Event>>>,
}

impl Events {
    /// Everything from now on, for as long as there is a receiver.
    pub fn tell_to(&self, listener: UnboundedSender<Event>) {
        self.listeners.lock().unwrap().push(listener);
    }

    /// Gives how many were told.
    pub fn publish(&self, event: &Event) -> usize {
        let mut listeners = self.listeners.lock().unwrap();
        listeners.retain(|listener| listener.unbounded_send(event.clone()).is_ok());
        listeners.len()
    }
}
