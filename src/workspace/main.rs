//! Builds the workspace feature: with its real adapters when the core runs, or with in-memory
//! doubles for tests.
//!
//! [`Workspace`] is the feature as its commands and queries take it, as their first argument.
//! Each port they need is one of its fields, beside the open files, and the functions that build
//! it say which adapter fills each port: the program's `main.rs` calls [`Workspace::real_watchable`],
//! the window's link, which is only a client of the core, calls [`Workspace::real`], and a
//! test calls [`Workspace::in_memory`], or [`Workspace::in_memory_announcing`] when it listens to
//! what the commands announce ([`Announced`]). This is the only file of the feature that names an
//! adapter.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use crate::workspace::internals::adapters::counting_parser::CountingParser;
use crate::workspace::internals::adapters::disk_files::DiskFiles;
use crate::workspace::internals::adapters::in_memory_files::InMemoryFiles;
use crate::workspace::internals::adapters::noted_disk_changes::NotedDiskChanges;
use crate::workspace::internals::adapters::queued_announcements::QueuedAnnouncements;
use crate::workspace::internals::adapters::repository_root;
use crate::workspace::internals::adapters::tree_sitter_parser::TreeSitterParser;
use crate::workspace::internals::adapters::watched_folder::WatchedFolder;
use crate::workspace::internals::domain::author::Event;
use crate::workspace::internals::domain::events_announced::EventsAnnounced;
use crate::workspace::internals::domain::file_path::FilePath;
use crate::workspace::internals::domain::open_files::{OpenFiles, OpenFilesCell};
use crate::workspace::internals::domain::outcome::Outcome;
use crate::workspace::internals::domain::refusal::Refusal;
use crate::workspace::internals::ports::announcements::Announcements;
use crate::workspace::internals::ports::disk_changes::DiskChanges;
use crate::workspace::internals::ports::files::Files;
use crate::workspace::internals::ports::parser::Parser;

/// The workspace: the files under one repository's root, as its commands and queries reach them.
pub struct Workspace {
    // The ports, each filled by `real` and `in_memory` below.
    // (`real` fills them through `real_watchable`, `in_memory` through `in_memory_announcing`.)
    pub(super) announcements: Arc<dyn Announcements>,
    // Whether the disk may have changed, for the command that looks.
    pub(super) disk_changes: Arc<dyn DiskChanges>,
    pub(super) files: Arc<dyn Files>,
    pub(super) parser: Arc<dyn Parser>,
    /// The open files. A command replaces them whole; a query reads them as they are.
    pub(super) open: OpenFilesCell,
}

/// How often a command is worked out with no lock held before it is run under the lock: somebody who types
/// faster than the file is parsed does not hold it up for longer.
pub(super) const TRIES_BEFORE_THE_LOCK: usize = 3;

impl Workspace {
    /// The workspace of the repository at `root`, the folder that holds `.git`, as the running
    /// core uses it: files are read from under `root` on the disk. With it comes what it
    /// announces; drop that when nobody is to listen, and nothing is kept.
    pub fn real(root: PathBuf) -> (Workspace, Announced) {
        let (workspace, _disk, announced) = Workspace::real_watchable(root);
        (workspace, announced)
    }

    /// As [`Workspace::real`], with the disk it is on, for the core that serves the repository: it alone
    /// has a use for being told of changes there. Nothing is watched until [`RealDisk::watch`] is called.
    pub fn real_watchable(root: PathBuf) -> (Workspace, RealDisk, Announced) {
        let announcements = Arc::new(QueuedAnnouncements::default());
        let changes = noted_disk_changes(&announcements);
        let workspace = Workspace {
            // Each port's real adapter.
            announcements: Arc::clone(&announcements) as Arc<dyn Announcements>,
            disk_changes: Arc::clone(&changes) as Arc<dyn DiskChanges>,
            files: Arc::new(DiskFiles { root: root.clone() }),
            parser: Arc::new(TreeSitterParser),
            open: OpenFilesCell::default(),
        };
        (
            workspace,
            RealDisk {
                root,
                changes: Arc::clone(&changes),
            },
            Announced(announcements, changes),
        )
    }

