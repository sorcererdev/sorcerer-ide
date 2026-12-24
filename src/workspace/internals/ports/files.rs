//! The files port of the workspace feature: reads and writes the bytes of a file under the
//! repository's root.

use crate::workspace::internals::domain::file_path::{FilePath, Spelling};

/// How the writing of a new file ended.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WrittenNew {
    /// The file is on the disk, whole.
    Written,
    /// Something is at the path already, and it was left as it was.
    PathTaken,
}

/// The files port: reads and writes the bytes of a file under the repository's root.
///
/// The feature's commands and queries depend on this trait, never on what implements it. Its
/// methods speak only in domain and kernel types. When the core runs, `main.rs` fills it with
/// the real adapter, the disk under the root; in tests, with a map in memory.
pub trait Files: Send + Sync {
    /// How the disk spells the file at `file`: its own path from the root, with links followed
    /// and each name as the disk holds it, or that it lies outside the root. A file that is not
    /// there is spelt by where it would lie: with `linked` a link to `src`, `linked/new.rs` is
    /// `src/new.rs`. Whether a file is there is `read`'s answer alone. An `Err` holds the
    /// system's message, and says so when a folder of the path is a file.
    fn spelling(&self, file: &FilePath) -> Result<Spelling, String>;

    /// The bytes of the file at `file`, or `None` when there is no file there. An `Err` holds the
    /// system's message when the file is there but cannot be read, such as a folder at the path.
    fn read(&self, file: &FilePath) -> Result<Option<Vec<u8>>, String>;

    /// Puts `bytes` at `file`, whole, in place of what was there: after a crash the file holds
    /// either the old bytes or the new, never half of each. An `Err` holds the system's message.
    fn write(&self, file: &FilePath, bytes: &[u8]) -> Result<(), String>;

    /// Puts `bytes` in a new file at `file`, making the folders that are missing. It never
    /// replaces anything: when something is at the path, even something that appeared a moment
    /// before or a link that leads nowhere, it is left as it was and the answer is `PathTaken`.
    /// So of two programs that write `src/new.rs` at the same time, only one gets `Written`. An
    /// `Err` holds the system's message.
    fn write_new(&self, file: &FilePath, bytes: &[u8]) -> Result<WrittenNew, String>;
}
