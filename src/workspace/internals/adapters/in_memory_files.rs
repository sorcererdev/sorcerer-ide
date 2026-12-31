//! The in-memory files: the test double of the files port of the workspace feature.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Mutex, PoisonError};

use crate::workspace::internals::domain::disk_stamp::DiskStamp;
use crate::workspace::internals::domain::file_path::{FilePath, Spelling};
use crate::workspace::internals::domain::folder::{Entry, EntryIs, FolderPath, ToGit};
use crate::workspace::internals::ports::files::{Files, Found, Listed, Renamed, WrittenNew};

/// Files kept in a map in memory, by path, so a test that uses them is fast, deterministic and
/// isolated: it touches no disk, network or clock, and shares nothing with another test. A test
/// also changes the map itself, through `TestDisk`, to play a change made outside the core.
#[derive(Debug, Default)]
pub struct InMemoryFiles {
    files: Mutex<BTreeMap<String, Written>>,
    /// How many writes there were, of any file: the time of this disk.
    writes: AtomicU64,
    /// The paths whose reading panics, to play a fault in the core.
    panicking: Mutex<BTreeSet<String>>,
    /// The files that appear just before `write_new` or `rename` puts a file at their path, to
    /// play another program that makes the same file at the same time.
    appearing: Mutex<BTreeMap<String, Vec<u8>>>,
    /// The bytes written just after the next read of their path, to play another program that
    /// writes the file while the core looks at it.
    written_after_a_read: Mutex<BTreeMap<String, Vec<u8>>>,
    /// How often each path was read, whatever was there.
    reads: Mutex<BTreeMap<String, usize>>,
    /// The files and the folders that Git ignores.
    ignored: Mutex<BTreeSet<String>>,
    /// Whether nobody can say what Git ignores.
    rules_are_lost: AtomicBool,
}

/// A file as it was last written.
#[derive(Debug)]
struct Written {
    bytes: Vec<u8>,
    /// Which write of the disk's it was, counted from 1. Each has another, also a write of the same
    /// bytes, so no two states of a file have one stamp.
    write: u64,
}

impl InMemoryFiles {
    /// Puts `bytes` at `path`, in place of what was there.
    pub fn write_bytes(&self, path: &str, bytes: &[u8]) {
        let written = Written {
            bytes: bytes.to_vec(),
            write: self.writes.fetch_add(1, Ordering::Relaxed) + 1,
        };
        self.files().insert(path.to_string(), written);
    }

    /// Takes away the file at `path`, if there is one.
    pub fn delete(&self, path: &str) {
        self.files().remove(path);
    }

    /// The bytes at `path`, or `None` when there is no file there.
    pub fn bytes(&self, path: &str) -> Option<Vec<u8>> {
        self.files().get(path).map(|file| file.bytes.clone())
    }

    /// From now on `read` of `path` panics.
    pub fn panic_when_read(&self, path: &str) {
        let mut panicking = self
            .panicking
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        panicking.insert(path.to_string());
    }

    /// Puts `bytes` at `path` when `write_new` or `rename` is next about to put a file there.
    pub fn appears_at_next_new_file(&self, path: &str, bytes: &[u8]) {
        self.appearing().insert(path.to_string(), bytes.to_vec());
    }

    /// Puts `bytes` at `path` just after the next `read` of it, which still gives the bytes before.
    pub fn written_after_the_next_read(&self, path: &str, bytes: &[u8]) {
        self.written_after_a_read()
            .insert(path.to_string(), bytes.to_vec());
    }

    /// How often `read` was asked for `path`.
    pub fn reads_of(&self, path: &str) -> usize {
        self.reads().get(path).copied().unwrap_or_default()
    }

