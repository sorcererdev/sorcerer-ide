//! Why the notes feature refused a request.

use crate::workspace::Refusal;

/// Why a request to the notes feature was refused. No text of the notes is changed by a refused request.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum NotesRefusal {
    /// The files of the notes could not be made, read or written, for this reason.
    Workspace(Refusal),
}

impl NotesRefusal {
    /// The refusal in plain words, as a person reads it.
    pub fn text(&self) -> String {
        match self {
            NotesRefusal::Workspace(refusal) => refusal.text(),
        }
    }
}

impl From<Refusal> for NotesRefusal {
    fn from(refusal: Refusal) -> NotesRefusal {
        NotesRefusal::Workspace(refusal)
    }
}
