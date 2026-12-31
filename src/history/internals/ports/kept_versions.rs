//! The kept versions port: what the history has, read back.

use crate::history::internals::domain::kept_version::{
    DefinitionNamed, KeptVersion, TextOfAVersion, VersionId,
};
use crate::history::internals::domain::not_kept::NotKept;

/// Reads what the version store keeps.
///
/// Many threads call it, each for a person who waits. So nothing here waits for a change that is being written, and nothing
/// here begins a store where there is none: a project without one has no versions. An `Err` says why nothing can be read.
pub trait KeptVersions: Send + Sync {
    /// The newest versions of the definition that is there now, the newest first, `most` at the most. They are those that it
    /// had under other names and in other files too. Empty for one that the store does not have.
    fn newest(&self, of: &DefinitionNamed, most: usize) -> Result<Vec<KeptVersion>, NotKept>;
    /// `None` where the store has no such version.
    fn version(&self, id: VersionId) -> Result<Option<KeptVersion>, NotKept>;
    /// The whole text of a version. It is `NotThere` where the store has no such version.
    fn text_of(&self, id: VersionId) -> Result<TextOfAVersion, NotKept>;
}
