//! Finding the nodes of blocks again, once their file has new nodes (§5.2 of the pieces design). A
//! block whose edges were kept is at most divided; any other is looked for in the whole file.

use std::iter;
use std::ops::Range;

use super::deletion::bytes_of_lines;
use super::line_facts::LineFacts;
use super::node_mark::{MarkedNode, MarkedNodes, NodeMark, Rank};
use super::open_file::SettledFile;
use super::unit::{is_a_root, nodes_that_lead};
use super::whole_lines::WholeLines;

/// A block whose node is to be found again.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NodeSought {
    /// The mark of the node as it was last found.
    pub mark: NodeMark,
    /// Whether the block is the whole file, which is found wherever its file has a text.
    pub whole_file: bool,
    /// What is known of the block's edges.
    pub edges: EdgesKept,
}

/// Whether every change since a block's node was last found left both of the block's edges in bytes
/// that were kept exactly.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum EdgesKept {
    /// It did, and these are the block's bytes in the text now: whole lines, or none.
    Trusted(Range<usize>),
    /// It did not, or nothing is known: a guessed edit went over an edge, or the core has just begun.
    Unknown,
}

/// Where a block is now.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum NodeFound {
    /// The block is these lines.
    Here(WholeLines),
    /// The block holds several nodes now. The parts are down the file and cover the block's bytes, none
    /// left out and none twice.
    Divided {
        parts: Vec<WholeLines>,
        /// The index in `parts` of the one that is the block's own.
        own: usize,
    },
    /// No node of the file is the block's.
    Nowhere,
}

/// Finds the node of each block `sought` in `file`, in their order.
///
/// With `later` typed below `now` in version A, the block of `now` is bytes 986 to 1,068. It is divided:
/// `now` and the blank line, 986 to 1,045, are its own part, and `later` is 1,045 to 1,068. After a
/// checkout nothing is known of the edges, and `now` is wherever a node has its hash, or else its first
/// line.
pub fn find_nodes(file: &SettledFile, facts: &LineFacts, sought: &[NodeSought]) -> Vec<NodeFound> {
    let nodes = Nodes {
        file,
        marked: MarkedNodes::of(file, facts),
        leads_another: nodes_that_lead(file, facts),
    };
    sought.iter().map(|block| nodes.find(block)).collect()
}

/// The nodes that a block is looked for among.
struct Nodes<'a> {
    file: &'a SettledFile,
    marked: MarkedNodes,
    /// For each node of the file, by its position, whether it leads another.
    leads_another: Vec<bool>,
}