    /// Runs `command` on the open files, as `OpenFilesCell::change` does, and announces its events.
    /// Every command that changes the open files goes through here, so none can forget to. Only
    /// `close_workspace` does not: it ends the workspace and announces nothing.
    pub(super) fn change<T>(
        &self,
        command: impl FnOnce(&OpenFiles) -> Result<Outcome<T>, Refusal>,
    ) -> Result<T, Refusal> {
        let announce = |events: &[Event]| self.announcements.announce(events);
        self.open.change(announce, command)
    }

    /// Runs a `command` on the nodes of one `file` as [`Workspace::change`] does, but works it out before it
    /// takes the command lock, so that a key does not wait for what the command parses.
    ///
    /// 1. Run the command on the open files as they are, with no lock held.
    /// 2. Take the lock. When the file is still the one the command was run on, keep what it made of that
    ///    file and announce its events.
    /// 3. Otherwise begin again, at most 3 times in all, and then run the command under the lock.
    ///
    /// With a key typed into version A while a replace of `at` is parsed, the replace is run again, on the
    /// text with the key, and both are in the file. A change in another file is no reason to begin again.
    ///
    /// The command may run more than once, so it changes nothing itself: `delete_file`, which removes the
    /// file from the disk, does not go through here. A file that is not open is worked on under the lock
    /// at once, as nothing held here would show that another command renamed or deleted it meanwhile.
    pub(super) fn change_worked_out_ahead<T>(
        &self,
        file: &FilePath,
        command: impl Fn(&OpenFiles) -> Result<Outcome<T>, Refusal>,
    ) -> Result<T, Refusal> {
        for _ in 0..TRIES_BEFORE_THE_LOCK {
            let before = self.open.now()?;
            if before.get(file).is_none() {
                break;
            }
            let ahead = command(&before)?;
            if let Some(reply) = self.keep_if_still_so(file, &before, ahead)? {
                return Ok(reply);
            }
        }
        self.change(command)
    }

    /// Keeps what a command made `ahead` of `file` in the open files `before`, and gives its reply, or
    /// `None` when the file is not the same any more: then nothing is kept and nothing announced.
    fn keep_if_still_so<T>(
        &self,
        file: &FilePath,
        before: &OpenFiles,
        ahead: Outcome<T>,
    ) -> Result<Option<T>, Refusal> {
        self.change(|open| {
            if !open.has_the_same_file_open(file, before) {
                return Ok(Outcome::done(open.clone(), Vec::new(), None));
            }
            Ok(Outcome {
                open: open.with_the_file_of(file, &ahead.open),
                events: ahead.events,
                reply: ahead.reply.map(Some),
            })
        })
    }

    /// A workspace on an empty disk in memory, for tests, and the disk, which the test fills and
    /// can change behind the workspace's back. Nothing touches the real disk, so a test is fast,
    /// deterministic and isolated. Nobody listens to what it announces.
    ///
    /// ```
    /// use sorcerer_ide::workspace::FilePath;
    /// use sorcerer_ide::workspace::main::Workspace;
    /// use sorcerer_ide::workspace::queries::nodes::{NodesRequest, nodes};
    ///
    /// let (workspace, disk) = Workspace::in_memory();
    /// disk.write("notes.txt", "# Title\n");
    /// let request = NodesRequest { file: FilePath::new("notes.txt").unwrap(), kind: None, lines: None };
    /// assert_eq!(nodes(&workspace, &request).unwrap().lines.len(), 1);
    /// ```
    pub fn in_memory() -> (Workspace, TestDisk) {
        let (workspace, disk, _announced) = Workspace::in_memory_announcing();
        (workspace, disk)
    }

    /// As [`Workspace::in_memory`], with what the workspace announces, for a test that listens.
    pub fn in_memory_announcing() -> (Workspace, TestDisk, Announced) {
        Workspace::in_memory_with_parser(Arc::new(TreeSitterParser))
    }

    /// As [`Workspace::in_memory`], with a count of the texts it parsed, for a test of what does
    /// not parse.
    pub fn in_memory_counting_parses() -> (Workspace, TestDisk, ParsesCounted) {
        let parser = Arc::new(CountingParser::default());
        let counted = ParsesCounted(Arc::clone(&parser));
        let (workspace, disk, _announced) = Workspace::in_memory_with_parser(parser);
        (workspace, disk, counted)
    }

