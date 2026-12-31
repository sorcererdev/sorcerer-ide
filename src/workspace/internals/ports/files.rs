//! The files port of the workspace feature: reads and writes the bytes of a file under the
//! repository's root.

use crate::workspace::internals::domain::disk_stamp::DiskStamp;
use crate::workspace::internals::domain::file_path::{FilePath, Spelling};
use crate::workspace::internals::domain::folder::{Entry, FolderPath, ToGit};

/// How the writing of a new file ended.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WrittenNew {
    /// The file is on the disk, whole.
    Written,
    /// Something is at the path already, and it was left as it was.
    PathTaken,
    /// The file has no folder to be in, and none can be made: a part of its path is something
    /// else, such as `src/x` for `src/x/new.rs` when `src/x` is a file, or a link that leads
    /// nowhere. Nothing was written.
    NotInAFolder,
}

/// How a rename ended.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[expect(
    clippy::enum_variant_names,
    reason = "named as `WrittenNew` is, whose first variant is `Written`"
)]
pub enum Renamed {
    /// The file is at its new path, and nothing is at the old one.
    Renamed,
    /// Something is at the new path already, and both were left as they were.
    PathTaken,
    /// The new path has no folder to be in, and none can be made: a part of it is something else,
    /// as for [`WrittenNew::NotInAFolder`]. Nothing was renamed.
    NotInAFolder,
}

/// What a read found at a path.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Found {
    /// No file and no folder: the path is free, or leads nowhere.
    Nothing,
    /// A file, with its bytes.
    File(Vec<u8>),
    /// A folder, which has no bytes to read.
    Folder,
}

/// The files of the repository that are on the disk, all from one look, in no order.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Listed {
    /// Those that `Files::list` gives.
    pub kept: Vec<FilePath>,
    /// Those that Git ignores.
    pub ignored: Vec<FilePath>,
}

/// The files port: reads and writes the bytes of a file under the repository's root.
///
/// The feature's commands and queries depend on this trait, never on what implements it. Its
/// methods speak only in domain and kernel types. When the core runs, `main.rs` fills it with
/// the real adapter, the disk under the root; in tests, with a map in memory.
pub trait Files: Send + Sync {
    /// How the disk spells the file at `file`: its own path from the root, with links followed
    /// and each name as the disk holds it, or that it lies outside the root. A file that is not
    /// there is spelled by where it would lie: with `linked` a link to `src`, `linked/new.rs` is
    /// `src/new.rs`. Whether a file is there is `read`'s answer alone. A path beneath a file
    /// is `NotInAFolder`. An `Err` holds the system's message when the disk cannot answer.
    fn spelling(&self, file: &FilePath) -> Result<Spelling, String>;

    /// What is at `file`: a file with its bytes, a folder, or nothing. An `Err` holds the system's
    /// message when the disk cannot answer, such as a file that may not be read.
    fn read(&self, file: &FilePath) -> Result<Found, String>;

    /// What tells the state of the file at `file` from another one, without a read of its bytes: that
    /// of the file a link leads to, as `read` reads that one. `None` when no file is there: nothing, or
    /// a folder. An `Err` holds the system's message when the disk cannot say.
    ///
    /// Whoever reads the file asks for this before the read, never after it (see `LastRead`).
    fn stamp(&self, file: &FilePath) -> Result<Option<DiskStamp>, String>;

    /// Puts `bytes` at `file`, whole, in place of what was there: after a crash the file holds
    /// either the old bytes or the new, never half of each. An `Err` holds the system's message.
    fn write(&self, file: &FilePath, bytes: &[u8]) -> Result<(), String>;

    /// Puts `bytes` in a new file at `file`, making the folders that are missing. It never
    /// replaces anything: when something is at the path, even something that appeared a moment
    /// before or a link that leads nowhere, it is left as it was and the answer is `PathTaken`.
    /// So of two programs that write `src/new.rs` at the same time, only one gets `Written`. An
    /// `Err` holds the system's message.
    fn write_new(&self, file: &FilePath, bytes: &[u8]) -> Result<WrittenNew, String>;

    /// Gives the file at `from` the path `to`, making the folders that are missing. When something
    /// is at `to`, a link too, both are left as they were and the answer is `PathTaken`. On a disk
    /// that ignores case the file itself is at `src/README.md` when it is `src/readme.md`; such a
    /// change of case of its own name is a rename. An `Err` holds the system's message: the rename
    /// was not made, and what was put at `to` is taken away again unless that could lose a file.
    ///
    /// Another program at work at the same moment can still lose a file. One it puts at `from`,
    /// once the renamed file has its new name and before the old one is removed, is removed. One
    /// it puts at `to` just as a refused rename is undone can be removed too. And when the disk
    /// refuses the link (a disk without hard links does), one it puts at `to` between the look
    /// there and the rename is replaced.
    fn rename(&self, from: &FilePath, to: &FilePath) -> Result<Renamed, String>;

    /// Takes the file at `file` away. A file that is already gone is `Ok`. A link is taken away
    /// itself, never what it leads to. Folders it leaves empty are left alone. An `Err` holds the
    /// system's message, such as a folder that may not be written.
    ///
    /// The caller looks at the file before it removes it, and another program that rewrites it in
    /// between loses its new text with the file: the gap `rm` has too.
    fn remove(&self, file: &FilePath) -> Result<(), String>;

    /// The plain files of the repository that are on the disk, in no order: hidden ones too, but
    /// not what Git ignores and nothing in `.git`. A link is neither given nor followed, and a
    /// name that is no [`FilePath`] is left out. A folder that cannot be read is passed over. An
    /// `Err` holds the system's message when the root itself cannot be read.
    fn list(&self) -> Result<Vec<FilePath>, String>;

    /// The files that `list` gives, and apart from them the plain files that Git ignores. An ignored folder that has more
    /// than `most_in_a_folder` entries at any depth, folders counted too, gives none, and no more of it is looked at.
    /// So a `target/` of 200,000 files costs little. The ignored files straight in a folder that is kept, as with a rule
    /// `data/*`, are given unless there are more than that of them. No file is read, and nothing in `.git` is given. An
    /// `Err` is as for
    /// `list`.
    fn list_with_ignored(&self, most_in_a_folder: usize) -> Result<Listed, String>;

    /// What is in `folder` and no deeper, in no order, each with whether Git ignores it. `None` when no folder is there:
    /// nothing, or a file. A link is given as one and not followed. A name that no [`FilePath`] can have is left out, and
    /// so is `.git`, and what is no file, folder or link, such as a socket. An `Err` holds the system's message when the
    /// folder cannot be read.
    ///
    /// The path is the folder's own spelling (see `spelling`): with `linked` a link to `src`, `src` is asked for.
    fn folder(&self, folder: &FolderPath) -> Result<Option<Vec<Entry>>, String>;

    /// What Git's rules say of a plain file at `file`, whether one is there or not. A new `.env` that nobody saved yet is
    /// ignored where `.env` is a rule, and so is `target/new.o` where `target` is one and no such folder is there. A file
    /// that is tracked and matches a rule counts as ignored, though Git goes on with it. So does a file in a repository
    /// inside this one, that is, below a folder that has a `.git` of its own.
    ///
    /// An `Err` holds the reason why the rules cannot be told, such as a `.gitignore` that may not be read: then nobody
    /// may take the file for one that is kept.
    fn by_the_rules_of_git(&self, file: &FilePath) -> Result<ToGit, String>;
}
