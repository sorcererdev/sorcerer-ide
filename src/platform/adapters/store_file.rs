//! One JSON file in which the core keeps something of its own between two runs, for the stores of the features.

use std::fs::{File, TryLockError};
use std::io::{ErrorKind, Write};
use std::path::{Path, PathBuf};

use serde::Deserialize;
use serde::de::DeserializeOwned;

use crate::platform::adapters::git_folder::git_folder;

/// Which file it is, and how it is called in what is said to the person.
#[derive(Clone, Copy, Debug)]
pub struct StoreKind {
    /// `documents` for `documents.json` and its lock `documents.lock`.
    pub file: &'static str,
    /// What is in it, in the plural: `documents`, as in "the kept documents could not be read".
    pub what: &'static str,
    /// The format that this core writes, and the last one it reads.
    ///
    /// Any change of the shape needs the next number, one more field too. A core reads no name that it does not know. It
    /// would set aside, as unreadable, a store that has one more field and the number it knows, where it leaves one of a
    /// later number as it is.
    pub format: u64,
    /// The first format that it reads still: 1 for a store of format 2 that only has one more member, which may be left out.
    /// Such a store is written as `format` at the next change.
    pub oldest_format_read: u64,
}

/// A store's file while this core alone may read and write it: `sorcerer-ide/documents.json` in the Git folder of the
/// working tree. Git does not track it, and it is there after a restart of the machine.
///
/// It is written as a second file beside it, which is then renamed over it. So a write that is cut off, as by a crash or
/// a full disk, leaves what was kept before.
///
/// Two cores can serve one repository, as when two shells have other folders for their sockets. Each would write the
/// whole store from its own memory, and what the other kept would be gone. So the first one takes the lock of
/// `documents.lock`, beside the file, for as long as this is there. The system lets the lock go when the core ends, also
/// when it is killed. The lock's file stays.
///
/// What goes wrong is said on standard error.
#[derive(Debug)]
pub struct StoreFile {
    kind: StoreKind,
    path: PathBuf,
    /// Whether the last write failed. The person was told, and is not told again until one succeeds.
    is_failing: bool,
    _lock: File,
}

/// A write that failed. The person was told why.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NotKept;

impl StoreFile {
    /// The file of the repository at `root`. There is none where there is no Git folder. When its `.git` leads nowhere,
    /// when another core has the lock and when the lock cannot be tried, that is said, and there is none either.
    pub fn of_the_repository_at(root: &Path, kind: StoreKind) -> Option<StoreFile> {
        let folder = match git_folder(root) {
            Ok(folder) => folder?.join("sorcerer-ide"),
            Err(reason) => {
                report(&leads_nowhere_text(kind, root, &reason));
                return None;
            }
        };
        match locked(&folder, kind) {
            Ok(lock) => Some(StoreFile {
                kind,
                path: folder.join(format!("{}.json", kind.file)),
                is_failing: false,
                _lock: lock,
            }),
            Err(TryLockError::WouldBlock) => {
                report(&another_core_text(kind));
                None
            }
            Err(TryLockError::Error(error)) => {
                report(&lock_not_tried_text(kind, &folder, &error));
                None
            }
        }
    }

    /// What it holds, where `made_of` makes that of the JSON or says what is wrong with it, and the file to write from now
    /// on. What it holds is `None` when nothing was kept yet or it cannot be read.
    ///
    /// One that cannot be read is set aside under a name that nothing has yet. There is no file to write when that fails
    /// too, as it is somebody's only copy then, nor when a newer core wrote it: it is whole, and that core reads it.
    pub fn read<J: DeserializeOwned, T>(
        self,
        made_of: impl FnOnce(J) -> Result<T, String>,
    ) -> (Option<StoreFile>, Option<T>) {
        match self.read_whole(made_of) {
            Ok(held) => (Some(self), held),
            Err(NotRead::OfALaterFormat(format)) => {
                report(&of_a_newer_core_text(self.kind, &self.path, format));
                (None, None)
            }
            Err(NotRead::Unreadable(reason)) => (self.set_aside(&reason), None),
        }
    }

    fn read_whole<J: DeserializeOwned, T>(
        &self,
        made_of: impl FnOnce(J) -> Result<T, String>,
    ) -> Result<Option<T>, NotRead> {
        let bytes = match std::fs::read(&self.path) {
            Ok(bytes) => bytes,
            Err(error) if error.kind() == ErrorKind::NotFound => return Ok(None),
            Err(error) => return Err(NotRead::Unreadable(error.to_string())),
        };
        let any: AnyFormat = serde_json::from_slice(&bytes)?;
        let known = self.kind.format;
        if any.format > known {
            return Err(NotRead::OfALaterFormat(any.format));
        }
        if any.format < self.kind.oldest_format_read {
            return Err(NotRead::Unreadable(format!(
                "it has the format {}, and this core reads the format {known}",
                any.format
            )));
        }
        Ok(Some(made_of(serde_json::from_slice(&bytes)?)?))
    }

    /// Renames the file, which cannot be read, to a name that nothing has yet. `None` when it could not be renamed and so
    /// must stay as it is.
    fn set_aside(self, reason: &str) -> Option<StoreFile> {
        let aside = free_name_beside(&self.path);
        match std::fs::rename(&self.path, &aside) {
            Ok(()) => {
                report(&set_aside_text(self.kind, &aside, reason));
                Some(self)
            }
            Err(error) => {
                report(&left_there_text(self.kind, &self.path, reason, &error));
                None
            }
        }
    }

