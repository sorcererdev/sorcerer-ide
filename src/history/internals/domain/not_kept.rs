//! Why the store did not keep a change.

/// Why a change was not kept. Each `why` is for a person to read, such as `the disk is full`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum NotKept {
    /// Another try may do it, as when the disk is full or another program has the store in use.
    TryAgain { why: String },
    /// No try will do it before the core starts again, as with a store that a newer core wrote.
    NoStore { why: String },
    /// This change will never be kept, and the next one may be.
    Refused { why: String },
}

impl NotKept {
    pub fn why(self) -> String {
        match self {
            NotKept::TryAgain { why } | NotKept::NoStore { why } | NotKept::Refused { why } => why,
        }
    }
}
