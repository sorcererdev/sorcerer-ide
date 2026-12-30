//! What agents did to a file as a whole: they made it, deleted it or gave it another path.

use std::collections::BTreeSet;

use crate::workspace::FilePath;

use super::agent::AgentSeen;
use super::file_hunks::FileHunks;

/// What agents did to a file that is there, and no person has accepted or done themselves.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FileMarks {
    /// Who made it. It counts as a new file only while no line of it is reviewed (see `Reviewed::is_new`), so the mark
    /// may stay when a person types in the file: an undo of that has the new file again.
    pub made: Option<AgentSeen>,
    pub renamed: Option<Renamed>,
}

/// The path that a file had before agents renamed it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Renamed {
    pub from: FilePath,
    pub by: BTreeSet<AgentSeen>,
}

/// A file that an agent deleted, with all that is needed to have it again.
#[derive(Clone, Debug, PartialEq)]
pub struct DeletedFile {
    pub file: FilePath,
    pub by: AgentSeen,
    /// The text that it had, and what was to review in it.
    pub hunks: FileHunks,
    pub marks: FileMarks,
    pub path: ItsPath,
}

/// Whether the path of a deleted file is still its own.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ItsPath {
    /// What appears there next is the file again.
    Free,
    /// Another file was renamed to it since, and what happens there is that one's.
    Taken,
}

impl FileMarks {
    /// These once `agent` renamed the file, which was at `from`, to the path `to`. Two renames are one, from the first
    /// path, and a file that has its first path again was not renamed.
    pub fn renamed_by(self, agent: AgentSeen, from: &FilePath, to: &FilePath) -> FileMarks {
        let before = self.renamed.unwrap_or_else(|| Renamed {
            from: from.clone(),
            by: BTreeSet::new(),
        });
        let renamed = Renamed {
            by: before.by.into_iter().chain([agent]).collect(),
            from: before.from,
        };
        FileMarks {
            renamed: Some(renamed).filter(|renamed| renamed.from != *to),
            ..self
        }
    }

    /// These once a person renamed the file: its path is the one that they chose.
    pub fn renamed_by_a_person(self) -> FileMarks {
        FileMarks {
            renamed: None,
            ..self
        }
    }
}
