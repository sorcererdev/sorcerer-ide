//! Node ids: the name of one node in one version of a file, worked out from the tree and never
//! generated.

use super::hash::{Hash, Version};

/// One node of one version: the version of the text, the node's position in that version's tree
/// (in pre-order, with the file node at 0) and the node's hash.
///
/// An id is good only in its own version. The second test of the spec's example file is
/// position 41 of version A; after a test is inserted above it, the same test is position 63 of a
/// new version with a new id, and the old id is not found in the new tree. Linking the two is the
/// work of carrying nodes across a change, not of the id.
///
/// The hash guards against a tree of the same version built another way, such as by a newer
/// grammar: if the node now at the position is a different node, its hash differs and the id is
/// not found, rather than naming the wrong node.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct NodeId {
    /// The version of the text the node is in.
    pub version: Version,
    /// The node's place in the tree, in pre-order. The file node is 0.
    pub position: u32,
    /// The hash of the node's kind and bytes.
    pub hash: Hash,
}
