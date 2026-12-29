//! The lock of the document store, which knows whether the store was read.

use std::sync::{Mutex, MutexGuard, PoisonError};

/// Held by whoever reads or writes the document store, one at a time. It is taken before the documents'
/// lock and never while that is held, so no key waits for the disk.
///
/// Nothing is written before the store was read. So a core cannot put its empty documents in place of kept
/// ones that it has not seen yet, and a program that never reads the store never writes it.
#[derive(Debug, Default)]
pub struct StoreLock(Mutex<Store>);

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Store {
    #[default]
    NotRead,
    Read,
}

impl StoreLock {
    /// Does `read` unless the store was read before. When it gives an error the store still counts as not
    /// read.
    pub fn read_once<E>(&self, read: impl FnOnce() -> Result<(), E>) -> Result<(), E> {
        let mut store = self.locked();
        if *store == Store::NotRead {
            read()?;
            *store = Store::Read;
        }
        Ok(())
    }

    /// Does `write` if the store was read, and nothing otherwise.
    pub fn once_read(&self, write: impl FnOnce()) {
        let store = self.locked();
        if *store == Store::Read {
            write();
        }
    }

    fn locked(&self) -> MutexGuard<'_, Store> {
        // A poisoned lock is taken over: a read that panicked has left it at `NotRead`.
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
}
