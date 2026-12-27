//! Work on a background thread whose result is polled by the interface.

use std::sync::mpsc::{channel, Receiver, TryRecvError};

pub struct Job<T>(Receiver<T>);

impl<T: Send + 'static> Job<T> {
    pub fn spawn(work: impl FnOnce() -> T + Send + 'static) -> Self {
        let (tx, rx) = channel();
        std::thread::spawn(move || {
            let _ = tx.send(work());
        });
        Self(rx)
    }

    /// `None` while running; `Some(None)` if the worker panicked.
    pub fn poll(&self) -> Option<Option<T>> {
        match self.0.try_recv() {
            Ok(value) => Some(Some(value)),
            Err(TryRecvError::Empty) => None,
            Err(TryRecvError::Disconnected) => Some(None),
        }
    }
}