impl Nodes<'_> {
    fn find(&self, block: &NodeSought) -> NodeFound {
        if block.whole_file {
            return NodeFound::Here(WholeLines::of_the_file(self.file));
        }
        match &block.edges {
            EdgesKept::Trusted(bytes) => self.find_inside(bytes, &block.mark),
            EdgesKept::Unknown => match most_like(&self.marked, &block.mark) {
                Some(node) => NodeFound::Here(WholeLines::of_node(self.file, node)),
                None => NodeFound::Nowhere,
            },
        }
    }

    /// What the block of `bytes`, whose edges are trusted, holds now. It keeps every byte: with one node
    /// in it, it takes that node's mark, and with none it keeps its own.
    fn find_inside(&self, bytes: &Range<usize>, mark: &NodeMark) -> NodeFound {
        let whole = |mark: &NodeMark| {
            NodeFound::Here(WholeLines::of_stretch(
                self.file,
                bytes.clone(),
                mark.clone(),
            ))
        };
        match &self.outermost_inside(bytes)[..] {
            [] => whole(mark),
            [only] => whole(&only.mark),
            several => NodeFound::Divided {
                parts: self.parts_of(bytes, several),
                own: own_among(several, mark),
            },
        }
    }

    /// The outermost nodes that fill whole lines inside `bytes`, down the file.
    fn outermost_inside(&self, bytes: &Range<usize>) -> Vec<&MarkedNode> {
        let mut inside = Vec::new();
        let mut position = 0;
        while let Some(node) = self.file.tree().nodes().get(position as usize) {
            if node.range.start >= bytes.end {
                break;
            }
            position = match self.step(position, bytes) {
                Step::Into => position + 1,
                Step::Over => node.end,
                Step::Take(found) => {
                    inside.push(found);
                    node.end
                }
            };
        }
        inside
    }

    /// What to do with the node at `position` on the way to the outermost ones inside `bytes`.
    ///
    /// A node that leads another goes with it, so it is stepped over whole: of an attribute that runs
    /// over several lines, none of those lines is a node to divide the block by.
    ///
    /// A node is inside by its own lines, without its lead. A doc comment that an agent puts above the
    /// block of `now` is outside the block, and `now` is still inside it.
    fn step(&self, position: u32, bytes: &Range<usize>) -> Step<'_> {
        if is_a_root(self.file, position) {
            return Step::Into;
        }
        let ends_above = self.file.tree().nodes()[position as usize].range.end <= bytes.start;
        if ends_above || self.leads_another[position as usize] {
            return Step::Over;
        }
        let own_lines = bytes_of_lines(self.file, self.file.lines(position));
        let is_inside = bytes.start <= own_lines.start && own_lines.end <= bytes.end;
        match self.marked.at(position) {
            Some(found) if is_inside => Step::Take(found),
            _ => Step::Into,
        }
    }

    /// `bytes` in one part for each of `nodes`. A part starts at its node's lead and ends where the next
    /// begins, so lines of no node stay with the node above them; those above the first node are the
    /// first part's.
    fn parts_of(&self, bytes: &Range<usize>, nodes: &[&MarkedNode]) -> Vec<WholeLines> {
        let start_of = |node: &&MarkedNode| self.file.line_range(node.unit.first_line).start;
        let below_the_first = || nodes.iter().skip(1).map(start_of);
        let starts = iter::once(bytes.start).chain(below_the_first());
        let ends = below_the_first().chain(iter::once(bytes.end));
        starts
            .zip(ends)
            .zip(nodes)
            .map(|((start, end), node)| {
                WholeLines::of_stretch(self.file, start..end, node.mark.clone())
            })
            .collect()
    }
}

/// Where to go from a node on the way down a tree.
enum Step<'a> {
    /// To the first node inside it.
    Into,
    /// To the node after it and all that is inside it.
    Over,
    /// The same, with this node taken.
    Take(&'a MarkedNode),
}

/// The index of the one of `nodes`, which are not none, that is the block's own: the first with the kind
/// and hash of `mark`; else with its kind and first line; else of its kind; else the first.
fn own_among(nodes: &[&MarkedNode], mark: &NodeMark) -> usize {
    let first = |is_like: fn(&NodeMark, &NodeMark) -> bool| {
        nodes.iter().position(|node| is_like(&node.mark, mark))
    };
    first(NodeMark::has_the_hash_of)
        .or_else(|| first(NodeMark::has_the_label_of))
        .or_else(|| first(|node, mark| node.kind == mark.kind))
        .unwrap_or(0)
}

/// The node of the file with the kind and hash of `mark`; when no node has them, the one with its kind
/// and first line. See [`one_of_the_alike`] for several.
fn most_like<'a>(nodes: &'a MarkedNodes, mark: &NodeMark) -> Option<&'a MarkedNode> {
    let with_the_hash: Vec<_> = nodes
        .iter()
        .filter(|node| node.mark.has_the_hash_of(mark))
        .collect();
    if !with_the_hash.is_empty() {
        return one_of_the_alike(&with_the_hash, mark, |rank| rank.of_the_hash);
    }
    let with_the_label: Vec<_> = nodes
        .iter()
        .filter(|node| node.mark.has_the_label_of(mark))
        .collect();
    one_of_the_alike(&with_the_label, mark, |rank| rank.of_the_label)
}

/// The only one of `alike`, or of several the one with the same rank as `mark`. With two functions left
/// that are alike, one that was the third of three is neither: a wrong block is worse than a lost one.
fn one_of_the_alike<'a>(
    alike: &[&'a MarkedNode],
    mark: &NodeMark,
    rank_of: fn(&Rank) -> usize,
) -> Option<&'a MarkedNode> {
    match alike {
        [only] => Some(only),
        several => several
            .iter()
            .find(|node| rank_of(&node.mark.rank) == rank_of(&mark.rank))
            .copied(),
    }
}
