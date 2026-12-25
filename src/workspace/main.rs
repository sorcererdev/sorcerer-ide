//! Builds the workspace feature: with its real adapters when the core runs, or with in-memory
//! doubles for tests.
//!
//! [`Workspace`] is the feature as its commands and queries take it, as their first argument.
//! Each port they need is one of its fields, beside the open files, and the two ways of building
//! it say which adapter fills each port: the program's `main.rs` calls [`Workspace::real`], a
//! test calls [`Workspace::in_memory`]. This is the only file of the feature that names an
//! adapter.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use crate::workspace::internals::adapters::disk_files::DiskFiles;
use crate::workspace::internals::adapters::in_memory_files::InMemoryFiles;
use crate::workspace::internals::adapters::repository_root;
use crate::workspace::internals::adapters::tree_sitter_parser::TreeSitterParser;
use crate::workspace::internals::domain::open_files::OpenFilesCell;
use crate::workspace::internals::ports::files::Files;
use crate::workspace::internals::ports::parser::Parser;

/// The workspace: the files under one repository's root, as its commands and queries reach them.
pub struct Workspace {
    // The ports, each filled by `real` and `in_memory` below.
    pub(super) files: Arc<dyn Files>,
    pub(super) parser: Arc<dyn Parser>,
    /// The open files. A command replaces them whole; a query reads them as they are.
    pub(super) open: OpenFilesCell,
}

impl Workspace {
    /// The workspace of the repository at `root`, the folder that holds `.git`, as the running
    /// core uses it: files are read from under `root` on the disk.
    pub fn real(root: PathBuf) -> Workspace {
        Workspace {
            // Each port's real adapter.
            files: Arc::new(DiskFiles { root }),
            parser: Arc::new(TreeSitterParser),
            open: OpenFilesCell::default(),
        }
    }

    /// A workspace on an empty disk in memory, for tests, and the disk, which the test fills and
    /// can change behind the workspace's back. Nothing touches the real disk, so a test is fast,
    /// deterministic and isolated.
    ///
    /// ```
    /// use sorcerer_ide::workspace::FilePath;
    /// use sorcerer_ide::workspace::main::Workspace;
    /// use sorcerer_ide::workspace::queries::nodes::{NodesRequest, nodes};
    ///
    /// let (workspace, disk) = Workspace::in_memory();
    /// disk.write("README.md", "# Title\n");
    /// let request = NodesRequest { file: FilePath::new("README.md").unwrap(), kind: None, lines: None };
    /// assert_eq!(nodes(&workspace, &request).unwrap().len(), 1);
    /// ```
    pub fn in_memory() -> (Workspace, TestDisk) {
        let disk = Arc::new(InMemoryFiles::default());
        let workspace = Workspace {
            // Each port's in-memory double. Parsing touches nothing outside the process, so the
            // parser is the real one.
            files: Arc::clone(&disk) as Arc<dyn Files>,
            parser: Arc::new(TreeSitterParser),
            open: OpenFilesCell::default(),
        };
        (workspace, TestDisk(disk))
    }
}

/// The in-memory disk behind a workspace built by [`Workspace::in_memory`]. A test writes the
/// files the workspace will find, and changes them to play a change made outside the core, such
/// as an editor saving or `git pull`.
pub struct TestDisk(Arc<InMemoryFiles>);

impl TestDisk {
    /// Puts `text` at `path`, in place of what was there.
    pub fn write(&self, path: &str, text: &str) {
        self.0.write_bytes(path, text.as_bytes());
    }

    /// Puts `bytes` at `path`, which need not be UTF-8.
    pub fn write_bytes(&self, path: &str, bytes: &[u8]) {
        self.0.write_bytes(path, bytes);
    }

    /// Takes away the file at `path`, if there is one.
    pub fn delete(&self, path: &str) {
        self.0.delete(path);
    }

    /// Puts `text` at `path` when the workspace next makes a file there, by a save or a rename,
    /// after its look at the disk and before its change: another program made the file at the
    /// same moment.
    pub fn appears_at_next_new_file(&self, path: &str, text: &str) {
        self.0.appears_at_next_new_file(path, text.as_bytes());
    }

    /// From now on a read of `path` panics, to play a fault in the core. A test uses it to see
    /// that one request's panic does not take the core down.
    pub fn panic_when_read(&self, path: &str) {
        self.0.panic_when_read(path);
    }

    /// The text at `path`, or `None` when there is no file there. Panics if the bytes there are
    /// not UTF-8: a test reads back only the text it or the workspace wrote.
    pub fn read(&self, path: &str) -> Option<String> {
        let bytes = self.0.bytes(path)?;
        Some(String::from_utf8(bytes).expect("a test reads back only UTF-8 text"))
    }
}

/// The root of the repository `folder` is in: the nearest of it and the folders above it that
/// holds `.git`. `None` when there is none.
pub fn repository_root(folder: &Path) -> Option<PathBuf> {
    repository_root::repository_root(folder)
}