    fn written_after_a_read(&self) -> std::sync::MutexGuard<'_, BTreeMap<String, Vec<u8>>> {
        self.written_after_a_read
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
    }

    fn reads(&self) -> std::sync::MutexGuard<'_, BTreeMap<String, usize>> {
        self.reads.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn count_a_read(&self, path: &str) {
        *self.reads().entry(path.to_string()).or_default() += 1;
    }

    /// Writes at `path` the bytes set to be written after its next read, if any.
    fn let_it_be_written(&self, path: &str) {
        let written = self.written_after_a_read().remove(path);
        if let Some(bytes) = written {
            self.write_bytes(path, &bytes);
        }
    }

    fn appearing(&self) -> std::sync::MutexGuard<'_, BTreeMap<String, Vec<u8>>> {
        self.appearing
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
    }

    /// Puts at `path` the file set to appear there, if any.
    fn let_it_appear(&self, path: &str) {
        let appeared = self.appearing().remove(path);
        if let Some(bytes) = appeared {
            self.write_bytes(path, &bytes);
        }
    }

    /// Whether a file or a folder is at `path`.
    fn is_taken(&self, path: &str) -> bool {
        self.bytes(path).is_some() || self.is_a_folder(path)
    }

    /// The file `path` lies beneath, if any: `src/x` for `src/x/new.rs` when `src/x` is a file.
    fn file_above(&self, path: &str) -> Option<String> {
        let files = self.files();
        path.match_indices('/')
            .map(|(at, _)| &path[..at])
            .find(|front| files.contains_key(*front))
            .map(str::to_string)
    }

    /// Whether some file lies beneath `path`: the map holds no folders of its own.
    fn is_a_folder(&self, path: &str) -> bool {
        let beneath = format!("{path}/");
        self.files().keys().any(|file| file.starts_with(&beneath))
    }

    /// From now on the file or the folder at `path` is one that Git ignores.
    pub fn ignore(&self, path: &str) {
        self.ignored().insert(path.to_string());
    }

    /// Takes back what `ignore` said of this path.
    pub fn ignore_no_longer(&self, path: &str) {
        self.ignored().remove(path);
    }

    /// From now on `by_the_rules_of_git` has no answer.
    pub fn lose_the_rules_of_git(&self) {
        self.rules_are_lost.store(true, Ordering::Relaxed);
    }

    /// The path given to `ignore` that has `file` ignored: its own, or that of the outermost folder around it.
    fn rule_that_ignores(&self, file: &FilePath) -> Option<String> {
        let path = file.as_str();
        let ignored = self.ignored();
        let folders = path.match_indices('/').map(|(at, _)| &path[..at]);
        let mut fronts = folders.chain([path]);
        fronts
            .find(|front| ignored.contains(*front))
            .map(str::to_string)
    }

    fn ignored(&self) -> std::sync::MutexGuard<'_, BTreeSet<String>> {
        self.ignored.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Every path the map holds, but for one that is no [`FilePath`].
    fn file_paths(&self) -> Vec<FilePath> {
        let files = self.files();
        files
            .keys()
            .filter_map(|path| FilePath::new(path).ok())
            .collect()
    }

    fn reading_panics(&self, path: &str) -> bool {
        let panicking = self
            .panicking
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        panicking.contains(path)
    }

    fn files(&self) -> std::sync::MutexGuard<'_, BTreeMap<String, Written>> {
        // A poisoned lock is taken over: a test that panicked has failed already.
        self.files.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl Files for InMemoryFiles {
    /// The map has no links and keeps case, so a file's own spelling is the path it is kept at,
    /// and the path it would be kept at when there is no file yet. A path beneath a file is in no
    /// folder, as on a real disk.
    fn spelling(&self, file: &FilePath) -> Result<Spelling, String> {
        Ok(match self.file_above(file.as_str()) {
            Some(part) => Spelling::NotInAFolder { part },
            None => Spelling::Under(file.as_str().to_string()),
        })
    }

    fn read(&self, file: &FilePath) -> Result<Found, String> {
        let path = file.as_str();
        self.count_a_read(path);
        assert!(
            !self.reading_panics(path),
            "a read of {path} was set to panic"
        );
        let found = match self.bytes(path) {
            Some(bytes) => Found::File(bytes),
            None if self.is_a_folder(path) => Found::Folder,
            None => Found::Nothing,
        };
        self.let_it_be_written(path);
        Ok(found)
    }

    /// The number of the write is both the time of the change and the identity: each write makes another
    /// file, as a save on a real disk does.
    fn stamp(&self, file: &FilePath) -> Result<Option<DiskStamp>, String> {
        let files = self.files();
        Ok(files.get(file.as_str()).map(|written| DiskStamp {
            length: written.bytes.len() as u64,
            changed_at_nanos: u128::from(written.write),
            identity: written.write,
        }))
    }

    fn write(&self, file: &FilePath, bytes: &[u8]) -> Result<(), String> {
        self.write_bytes(file.as_str(), bytes);
        Ok(())
    }

    fn write_new(&self, file: &FilePath, bytes: &[u8]) -> Result<WrittenNew, String> {
        self.let_it_appear(file.as_str());
        if self.file_above(file.as_str()).is_some() {
            return Ok(WrittenNew::NotInAFolder);
        }
        if self.is_taken(file.as_str()) {
            return Ok(WrittenNew::PathTaken);
        }
        self.write_bytes(file.as_str(), bytes);
        Ok(WrittenNew::Written)
    }

    fn rename(&self, from: &FilePath, to: &FilePath) -> Result<Renamed, String> {
        self.let_it_appear(to.as_str());
        if self.file_above(to.as_str()).is_some() {
            return Ok(Renamed::NotInAFolder);
        }
        if self.is_taken(to.as_str()) {
            return Ok(Renamed::PathTaken);
        }
        let bytes = self
            .bytes(from.as_str())
            .ok_or_else(|| "there is no file to rename".to_string())?;
        self.write_bytes(to.as_str(), &bytes);
        self.delete(from.as_str());
        Ok(Renamed::Renamed)
    }

    fn remove(&self, file: &FilePath) -> Result<(), String> {
        self.delete(file.as_str());
        Ok(())
    }

    /// Every path the map holds, but for one that is no [`FilePath`] and those that `ignore` was told of.
    fn list(&self) -> Result<Vec<FilePath>, String> {
        Ok(self.list_with_ignored(0)?.kept)
    }

    fn list_with_ignored(&self, most_in_a_folder: usize) -> Result<Listed, String> {
        let mut kept = Vec::new();
        let mut by_folder: BTreeMap<String, Vec<FilePath>> = BTreeMap::new();
        for file in self.file_paths() {
            match self.rule_that_ignores(&file) {
                // It is counted with the others straight in its folder.
                Some(rule) if rule == file.as_str() => {
                    let folder = rule.trim_end_matches(file.name()).to_string();
                    by_folder.entry(folder).or_default().push(file);
                }
                Some(rule) => by_folder.entry(rule).or_default().push(file),
                None => kept.push(file),
            }
        }
        let ignored = by_folder
            .into_iter()
            .filter(|(folder, files)| entries_of(folder, files) <= most_in_a_folder);
        Ok(Listed {
            kept,
            ignored: ignored.flat_map(|(_, files)| files).collect(),
        })
    }

    /// The map holds no folders of its own, so one is there where a file lies beneath it, and the root always is.
    fn folder(&self, folder: &FolderPath) -> Result<Option<Vec<Entry>>, String> {
        let mut by_name = BTreeMap::new();
        for file in self.file_paths() {
            if let Some((name, is)) = folder.entry_with(&file) {
                by_name.insert(name.to_string(), is);
            }
        }
        if by_name.is_empty() && folder.below_the_root().is_some() {
            return Ok(None);
        }
        let entry = |(name, is): (String, EntryIs)| {
            let path = folder.with(&name).ok()?;
            let to_git = match self.rule_that_ignores(&path) {
                Some(_) => ToGit::Ignored,
                None => ToGit::Kept,
            };
            Some(Entry { name, is, to_git })
        };
        Ok(Some(by_name.into_iter().filter_map(entry).collect()))
    }

    fn by_the_rules_of_git(&self, file: &FilePath) -> Result<ToGit, String> {
        if self.rules_are_lost.load(Ordering::Relaxed) {
            return Err("the rules were set to be unreadable".to_string());
        }
        Ok(match self.rule_that_ignores(file) {
            Some(_) => ToGit::Ignored,
            None => ToGit::Kept,
        })
    }
}

/// How much is in the ignored `folder` that has these `files`, with the folders below it counted. A name that ends with a
/// slash, and the empty one, is of a folder that is kept, where only the ignored files straight in it count.
fn entries_of(folder: &str, files: &[FilePath]) -> usize {
    if folder.is_empty() || folder.ends_with('/') {
        return files.len();
    }
    let fronts_of = |file: &FilePath| {
        let path = file.as_str();
        let ends = path.match_indices('/').map(|(at, _)| at);
        let below = ends.filter(|at| *at > folder.len());
        below.map(|at| path[..at].to_string()).collect::<Vec<_>>()
    };
    let folders: BTreeSet<String> = files.iter().flat_map(fronts_of).collect();
    files.len() + folders.len()
}
