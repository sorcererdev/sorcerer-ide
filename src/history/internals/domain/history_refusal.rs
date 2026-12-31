//! Why the history feature refused a request.

use crate::documents::DocumentsRefusal;
use crate::workspace::{FilePath, Refusal};

use super::kept_version::VersionId;

/// Why a request to the history was refused. That there are no versions is no refusal: the answer then says why.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum HistoryRefusal {
    /// The place is not known, for this reason.
    Documents(DocumentsRefusal),
    NoSuchLine {
        file: FilePath,
        line: usize,
    },
    /// There is no such version, or it is of a file that has no history now.
    NoSuchVersion {
        version: VersionId,
    },
    /// The version is there and its text is not.
    TextNotThere,
    /// The version is the end of its definition, so it has no text to bring back.
    IsTheEnd,
    /// The definition has not the text now that the person had read as they chose a version to bring back.
    ChangedSinceRead,
    /// The file has no history, as `why` says: Git ignores it, or it is the editor's own.
    NeverKept {
        why: &'static str,
    },
    /// `why` is such as `another program has it in use`.
    CannotBeRead {
        why: String,
    },
}

impl HistoryRefusal {
    /// The refusal in plain words, as a person reads it.
    pub fn text(&self) -> String {
        match self {
            HistoryRefusal::Documents(refusal) => refusal.text(),
            HistoryRefusal::NoSuchLine { file, line } => format!("{file} has no line {line}"),
            HistoryRefusal::NoSuchVersion { .. } => "there is no such version".to_string(),
            HistoryRefusal::TextNotThere => "the text of this version is gone".to_string(),
            HistoryRefusal::IsTheEnd => {
                "it was gone in this version, so there is no text to bring back".to_string()
            }
            HistoryRefusal::ChangedSinceRead => {
                "the code has changed since this list was read".to_string()
            }
            HistoryRefusal::NeverKept { why } => why.to_string(),
            HistoryRefusal::CannotBeRead { why } => cannot_be_read_text(why),
        }
    }
}

pub fn cannot_be_read_text(why: &str) -> String {
    format!("the history cannot be read: {why}")
}

impl From<DocumentsRefusal> for HistoryRefusal {
    fn from(refusal: DocumentsRefusal) -> HistoryRefusal {
        HistoryRefusal::Documents(refusal)
    }
}

impl From<Refusal> for HistoryRefusal {
    fn from(refusal: Refusal) -> HistoryRefusal {
        HistoryRefusal::Documents(refusal.into())
    }
}
