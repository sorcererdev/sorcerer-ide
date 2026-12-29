//! The in-memory document store: the test double of the document store port of the
//! documents feature.

use std::collections::BTreeSet;
use std::sync::{Mutex, MutexGuard, PoisonError};

use crate::documents::internals::domain::kept_document::{KeptDocument, is_worth_a_write};
use crate::documents::internals::ports::document_store::DocumentStore;
use crate::workspace::FilePath;

/// A document store that keeps everything in memory, so a test that uses it is fast,
/// deterministic and isolated: it touches no disk, network or clock, and shares nothing with
/// another test.
#[derive(Debug, Default)]
pub struct InMemoryDocumentStore {
    written: Mutex<Written>,
}

#[derive(Debug, Default)]
struct Written {
    documents: Vec<KeptDocument>,
    times: usize,
}

impl InMemoryDocumentStore {
    /// How often documents were written.
    pub fn writes(&self) -> usize {
        self.written().times
    }

    fn written(&self) -> MutexGuard<'_, Written> {
        // A poisoned lock is taken over: a test that panicked has failed already.
        self.written.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl DocumentStore for InMemoryDocumentStore {
    fn kept(&self) -> Vec<KeptDocument> {
        self.written().documents.clone()
    }

    fn keep(&self, documents: &[KeptDocument], unsaved: &BTreeSet<FilePath>) {
        let mut written = self.written();
        if is_worth_a_write(&written.documents, documents, unsaved) {
            *written = Written {
                documents: documents.to_vec(),
                times: written.times + 1,
            };
        }
    }
}