    fn in_memory_with_parser(parser: Arc<dyn Parser>) -> (Workspace, TestDisk, Announced) {
        let disk = Arc::new(InMemoryFiles::default());
        let announcements = Arc::new(QueuedAnnouncements::default());
        let disk_changes = noted_disk_changes(&announcements);
        let workspace = Workspace {
            // Each port's in-memory double.
            // Parsing, the queue of announcements and the note of disk changes touch nothing outside the
            // process, so those three are the real ones, the parser with a count when a test asks
            // for it.
            announcements: Arc::clone(&announcements) as Arc<dyn Announcements>,
            disk_changes: Arc::clone(&disk_changes) as Arc<dyn DiskChanges>,
            files: Arc::clone(&disk) as Arc<dyn Files>,
            parser,
            open: OpenFilesCell::default(),
        };
        (
            workspace,
            TestDisk(disk, Arc::clone(&disk_changes)),
            Announced(announcements, disk_changes),
        )
    }
}

/// What a workspace announces: the events of its commands, in the order the changes were made.
/// One listener takes them, each event once.
///
/// After a `replace_node` of `now` in version A, `take` gives one `FileChanged` with number 1, and
/// then nothing until the next command. Once this is dropped, the workspace goes on and keeps no
/// events: with nobody to take them they would only pile up.
pub struct Announced(Arc<QueuedAnnouncements>, Arc<NotedDiskChanges>);

impl Announced {
    /// The events that wait now, oldest first. It never waits: with none it gives an empty list.
    pub fn take(&self) -> Vec<Event> {
        self.0.take()
    }

    /// The events that wait, oldest first, and whether the disk may have changed since the last wait,
    /// once there is either: it blocks until then. `None` once `end` was called and no event waits.
    pub fn wait(&self) -> Option<Heard> {
        let (events, disk_changed) = self.0.wait()?;
        Some(Heard {
            events,
            disk_changed,
        })
    }

    /// How many events `take` and `wait` have given until now. Whoever has followed all of those has followed what had
    /// happened when `events_announced` gave this number.
    pub fn taken_up_to(&self) -> EventsAnnounced {
        self.0.taken()
    }

    /// Has the next `wait` return with `disk_changed`, as a hint that the disk changed does. Whoever looks at
    /// one held file in each turn calls it when more may wait, so that the next turn comes. Once
    /// `end` was called it does nothing.
    pub fn nudge(&self) {
        self.0.nudge();
    }

    /// Ends the announcements, from any thread. A `wait` that blocks returns. What waits already
    /// is still given, and nothing announced later is kept. Whoever waits for a look at the held files goes on, as
    /// nobody is left who has them looked at.
    pub fn end(&self) {
        self.0.end();
        self.1.nobody_looks_any_more();
    }
}

impl Drop for Announced {
    fn drop(&mut self) {
        self.end();
        self.0.take();
    }
}

/// What one wait of [`Announced::wait`] heard.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Heard {
    /// The events announced since the last wait, oldest first. Empty when only the disk was said to have
    /// changed.
    pub events: Vec<Event>,
    /// Whether the disk may have changed since the last wait, or a file still has its turn to be looked at.
    pub disk_changed: bool,
}

/// The note that the disk may have changed, which wakes `announcements` at each hint.
fn noted_disk_changes(announcements: &Arc<QueuedAnnouncements>) -> Arc<NotedDiskChanges> {
    let announcements = Arc::clone(announcements);
    Arc::new(NotedDiskChanges::new(Box::new(move || {
        announcements.nudge();
    })))
}

/// The folder on the real disk behind a workspace built by [`Workspace::real_watchable`], as
/// [`TestDisk`] is the disk in memory behind a test's.
pub struct RealDisk {
    root: PathBuf,
    changes: Arc<NotedDiskChanges>,
}

