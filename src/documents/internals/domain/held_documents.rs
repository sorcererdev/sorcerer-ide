//! The documents, by name, behind the feature's own lock.

use std::collections::BTreeMap;
use std::sync::{Mutex, MutexGuard, PoisonError};

use super::document::Document;
use super::document_name::DocumentName;
use super::refusal::DocumentsRefusal;

/// Every document opened, by name, behind one lock.
///
/// The lock is held while a command or a query reads the workspace for a document, so a block is
/// never added between the check that it overlaps nothing and its place in the list. It is
/// always taken before the workspace's lock, never the other way round, so the two cannot wait
/// on each other.
#[derive(Debug, Default)]
pub struct HeldDocuments {
    held: Mutex<BTreeMap<DocumentName, Document>>,
}

impl HeldDocuments {
    /// The documents of a core that has just started: one empty document, `main`, the one there is
    /// for now (spec 5.4). Any other name is `NoSuchDocument` until it is opened.
    pub fn starting_with_main() -> Self {
        let held = Self::default();
        held.open(&DocumentName::main());
        held
    }

    /// Makes `name` an empty document when there is none of that name. A document that is
    /// there keeps its blocks.
    pub fn open(&self, name: &DocumentName) {
        self.locked().entry(name.clone()).or_default();
    }

    /// What `read` gives for the document `name`, the lock held while it runs. Refused as
    /// `NoSuchDocument` when no document of that name was opened.
    pub fn read<T>(
        &self,
        name: &DocumentName,
        read: impl FnOnce(&Document) -> Result<T, DocumentsRefusal>,
    ) -> Result<T, DocumentsRefusal> {
        let held = self.locked();
        read(held.get(name).ok_or_else(|| no_such_document(name))?)
    }

    /// Puts the document that `change` makes of the document `name` in its place, the lock held
    /// while it runs, and gives what else `change` gave. Nothing changes when `change` is
    /// refused, or when no document of that name was opened.
    pub fn change<T>(
        &self,
        name: &DocumentName,
        change: impl FnOnce(&Document) -> Result<(Document, T), DocumentsRefusal>,
    ) -> Result<T, DocumentsRefusal> {
        let mut held = self.locked();
        let document = held.get(name).ok_or_else(|| no_such_document(name))?;
        let (changed, outcome) = change(document)?;
        held.insert(name.clone(), changed);
        Ok(outcome)
    }

    /// A poisoned lock is taken over: a panic while holding it leaves the documents whole, as
    /// each change puts one whole document in place of another.
    fn locked(&self) -> MutexGuard<'_, BTreeMap<DocumentName, Document>> {
        self.held.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

fn no_such_document(name: &DocumentName) -> DocumentsRefusal {
    DocumentsRefusal::NoSuchDocument { name: name.clone() }
}
