//! The JSON document store adapter: the document store port of the documents feature,
//! as the running core uses it.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, PoisonError};

use serde::{Deserialize, Serialize};

use crate::documents::internals::adapters::json_role::JsonRole;
use crate::documents::internals::adapters::old_depths::{OldBlock, flat};
use crate::documents::internals::domain::block::BlockNumber;
use crate::documents::internals::domain::closing::Shut;
use crate::documents::internals::domain::document_name::DocumentName;
use crate::documents::internals::domain::kept_document::{
    KeptBlock, KeptBrought, KeptDocument, is_worth_a_write,
};
use crate::documents::internals::ports::document_store::DocumentStore;
use crate::kernel::hash::Hash;
use crate::platform::adapters::store_file::{StoreFile, StoreKind};
use crate::workspace::{FilePath, NodeMark, Rank};

/// Any change of the shape below needs the next format here, one more field too (see `StoreKind`).
const KIND: StoreKind = StoreKind {
    file: "documents",
    what: "documents",
    format: 9,
    oldest_format_read: 1,
};

/// From this one on no block is under another (see `old_depths`).
const FIRST_FLAT_FORMAT: u64 = 9;

/// The documents in one JSON file, `sorcerer-ide/documents.json` in the Git folder of the working tree. Where
/// there is no Git folder nothing is kept.
///
/// Only one core at a time reads and writes it (see `StoreFile`). Another that serves the same repository
/// starts empty and keeps nothing.
#[derive(Debug)]
pub struct JsonDocumentStore {
    root: PathBuf,
    now: Mutex<Now>,
}

/// What this store knows of its file. As it is by default, nothing is written.
#[derive(Debug, Default)]
struct Now {
    /// The file to write. `None` before the store is read, and when `StoreFile` gives none to write.
    file: Option<StoreFile>,
    last_written: Vec<KeptDocument>,
}

impl JsonDocumentStore {
    /// The store of the repository at `root`. Nothing is looked at before the store is read.
    pub fn of_the_repository_at(root: &Path) -> JsonDocumentStore {
        JsonDocumentStore {
            root: root.to_path_buf(),
            now: Mutex::default(),
        }
    }

