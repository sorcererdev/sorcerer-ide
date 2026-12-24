//! A node as it is now: what a read gives back, and what a refused change shows.

use crate::kernel::node_id::NodeId;

/// One node of a file as it is now: its id in the current version, its text and its lines.
/// `now` in version A is position 106, lines `(35, 37)`, with the text
/// `fn now(&self) -> SystemTime {` and the two lines below it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NodeNow {
    /// The node's id in the current version.
    pub id: NodeId,
    /// The node's text, exactly as the file holds it.
    pub text: String,
    /// Its first and last lines, counted from 1, both included.
    pub lines: (usize, usize),
}
