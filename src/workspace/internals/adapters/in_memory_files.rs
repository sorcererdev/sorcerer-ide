//! The in-memory files: the test double of the files port of the workspace feature.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Mutex, PoisonError};

use crate::workspace::internals::domain::file_path::{FilePath, Spelling};
use crate::workspace::internals::ports::files::Files;

/// Files kept in a map in memory, by path, so a test that uses them is fast, deterministic and
/// isolated: it touches no disk, network or clock, and shares nothing with another test. A test
/// also changes the map itself, through `TestDisk`, to play a change made outside the core.
#[derive(Debug, Default)]
pub struct InMemoryFiles {
    files: Mutex<BTreeMap<String, Vec<u8>>>,
    /// The paths whose reading panics, to play a fault in the core.
    panicking: Mutex<BTreeSet<String>>,
}

impl InMemoryFiles {
    /// Puts `bytes` at `path`, in place of what was there.
    pub fn write_bytes(&self, path: &str, bytes: &[u8]) {
        self.files().insert(path.to_string(), bytes.to_vec());
    }

    /// Takes away the file at `path`, if there is one.
    pub fn delete(&self, path: &str) {
        self.files().remove(path);
    }

    /// The bytes at `path`, or `None` when there is no file there.
    pub fn bytes(&self, path: &str) -> Option<Vec<u8>> {
        self.files().get(path).cloned()
    }

    /// From now on `read` of `path` panics.
    pub fn panic_when_read(&self, path: &str) {
        let mut panicking = self
            .panicking
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        panicking.insert(path.to_string());
    }

    fn reading_panics(&self, path: &str) -> bool {
        let panicking = self
            .panicking
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        panicking.contains(path)
    }

    fn files(&self) -> std::sync::MutexGuard<'_, BTreeMap<String, Vec<u8>>> {
        // A poisoned lock is taken over: a test that panicked has failed already.
        self.files.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl Files for InMemoryFiles {
    /// The map has no links and keeps case, so a file's own spelling is the path it is kept at.
    fn spelling(&self, file: &FilePath) -> Result<Spelling, String> {
        Ok(match self.bytes(file.as_str()) {
            Some(_) => Spelling::Under(file.as_str().to_string()),
            None => Spelling::Nothing,
        })
    }

    fn read(&self, file: &FilePath) -> Result<Option<Vec<u8>>, String> {
        assert!(
            !self.reading_panics(file.as_str()),
            "a read of {} was set to panic",
            file.as_str()
        );
        Ok(self.bytes(file.as_str()))
    }

    fn write(&self, file: &FilePath, bytes: &[u8]) -> Result<(), String> {
        self.write_bytes(file.as_str(), bytes);
        Ok(())
    }
}
