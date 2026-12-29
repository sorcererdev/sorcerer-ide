//! What is kept of a node so that it can be found again in another text of its file, and the nodes
//! of a file that can be found so.

use std::collections::HashMap;

use crate::kernel::hash::Hash;

use crate::kernel::tree::FILE_KIND;

use super::line_facts::LineFacts;
use super::node_line::NodeLine;
use super::open_file::SettledFile;
use super::refusal::Refusal;
use super::unit::{Unit, node_stood_for, unit_of};

/// The position of the file's own node, in every tree.
const THE_FILE: u32 = 0;

/// What is kept of a node so that it can be found again.
///
/// `now` in version A of `src/platform/adapters/fixed_clock.rs` is a `function_item` that begins
/// `fn now(&self) -> SystemTime {`, with the hash `76887934`, the first of its hash and the first of
/// its label. Wherever it moves in the file, it is the node with that hash.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NodeMark {
    /// The node's kind, such as `function_item`; `file` for the file's own node and the
    /// grammar's root.
    pub kind: String,
    /// The node's own first line, not its lead's: `fn now(&self) -> SystemTime {` for `now`. With
    /// the kind it is the node's label.
    pub first_line: String,
    /// The hash of the node, its lead left out.
    pub hash: Hash,
    /// Which one it is of the nodes like it.
    pub rank: Rank,
}

/// Which one a node is, from 1 down the file, among those of its kind with its hash, and among
/// those with its kind and first line. They are counted over [`MarkedNodes`].
///
/// Of three functions `fn a() {` in a row, where the first and the third have the same body, the
/// third is the second of its hash and the third of its label.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rank {
    pub of_the_hash: usize,
    pub of_the_label: usize,
}

impl NodeMark {
    /// The mark of the whole of `file`: that of its own node, which is the only one of its kind.
    pub fn of_the_file(file: &SettledFile) -> NodeMark {
        RanksGiven::default().mark(file.node_line(THE_FILE))
    }

    /// Whether this is the mark of a file's own node: no grammar has a node of that kind.
    pub fn is_of_the_file(&self) -> bool {
        self.kind == FILE_KIND
    }

    /// Whether the two nodes are of one kind and have the same hash.
    pub fn has_the_hash_of(&self, other: &NodeMark) -> bool {
        self.hash == other.hash && self.kind == other.kind
    }

    /// Whether the two nodes are of one kind and have the same first line.
    pub fn has_the_label_of(&self, other: &NodeMark) -> bool {
        self.kind == other.kind && self.first_line == other.first_line
    }
}

/// A node that fills whole lines, with its lead and the comment after it, and its mark.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MarkedNode {
    pub unit: Unit,
    pub mark: NodeMark,
}

/// Every node of a file that fills whole lines, in pre-order, with its mark.
///
/// This is the one set of nodes that ranks are counted over, both when a mark is made and when it is
/// looked for. A node is in it when it has a unit (see `unit_of`), so no root is, and when no node
/// around it covers the same bytes (see `node_stood_for`), so one stretch of text counts once. A
/// comment or an attribute on lines of its own is in it too, also when it leads another node.
///
/// In version A `now` is in it, and the `SystemTime` on line 35 is not. A file that does not parse
/// has none.
#[derive(Clone, Debug)]
pub struct MarkedNodes(Vec<MarkedNode>);

impl MarkedNodes {
    /// The nodes of `file`, all marked in one pass over its tree.
    pub fn of(file: &SettledFile, facts: &LineFacts) -> MarkedNodes {
        let mut ranks = RanksGiven::default();
        let units = every_position(file)
            .filter(|position| node_stood_for(file, *position) == *position)
            .filter_map(|position| unit_of(file, position, facts).ok());
        let marked = units.map(|unit| MarkedNode {
            mark: ranks.mark(file.node_line(unit.node)),
            unit,
        });
        MarkedNodes(marked.collect())
    }

    /// The node at `position`, if it fills whole lines.
    pub fn at(&self, position: u32) -> Option<&MarkedNode> {
        let index = self
            .0
            .binary_search_by_key(&position, |node| node.unit.node)
            .ok()?;
        self.0.get(index)
    }

    /// The nodes in pre-order.
    pub fn iter(&self) -> impl Iterator<Item = &MarkedNode> {
        self.0.iter()
    }
}

/// The node of `file` that the one at `position` stands for, with its mark. It is refused as
/// `unit_of` refuses it when it does not fill whole lines.
pub fn marked_node(
    file: &SettledFile,
    position: u32,
    facts: &LineFacts,
) -> Result<MarkedNode, Refusal> {
    let unit = unit_of(file, node_stood_for(file, position), facts)?;
    let nodes = MarkedNodes::of(file, facts);
    let marked = nodes
        .at(unit.node)
        .expect("a node with a unit that stands for itself is among the marked nodes");
    Ok(marked.clone())
}

fn every_position(file: &SettledFile) -> impl Iterator<Item = u32> {
    0..file.tree().nodes().len() as u32
}

/// How many nodes of each hash and of each label have been given their rank, on the way down a file.
#[derive(Default)]
struct RanksGiven {
    of_the_hash: HashMap<(String, Hash), usize>,
    of_the_label: HashMap<(String, String), usize>,
}

impl RanksGiven {
    /// The mark of `node`, the next one down the file.
    fn mark(&mut self, node: NodeLine) -> NodeMark {
        let hash = node.id.hash;
        let alike = self.of_the_hash.entry((node.kind.clone(), hash));
        let of_the_hash = one_more(alike.or_default());
        let label = (node.kind.clone(), node.first_line.clone());
        let of_the_label = one_more(self.of_the_label.entry(label).or_default());
        NodeMark {
            kind: node.kind,
            first_line: node.first_line,
            hash,
            rank: Rank {
                of_the_hash,
                of_the_label,
            },
        }
    }
}

fn one_more(count: &mut usize) -> usize {
    *count += 1;
    *count
}
