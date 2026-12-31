//! The definition names port: which definitions a text has, under the names that the store has them by.

use crate::history::internals::domain::named_parts::TextInParts;
use crate::workspace::FilePath;

/// Finds the definitions of a text as the store does when a change of it is kept. The editor's own names are others: where
/// the two did not agree, a person would see the versions of another definition.
pub trait DefinitionNames: Send + Sync {
    /// `text` as that of `file`, in its definitions. It reads no disk.
    fn in_parts(&self, file: &FilePath, text: String) -> TextInParts;
}
