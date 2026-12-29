//! The JSON document store adapter: the document store port of the documents feature,
//! as the running core uses it.

use std::collections::BTreeSet;
use std::fs::{File, TryLockError};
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
///
/// Any change of the shape below needs the next number here, one more field too. A core reads no name that it
/// does not know. It would set aside, as unreadable, a store that has one more field and the number it knows,
/// where it leaves one of a later number as it is.
const FORMAT: u64 = 1;

/// The documents in one JSON file, `sorcerer-ide/documents.json` in the Git folder of the working tree: Git
/// does not track it, and it is there after a restart of the machine. Where there is no Git folder nothing
/// is kept.
///
/// It is written as a second file beside it, which is then renamed over it. So a write that is cut off, as
/// by a crash or a full disk, leaves the documents as they were kept before.
///
/// Only one core at a time reads and writes it (see `OwnFile`). Another that serves the same repository
/// starts empty and keeps nothing.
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
    /// The file to write. `None` before the store is read, when there is no Git folder, when the file is
    /// not this core's own, and when it could neither be read nor set aside: it is somebody's only copy
    /// then. `None` too for a store of a newer core.
    file: Option<OwnFile>,
    last_written: Vec<KeptDocument>,
    /// Whether the last write failed. The person was told, and is not told again until one succeeds.
    is_failing: bool,
}

