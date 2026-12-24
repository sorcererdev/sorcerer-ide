//! Held nodes: the id of a node as an author read it, written short.

use crate::kernel::hex_start::HexStart;

/// The id of a node as an author holds it: its position, and the starts of its version and its
/// hash as they were typed. `106@5613ed51.76887934` is position 106, in the version that starts
/// `5613ed51`, with the hash that starts `76887934`.
///
/// It names a node only together with the file it is in, since an id does not say which file
/// that is. Whether it still names a node of the file now is the version check's answer.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HeldNode {
    /// The node's place in the tree it was read from, in pre-order. The file node is 0.
    pub position: u32,
    /// The start of the version of the text the node was read in.
    pub version: HexStart,
    /// The start of the node's hash.
    pub hash: HexStart,
}