impl RealDisk {
    /// Has the workspace told, once at the start and then whenever something changes in its folder, that the
    /// disk may have changed, and not which file. That wakes whoever
    /// waits on [`Announced::wait`], until what this gives is dropped. So with `src/a.rs` open,
    /// `git checkout` of another version of it gives a `Heard` with `disk_changed`, and
    /// `take_in_from_disk` then looks at that file and at every other one held.
    ///
    /// The error is the system's reason why the folder cannot be watched. The workspace works without:
    /// it then sees a change on the disk when something next names the file, or a window gets the focus.
    pub fn watch(&self) -> Result<DiskWatch, String> {
        let hints = Arc::clone(&self.changes) as Arc<dyn DiskChanges>;
        let watched = WatchedFolder::start(&self.root, hints)?;
        Ok(DiskWatch { _watched: watched })
    }
}

/// The watch that [`RealDisk::watch`] began. It ends when this is dropped.
pub struct DiskWatch {
    _watched: WatchedFolder,
}

/// The in-memory disk behind a workspace built by [`Workspace::in_memory`]. A test writes the
/// files the workspace will find, and changes them to play a change made outside the core, such
/// as an editor saving or `git pull`.
pub struct TestDisk(Arc<InMemoryFiles>, Arc<NotedDiskChanges>);

impl TestDisk {
    /// Puts `text` at `path`, in place of what was there.
    pub fn write(&self, path: &str, text: &str) {
        self.0.write_bytes(path, text.as_bytes());
    }

    /// Tells the workspace that something changed on the disk, and not what, as a watcher would, and wakes
    /// whoever waits on [`Announced::wait`].
    pub fn tell_something_changed(&self) {
        self.1.hint();
    }

    /// Puts `bytes` at `path`, which need not be UTF-8.
    pub fn write_bytes(&self, path: &str, bytes: &[u8]) {
        self.0.write_bytes(path, bytes);
    }

    /// Takes away the file at `path`, if there is one.
    pub fn delete(&self, path: &str) {
        self.0.delete(path);
    }

    /// From now on the file or the folder at `path` is one that Git ignores, with all that is in it.
    pub fn ignore(&self, path: &str) {
        self.0.ignore(path);
    }

    /// Takes back what `ignore` said of this path, as when a person takes a line out of a `.gitignore`.
    pub fn ignore_no_longer(&self, path: &str) {
        self.0.ignore_no_longer(path);
    }

    /// From now on nobody can say what Git's rules make of a path, as when a `.gitignore` may not be read. A folder is
    /// listed all the same.
    pub fn lose_the_rules_of_git(&self) {
        self.0.lose_the_rules_of_git();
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

    /// Puts `text` at `path` just after the workspace next reads it, which still finds the text before:
    /// another program wrote the file while the workspace looked at it.
    pub fn is_written_after_the_next_read(&self, path: &str, text: &str) {
        self.0.written_after_the_next_read(path, text.as_bytes());
    }

    /// How often the workspace has read the file at `path`, bytes and all. Ten keys typed one after
    /// the other into a file that nobody else writes read it once.
    pub fn reads_of(&self, path: &str) -> usize {
        self.0.reads_of(path)
    }

    /// The text at `path`, or `None` when there is no file there. Panics if the bytes there are
    /// not UTF-8: a test reads back only the text it or the workspace wrote.
    pub fn read(&self, path: &str) -> Option<String> {
        let bytes = self.0.bytes(path)?;
        Some(String::from_utf8(bytes).expect("a test reads back only UTF-8 text"))
    }
}

/// How often a workspace built by [`Workspace::in_memory_counting_parses`] parsed a text.
pub struct ParsesCounted(Arc<CountingParser>);

impl ParsesCounted {
    /// The texts parsed since the workspace was built. Opening a file parses its text once.
    pub fn so_far(&self) -> usize {
        self.0.parses()
    }

    /// Has `happening` run once, during the next parse and on its thread, before the parse answers:
    /// another author types while a text is parsed. If the parse is made with a lock held that
    /// `happening` needs, the test hangs.
    pub fn during_the_next(&self, happening: impl FnOnce() + Send + 'static) {
        self.0.during_the_next(Box::new(happening));
    }
}

/// The root of the repository `folder` is in: the nearest of it and the folders above it that
/// holds `.git`. `None` when there is none.
pub fn repository_root(folder: &Path) -> Option<PathBuf> {
    repository_root::repository_root(folder)
}
