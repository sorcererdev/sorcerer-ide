//! A file with the nodes that can be named in it now: all of them, or the file alone when typed edits
//! broke it.

use super::author::Author;
use super::file_path::FilePath;
use super::held_node::HeldNode;
use super::open_file::SettledFile;
use super::refusal::Refusal;

/// The position of the file's own node, in every tree.
const THE_FILE: u32 = 0;

/// A file with the nodes that can be named in it now.
///
/// Whoever can do with the file as one node, to read, replace or delete it whole, takes this as it
/// is. Whoever needs a node inside it asks for [`FileInNodes::with_every_node`], which refuses a file
/// typed broken.
#[derive(Clone, Debug)]
pub enum FileInNodes {
    /// The file with the nodes of its text. One that has not parsed since it was opened is settled
    /// too, and has one node.
    Settled(SettledFile),
    /// The file parsed, and then typed edits broke it. They wait in the open file, which still has the
    /// tree and the steps from before them.
    TypedBroken {
        /// The file as one node, to be used and not kept: an id read before the edits cannot be
        /// followed in it. Only the file with a change made to it may take the open file's place.
        whole: SettledFile,
        /// Who typed the last of the edits.
        by: Author,
    },
}

impl FileInNodes {
    /// The file with the nodes it has now.
    pub fn file(&self) -> &SettledFile {
        match self {
            FileInNodes::Settled(file) | FileInNodes::TypedBroken { whole: file, .. } => file,
        }
    }

    /// Who typed last, when typed edits broke the file.
    pub fn typed_broken_by(&self) -> Option<Author> {
        match self {
            FileInNodes::Settled(_) => None,
            FileInNodes::TypedBroken { by, .. } => Some(*by),
        }
    }

    /// The file with the nodes it has now, for a change to be made to it.
    ///
    /// The one node of a file typed broken is to be used and never kept in the open files: only the
    /// file with a change made to it may take the open file's place. Kept as it is, it would end the
    /// chain of steps though nothing was replaced. With `(` typed into version A, an id of `at` read
    /// before would then not be followed once `)` is typed.
    pub fn into_file(self) -> SettledFile {
        match self {
            FileInNodes::Settled(file) | FileInNodes::TypedBroken { whole: file, .. } => file,
        }
    }

    /// The file at `path` with every node of its text, or `NotParsing` when typed edits broke it.
    pub fn with_every_node(self, path: &FilePath) -> Result<SettledFile, Refusal> {
        match self {
            FileInNodes::Settled(file) => Ok(file),
            FileInNodes::TypedBroken { by, .. } => Err(not_parsing(path, by)),
        }
    }

    /// Where the node `held` names is now in the file at `path`, for a change that overwrites or
    /// removes it (see `SettledFile::unchanged_node`).
    ///
    /// In a file typed broken, an id at position 0 names the file, whatever version it was read in.
    /// With `(` typed into version A, the file's id read since is let through, and the one read in
    /// version A is refused as `NodeChanged`. An id of `at` is refused as `NotParsing`.
    pub fn unchanged_node(&self, held: &HeldNode, path: &FilePath) -> Result<u32, Refusal> {
        match self {
            FileInNodes::Settled(file) => file.unchanged_node(held),
            FileInNodes::TypedBroken { whole, by } => {
                refuse_a_node_inside(held, path, *by)?;
                refuse_another_text(held, whole)?;
                Ok(THE_FILE)
            }
        }
    }

    /// Where the node `held` names is now in the file at `path`, whatever its text, for a read of it
    /// (see `SettledFile::followed_for_certain`). In a file typed broken, any id at position 0 names
    /// the file, and every other is refused as `NotParsing`.
    pub fn followed_for_certain(&self, held: &HeldNode, path: &FilePath) -> Result<u32, Refusal> {
        match self {
            FileInNodes::Settled(file) => file.followed_for_certain(held),
            FileInNodes::TypedBroken { by, .. } => {
                refuse_a_node_inside(held, path, *by)?;
                Ok(THE_FILE)
            }
        }
    }
}

/// Goes on only with an id of the file's own node.
fn refuse_a_node_inside(held: &HeldNode, path: &FilePath, by: Author) -> Result<(), Refusal> {
    if held.position == THE_FILE {
        Ok(())
    } else {
        Err(not_parsing(path, by))
    }
}

/// Goes on only when `held`, an id of the file's own node, was read in the text that `whole` has.
fn refuse_another_text(held: &HeldNode, whole: &SettledFile) -> Result<(), Refusal> {
    let now = whole.tree().id(THE_FILE);
    if held.version.fits(&now.version.hash()) && held.hash.fits(&now.hash) {
        Ok(())
    } else {
        Err(Refusal::NodeChanged {
            now: whole.node_now(THE_FILE),
        })
    }
}

fn not_parsing(path: &FilePath, by: Author) -> Refusal {
    Refusal::NotParsing {
        file: path.clone(),
        author: Some(by),
    }
}
