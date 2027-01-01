//! Held nodes: the id of a node as an author read it, written short.

use crate::kernel::hex_start::{HexStart, HexStartError};
use crate::kernel::node_id::NodeId;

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

impl HeldNode {
    /// The node `id`, held with all of its version and its hash: what the core itself has read and asks for next.
    pub fn of(id: NodeId) -> HeldNode {
        let whole = |digits: String| {
            HexStart::parse(&digits).expect("a version and a hash are written as 32 hex digits")
        };
        HeldNode {
            position: id.position,
            version: whole(id.version.to_string()),
            hash: whole(id.hash.to_string()),
        }
    }
}

/// A place beside a node, for new code: directly above it, or directly below. `After` the held
/// node `113@f5742195.5ba67b5e` is below the second test of `tests/clock.rs`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Beside {
    Before(HeldNode),
    After(HeldNode),
}

impl Beside {
    /// The node the place is beside.
    pub fn node(&self) -> &HeldNode {
        match self {
            Beside::Before(node) | Beside::After(node) => node,
        }
    }
}

/// A node's id in its short form, `106@5613ed51.76887934`: the position, then the first 8 digits
/// of the version and of the hash. An author can type or send it back, as [`ShortForm`] reads it.
pub fn short_id(id: &NodeId) -> String {
    let version = id.version.to_string();
    let hash = id.hash.to_string();
    format!("{}@{}.{}", id.position, &version[..8], &hash[..8])
}

/// The short text form of a node id, taken apart but not yet judged: `106@5613ed51.76887934` is
/// position 106, version digits `5613ed51` and hash digits `76887934`.
///
/// `parse` checks the shape only (a number, `@`, some digits, `.`, some digits), so that
/// `106@5613.76887934` parses. `held` then judges the digits: those are too short, so it refuses.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ShortForm<'a> {
    pub position: u32,
    pub version: &'a str,
    pub hash: &'a str,
}

impl<'a> ShortForm<'a> {
    /// The parts of `text`, or `None` when it is not `<position>@<version>.<hash>` with a whole
    /// number first and something on each side of the dot.
    pub fn parse(text: &'a str) -> Option<ShortForm<'a>> {
        let (position, ids) = text.split_once('@')?;
        let (version, hash) = ids.split_once('.')?;
        if version.is_empty() || hash.is_empty() {
            return None;
        }
        Some(ShortForm {
            position: position.parse().ok()?,
            version,
            hash,
        })
    }

    /// The node held, when the version and the hash are each 8 to 32 hex digits; otherwise why
    /// the version, or failing that the hash, is not a start.
    pub fn held(&self) -> Result<HeldNode, HexStartError> {
        Ok(HeldNode {
            position: self.position,
            version: HexStart::parse(self.version)?,
            hash: HexStart::parse(self.hash)?,
        })
    }
}
