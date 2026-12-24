//! A node as one line of a list: what `nodes` lists, and how a command names the nodes it made.

use crate::kernel::node_id::NodeId;

/// One node as `nodes` lists it. `now` in version A is position 106, of kind `function_item`, on
/// lines 35 to 37, with the first line `fn now(&self) -> SystemTime {`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NodeLine {
    /// The node's id in the file's current version.
    pub id: NodeId,
    /// Its kind, such as `function_item`. Node 0 is `file`.
    pub kind: String,
    /// Its first and last lines, counted from 1, both included.
    pub lines: (usize, usize),
    /// Its text up to the first line end.
    pub first_line: String,
}