    fn now(&self) -> MutexGuard<'_, Now> {
        // A poisoned lock is taken over: what it guards is only changed once a write has ended.
        self.now.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl DocumentStore for JsonDocumentStore {
    fn kept(&self) -> Vec<KeptDocument> {
        let Some(file) = StoreFile::of_the_repository_at(&self.root, KIND) else {
            return Vec::new();
        };
        let (file, documents) = file.read(documents_of);
        let documents = documents.unwrap_or_default();
        *self.now() = Now {
            file,
            last_written: documents.clone(),
        };
        documents
    }

    fn keep(&self, documents: &[KeptDocument], unsaved: &BTreeSet<FilePath>) {
        let mut now = self.now();
        if !is_worth_a_write(&now.last_written, documents, unsaved) {
            return;
        }
        let Some(file) = &mut now.file else {
            return;
        };
        if file.write(&[], &json_of(documents)).is_ok() {
            now.last_written = documents.to_vec();
        }
    }
}

// The shape of the file. A name that is not known is a fault, as it would be gone after the next write.

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct JsonStore {
    format: u64,
    documents: Vec<JsonDocument>,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct JsonDocument {
    name: String,
    next_number: u64,
    blocks: Vec<JsonBlock>,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct JsonBlock {
    number: u64,
    file: String,
    lines: (usize, usize),
    kind: String,
    first_line: String,
    hash: String,
    rank_of_the_hash: usize,
    rank_of_the_label: usize,
    /// Not in a store of format 1, nor of a block that a person added.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    brought: Option<JsonBrought>,
    /// Not in a store of format 1 or 2, nor of a block of the code buffer.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    role: Option<JsonRole>,
    /// In a store of format 5 to 8 alone, for a block with what was under it folded away.
    #[serde(default, skip_serializing)]
    folded: bool,
    /// Not in a store of format 1 to 8, nor of a block that is open.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    closed: bool,
}

/// The agent that brought a block, and why.
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct JsonBrought {
    by: String,
    why: String,
}

impl JsonBrought {
    fn of(brought: &KeptBrought) -> JsonBrought {
        JsonBrought {
            by: brought.by.clone(),
            why: brought.why.clone(),
        }
    }

    fn kept(self) -> KeptBrought {
        KeptBrought {
            by: self.by,
            why: self.why,
        }
    }
}

fn json_of(documents: &[KeptDocument]) -> Vec<u8> {
    let store = JsonStore {
        format: KIND.format,
        documents: documents.iter().map(JsonDocument::of).collect(),
    };
    serde_json::to_vec(&store).expect("names, numbers and lists are always JSON")
}

/// The documents that `store` says, or what is wrong with them.
fn documents_of(store: JsonStore) -> Result<Vec<KeptDocument>, String> {
    let documents = store.documents.into_iter();
    let documents = documents.map(|document| document.kept(store.format));
    let documents: Vec<KeptDocument> = documents.collect::<Result<_, _>>()?;
    let names: BTreeSet<&DocumentName> = documents.iter().map(|document| &document.name).collect();
    if names.len() < documents.len() {
        return Err("two documents have one name".to_string());
    }
    Ok(documents)
}

/// The blocks of a store of that `format`, or what is wrong with one.
fn blocks_of(blocks: Vec<JsonBlock>, format: u64) -> Result<Vec<KeptBlock>, String> {
    let blocks = blocks.into_iter();
    if format >= FIRST_FLAT_FORMAT {
        return blocks.map(JsonBlock::kept).collect();
    }
    let old = blocks.map(JsonBlock::kept_by_an_older_core);
    Ok(flat(old.collect::<Result<_, _>>()?))
}

impl JsonDocument {
    fn of(document: &KeptDocument) -> JsonDocument {
        JsonDocument {
            name: document.name.to_string(),
            next_number: document.next_number.0,
            blocks: document.blocks.iter().map(JsonBlock::of).collect(),
        }
    }

    fn kept(self, format: u64) -> Result<KeptDocument, String> {
        let name = DocumentName::new(&self.name)
            .map_err(|_| format!("`{}` is not a document name", self.name))?;
        let document = KeptDocument {
            name,
            next_number: BlockNumber(self.next_number),
            blocks: blocks_of(self.blocks, format)?,
        };
        if document.uses_each_number_once() {
            Ok(document)
        } else {
            Err(format!(
                "in `{}` two blocks have one number, or the next one is taken",
                document.name
            ))
        }
    }
}

impl JsonBlock {
    fn of(block: &KeptBlock) -> JsonBlock {
        JsonBlock {
            number: block.number.0,
            file: block.file.to_string(),
            lines: block.lines,
            kind: block.mark.kind.clone(),
            first_line: block.mark.first_line.clone(),
            hash: block.mark.hash.to_string(),
            rank_of_the_hash: block.mark.rank.of_the_hash,
            rank_of_the_label: block.mark.rank.of_the_label,
            brought: block.brought.as_ref().map(JsonBrought::of),
            role: block.role.as_ref().map(JsonRole::of),
            folded: false,
            closed: block.shut == Shut::Closed,
        }
    }

    fn kept(self) -> Result<KeptBlock, String> {
        let file = FilePath::new(&self.file)
            .map_err(|_| format!("`{}` is not a path in the repository", self.file))?;
        let hash = Hash::from_digits(&self.hash)
            .ok_or_else(|| format!("`{}` is not a hash", self.hash))?;
        Ok(KeptBlock {
            number: BlockNumber(self.number),
            file,
            lines: self.lines,
            mark: NodeMark {
                kind: self.kind,
                first_line: self.first_line,
                hash,
                rank: Rank {
                    of_the_hash: self.rank_of_the_hash,
                    of_the_label: self.rank_of_the_label,
                },
            },
            brought: self.brought.map(JsonBrought::kept),
            role: self.role.map(JsonRole::kept).transpose()?,
            shut: if self.closed || self.folded {
                Shut::Closed
            } else {
                Shut::Open
            },
        })
    }

    /// The block as a store had it that had depths.
    fn kept_by_an_older_core(self) -> Result<OldBlock, String> {
        let role = self.role.as_ref();
        Ok(OldBlock {
            depth: role.map_or(0, JsonRole::old_depth),
            goes_on_from_above: role.is_some_and(JsonRole::went_on_from_above),
            block: self.kept()?,
        })
    }
}