    /// The folder that it is in.
    pub fn folder(&self) -> &Path {
        self.path.parent().expect("it is in a folder")
    }

    /// Puts `json` in it, whole or not at all, after the files `first`, which it names: each has its name beside it and its
    /// bytes. A failure is said once, until a write succeeds.
    pub fn write(&mut self, first: &[(String, Vec<u8>)], json: &[u8]) -> Result<(), NotKept> {
        let files = first
            .iter()
            .map(|(name, bytes)| (self.path.with_file_name(name), &bytes[..]));
        let mut files = files.chain([(self.path.clone(), json)]);
        let written = files.try_for_each(|(file, bytes)| write_whole(&file, bytes));
        let was_failing = std::mem::replace(&mut self.is_failing, written.is_err());
        written.map_err(|error| {
            if !was_failing {
                report(&not_kept_text(self.kind, &error.to_string()));
            }
            NotKept
        })
    }
}

/// Why a store was not read.
enum NotRead {
    /// A newer core wrote it, in this format.
    OfALaterFormat(u64),
    /// What is wrong with it.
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

/// All that is read of a file before its format is known.
#[derive(Deserialize)]
struct AnyFormat {
    format: u64,
}

/// The lock's file in `folder`, which is made if it is not there. It is locked for as long as it stays open.
fn locked(folder: &Path, kind: StoreKind) -> Result<File, TryLockError> {
    let opened = std::fs::create_dir_all(folder).and_then(|()| {
        let mut options = File::options();
        options.write(true).create(true).truncate(false);
        options.open(folder.join(format!("{}.lock", kind.file)))
    });
    let lock = opened.map_err(TryLockError::Error)?;
    lock.try_lock()?;
    Ok(lock)
}

/// `documents.json.unreadable` beside `file`, or `.unreadable-2`, `.unreadable-3` and so on when stores were set aside
/// before. Each of those may be somebody's only copy.
fn free_name_beside(file: &Path) -> PathBuf {
    let first = with_more_in_its_name(file, ".unreadable");
    let next = (2..).map(|number| with_more_in_its_name(file, &format!(".unreadable-{number}")));
    let is_free = |name: &PathBuf| std::fs::symlink_metadata(name).is_err();
    let mut names = std::iter::once(first).chain(next);
    names
        .find(is_free)
        .expect("there is always one more number")
}

fn with_more_in_its_name(file: &Path, more: &str) -> PathBuf {
    let mut name = file.as_os_str().to_os_string();
    name.push(more);
    PathBuf::from(name)
}

/// Puts `bytes` in `file`, whole or not at all. The second file is on the disk before it is renamed, or a power cut could
/// leave an empty one in its place. It is closed before that, as Windows may refuse to rename a file that is open; the
/// rename itself replaces what is there on every system.
fn write_whole(file: &Path, bytes: &[u8]) -> std::io::Result<()> {
    let temporary = with_more_in_its_name(file, ".tmp");
    let written = make_the_folder_of(file)
        .and_then(|()| write_synced(&temporary, bytes))
        .and_then(|()| std::fs::rename(&temporary, file));
    written.inspect_err(|_| {
        // Best effort: one that is left behind is replaced by the next write.
        let _ = std::fs::remove_file(&temporary);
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

/// Says `text` on standard error. When that is closed nobody can be told, which is no reason for the core to stop:
/// `eprintln!` would panic.
pub fn report(text: &str) {
    let _ = writeln!(std::io::stderr(), "{text}");
}

fn set_aside_text(kind: StoreKind, aside: &Path, reason: &str) -> String {
    let what = kind.what;
    format!(
        "the kept {what} could not be read and were set aside as {}: {reason}. The {what} start empty.",
        aside.display()
    )
}

fn left_there_text(kind: StoreKind, file: &Path, reason: &str, error: &std::io::Error) -> String {
    let what = kind.what;
    format!(
        "the kept {what} in {} could not be read: {reason}. They could not be set aside either: {error}. \
         The {what} start empty, and nothing is kept until the core is started again.",
        file.display()
    )
}

fn of_a_newer_core_text(kind: StoreKind, file: &Path, format: u64) -> String {
    let StoreKind {
        what,
        format: known,
        ..
    } = kind;
    format!(
        "the kept {what} in {} are of a newer core: they have the format {format}, and this core reads \
         the format {known}. They are left as they are. The {what} start empty, and this core does not \
         keep them.",
        file.display()
    )
}

fn not_kept_text(kind: StoreKind, reason: &str) -> String {
    format!("the {} could not be kept: {reason}.", kind.what)
}

fn leads_nowhere_text(kind: StoreKind, root: &Path, reason: &str) -> String {
    format!(
        "the {} are not kept: {} leads to no Git folder: {reason}.",
        kind.what,
        root.join(".git").display()
    )
}

fn another_core_text(kind: StoreKind) -> String {
    format!(
        "the {} are kept by another core that serves this repository, so this one does not keep its \
         own.",
        kind.what
    )
}

fn lock_not_tried_text(kind: StoreKind, folder: &Path, error: &std::io::Error) -> String {
    let what = kind.what;
    format!(
        "the kept {what} in {} could not be locked: {error}. The {what} start empty, and nothing is \
         kept until the core is started again.",
        folder.display()
    )
}
