//! The JSON document store adapter: the document store port of the documents feature,
//! as the running core uses it.

use std::collections::BTreeSet;
use std::fs::File;
use std::io::{ErrorKind, Write};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, PoisonError};

use serde::{Deserialize, Serialize};

use crate::documents::internals::adapters::git_folder::git_folder;
use crate::documents::internals::domain::block::BlockNumber;
use crate::documents::internals::domain::document_name::DocumentName;
use crate::documents::internals::domain::kept_document::{
    KeptBlock, KeptDocument, is_worth_a_write,
};
use crate::documents::internals::ports::document_store::DocumentStore;
use crate::kernel::hash::Hash;
use crate::workspace::{FilePath, NodeMark, Rank};

/// The format that this core writes, and the only one it reads.
const FORMAT: u64 = 1;

/// The documents in one JSON file, `sorcerer-ide/documents.json` in the Git folder of the working tree: Git
/// does not track it, and it is there after a restart of the machine. Where there is no Git folder nothing
/// is kept.
///
/// It is written as a second file beside it, which is then renamed over it. So a write that is cut off, as
/// by a crash or a full disk, leaves the documents as they were kept before.
///
/// What goes wrong is said on standard error.
#[derive(Debug)]
pub struct JsonDocumentStore {
    root: PathBuf,
    now: Mutex<Now>,
}

/// What this store knows of its file. As it is by default, nothing is written.
#[derive(Debug, Default)]
struct Now {
    /// The file to write. `None` before the store is read, when there is no Git folder, and when the file
    /// could neither be read nor set aside: it is somebody's only copy then.
    file: Option<PathBuf>,
    last_written: Vec<KeptDocument>,
    /// Whether the last write failed. The person was told, and is not told again until one succeeds.
    is_failing: bool,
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
        let Some(folder) = git_folder(&self.root) else {
            return Vec::new();
        };
        let file = folder.join("sorcerer-ide").join("documents.json");
        let (file, documents) = match read(&file) {
            Ok(documents) => (Some(file), documents),
            Err(reason) => (set_aside(file, &reason), Vec::new()),
        };
        *self.now() = Now {
            file,
            last_written: documents.clone(),
            is_failing: false,
        };
        documents
    }

    fn keep(&self, documents: &[KeptDocument]) {
        let mut now = self.now();
        let Some(file) = &now.file else {
            return;
        };
        if !is_worth_a_write(&now.last_written, documents) {
            return;
        }
        match write(file, documents) {
            Ok(()) => {
                now.last_written = documents.to_vec();
                now.is_failing = false;
            }
            Err(reason) => {
                if !now.is_failing {
                    report(&not_kept_text(&reason));
                }
                now.is_failing = true;
            }
        }
    }
}

/// The documents in `file`, none when it is not there, or why it cannot be read.
fn read(file: &Path) -> Result<Vec<KeptDocument>, String> {
    match std::fs::read(file) {
        Ok(bytes) => documents_in(&bytes),
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(Vec::new()),
        Err(error) => Err(error.to_string()),
    }
}

/// Renames `file`, which cannot be read, in place of one that was set aside before. Gives it as the file to
/// write from now on, or `None` when it could not be renamed and so must stay as it is.
fn set_aside(file: PathBuf, reason: &str) -> Option<PathBuf> {
    let aside = file.with_file_name("documents.json.unreadable");
    match std::fs::rename(&file, &aside) {
        Ok(()) => {
            report(&set_aside_text(&aside, reason));
            Some(file)
        }
        Err(error) => {
            report(&left_there_text(&file, reason, &error));
            None
        }
    }
}

/// Puts `documents` in `file`, whole or not at all. The second file is on the disk before it is renamed, or
/// a power cut could leave an empty one in its place. It is closed before that, as Windows may refuse to
/// rename a file that is open; the rename itself replaces what is there on every system.
fn write(file: &Path, documents: &[KeptDocument]) -> Result<(), String> {
    let temporary = file.with_file_name("documents.json.tmp");
    let written = make_the_folder_of(file)
        .and_then(|()| write_synced(&temporary, &json_of(documents)))
        .and_then(|()| std::fs::rename(&temporary, file));
    written.map_err(|error| {
        // Best effort: one that is left behind is replaced by the next write.
        let _ = std::fs::remove_file(&temporary);
        error.to_string()
    })
}

fn make_the_folder_of(file: &Path) -> std::io::Result<()> {
    file.parent().map_or(Ok(()), std::fs::create_dir_all)
}

fn write_synced(file: &Path, bytes: &[u8]) -> std::io::Result<()> {
    let mut written = File::create(file)?;
    written.write_all(bytes)?;
    written.sync_all()
}

/// Says `text` on standard error. When that is closed nobody can be told, which is no reason for the core
/// to stop: `eprintln!` would panic.
fn report(text: &str) {
    let _ = writeln!(std::io::stderr(), "{text}");
}

fn set_aside_text(aside: &Path, reason: &str) -> String {
    format!(
        "the kept documents could not be read and were set aside as {}: {reason}. The documents start empty.",
        aside.display()
    )
}

fn left_there_text(file: &Path, reason: &str, error: &std::io::Error) -> String {
    format!(
        "the kept documents in {} could not be read: {reason}. They could not be set aside either: {error}. \
         The documents start empty, and nothing is kept until the core is started again.",
        file.display()
    )
}

fn not_kept_text(reason: &str) -> String {
    format!("the documents could not be kept: {reason}.")
}

// The shape of the file. A name that is not known is a fault, as it would be gone after the next write.

/// All that is read of a file before its format is known.
#[derive(Deserialize)]
struct AnyFormat {
    format: u64,
}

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
}

fn json_of(documents: &[KeptDocument]) -> Vec<u8> {
    let store = JsonStore {
        format: FORMAT,
        documents: documents.iter().map(JsonDocument::of).collect(),
    };
    serde_json::to_vec(&store).expect("names, numbers and lists are always JSON")
}

/// The documents that `bytes` say, or what is wrong with them.
fn documents_in(bytes: &[u8]) -> Result<Vec<KeptDocument>, String> {
    let any: AnyFormat = serde_json::from_slice(bytes).map_err(|error| error.to_string())?;
    if any.format != FORMAT {
        return Err(format!(
            "it has the format {}, and this core reads the format {FORMAT}",
            any.format
        ));
    }
    let store: JsonStore = serde_json::from_slice(bytes).map_err(|error| error.to_string())?;
    let documents = store.documents.into_iter().map(JsonDocument::kept);
    let documents: Vec<KeptDocument> = documents.collect::<Result<_, _>>()?;
    let names: BTreeSet<&DocumentName> = documents.iter().map(|document| &document.name).collect();
    if names.len() < documents.len() {
        return Err("two documents have one name".to_string());
    }
    Ok(documents)
}

impl JsonDocument {
    fn of(document: &KeptDocument) -> JsonDocument {
        JsonDocument {
            name: document.name.to_string(),
            next_number: document.next_number.0,
            blocks: document.blocks.iter().map(JsonBlock::of).collect(),
        }
    }

    fn kept(self) -> Result<KeptDocument, String> {
        let name = DocumentName::new(&self.name)
            .map_err(|_| format!("`{}` is not a document name", self.name))?;
        let blocks = self.blocks.into_iter().map(JsonBlock::kept);
        let document = KeptDocument {
            name,
            next_number: BlockNumber(self.next_number),
            blocks: blocks.collect::<Result<_, _>>()?,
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
        })
    }
}