/// The file of the documents while this core alone may read and write it.
///
/// Two cores can serve one repository, as when two shells have other folders for their sockets. Each would
/// write the whole store from its own memory, and the blocks of the other would be gone. So the first one
/// takes the lock of `documents.lock`, beside the file, for as long as this is there. The system lets the
/// lock go when the core ends, also when it is killed. The lock's file stays.
#[derive(Debug)]
struct OwnFile {
    path: PathBuf,
    _lock: File,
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
        let Some(file) = folder_of_the_store(&self.root).and_then(OwnFile::in_folder) else {
            return Vec::new();
        };
        let (file, documents) = match read(&file.path) {
            Ok(documents) => (Some(file), documents),
            Err(NotRead::OfALaterFormat(format)) => {
                report(&of_a_newer_core_text(&file.path, format));
                (None, Vec::new())
            }
            Err(NotRead::Unreadable(reason)) => (set_aside(file, &reason), Vec::new()),
        };
        *self.now() = Now {
            file,
            last_written: documents.clone(),
            is_failing: false,
        };
        documents
    }

    fn keep(&self, documents: &[KeptDocument], unsaved: &BTreeSet<FilePath>) {
        let mut now = self.now();
        let Some(file) = &now.file else {
            return;
        };
        if !is_worth_a_write(&now.last_written, documents, unsaved) {
            return;
        }
        match write(&file.path, documents) {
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

/// The folder of the store of the repository at `root`. When its `.git` leads nowhere that is said, and
/// there is none.
fn folder_of_the_store(root: &Path) -> Option<PathBuf> {
    match git_folder(root) {
        Ok(folder) => folder.map(|folder| folder.join("sorcerer-ide")),
        Err(reason) => {
            report(&leads_nowhere_text(root, &reason));
            None
        }
    }
}

impl OwnFile {
    /// The file in `folder`, which is made if it is not there. When another core has the lock, or it
    /// cannot be tried, that is said and there is none.
    fn in_folder(folder: PathBuf) -> Option<OwnFile> {
        match locked(&folder) {
            Ok(lock) => Some(OwnFile {
                path: folder.join("documents.json"),
                _lock: lock,
            }),
            Err(TryLockError::WouldBlock) => {
                report(&another_core_text());
                None
            }
            Err(TryLockError::Error(error)) => {
                report(&lock_not_tried_text(&folder, &error));
                None
            }
        }
    }
}

/// The lock's file in `folder`, locked for as long as it stays open.
fn locked(folder: &Path) -> Result<File, TryLockError> {
    let opened = std::fs::create_dir_all(folder).and_then(|()| {
        let mut options = File::options();
        options.write(true).create(true).truncate(false);
        options.open(folder.join("documents.lock"))
    });
    let lock = opened.map_err(TryLockError::Error)?;
    lock.try_lock()?;
    Ok(lock)
}

/// The documents in `file`, none when it is not there, or why it cannot be read.
fn read(file: &Path) -> Result<Vec<KeptDocument>, NotRead> {
    match std::fs::read(file) {
        Ok(bytes) => documents_in(&bytes),
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(Vec::new()),
        Err(error) => Err(NotRead::Unreadable(error.to_string())),
    }
}

/// Why the documents in a file were not read.
enum NotRead {
    /// A newer core wrote them, in this format. They are whole, and that core reads them.
    OfALaterFormat(u64),
    /// What is wrong with them.
    Unreadable(String),
}

impl From<String> for NotRead {
    fn from(reason: String) -> NotRead {
        NotRead::Unreadable(reason)
    }
}

impl From<serde_json::Error> for NotRead {
    fn from(error: serde_json::Error) -> NotRead {
        NotRead::Unreadable(error.to_string())
    }
}

/// Renames `file`, which cannot be read, to a name that nothing has yet. Gives it as the file to write
/// from now on, or `None` when it could not be renamed and so must stay as it is.
fn set_aside(file: OwnFile, reason: &str) -> Option<OwnFile> {
    let aside = free_name_beside(&file.path);
    match std::fs::rename(&file.path, &aside) {
        Ok(()) => {
            report(&set_aside_text(&aside, reason));
            Some(file)
        }
        Err(error) => {
            report(&left_there_text(&file.path, reason, &error));
            None
        }
    }
}

/// `documents.json.unreadable` beside `file`, or `.unreadable-2`, `.unreadable-3` and so on when stores were
/// set aside before. Each of those may be somebody's only copy.
fn free_name_beside(file: &Path) -> PathBuf {
    let first = file.with_file_name("documents.json.unreadable");
    let next =
        (2..).map(|number| file.with_file_name(format!("documents.json.unreadable-{number}")));
    let is_free = |name: &PathBuf| std::fs::symlink_metadata(name).is_err();
    let mut names = std::iter::once(first).chain(next);
    names
        .find(is_free)
        .expect("there is always one more number")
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

fn of_a_newer_core_text(file: &Path, format: u64) -> String {
    format!(
        "the kept documents in {} are of a newer core: they have the format {format}, and this core reads \
         the format {FORMAT}. They are left as they are. The documents start empty, and this core does not \
         keep them.",
        file.display()
    )
}

fn not_kept_text(reason: &str) -> String {
    format!("the documents could not be kept: {reason}.")
}

fn leads_nowhere_text(root: &Path, reason: &str) -> String {
    format!(
        "the documents are not kept: {} leads to no Git folder: {reason}.",
        root.join(".git").display()
    )
}

fn another_core_text() -> String {
    "the documents are kept by another core that serves this repository, so this one does not keep its \
     own."
        .to_string()
}

fn lock_not_tried_text(folder: &Path, error: &std::io::Error) -> String {
    format!(
        "the kept documents in {} could not be locked: {error}. The documents start empty, and nothing is \
         kept until the core is started again.",
        folder.display()
    )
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
fn documents_in(bytes: &[u8]) -> Result<Vec<KeptDocument>, NotRead> {
    let any: AnyFormat = serde_json::from_slice(bytes)?;
    if any.format > FORMAT {
        return Err(NotRead::OfALaterFormat(any.format));
    }
    if any.format < FORMAT {
        return Err(NotRead::Unreadable(format!(
            "it has the format {}, and this core reads the format {FORMAT}",
            any.format
        )));
    }
    let store: JsonStore = serde_json::from_slice(bytes)?;
    Ok(documents_of(store)?)
}

fn documents_of(store: JsonStore) -> Result<Vec<KeptDocument>, String> {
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
