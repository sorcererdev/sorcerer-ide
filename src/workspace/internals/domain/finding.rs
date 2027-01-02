//! Finding the nodes of blocks again, once their file has new nodes (§5.2 of the pieces design). A
//! block whose edges were kept is at most divided; any other is looked for in the whole file.

use std::iter;
use std::ops::Range;

use crate::kernel::hash::Version;

use super::changes::LastChange;
use super::line_facts::LineFacts;
use super::node_mark::{MarkedNode, MarkedNodes, NodeMark, Rank};
use super::open_file::SettledFile;
use super::unit::is_a_root;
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
    /// It did, or a person typed in the block since the last that did not, and what they typed is to stay in
    /// it. These are the block's bytes in the text now: whole lines, or none. For as long as a
    /// line end beside the block is deleted, an edge is inside a line. The block then keeps its bytes as
    /// ever, and its node is the one whose own bytes it has, though that one's line goes on past them.
    Trusted(Range<usize>),
    /// It did not, or nothing is known: a guessed edit went over an edge, or the core has just begun.
    Unknown,
}

/// What [`MarkedFile::nodes_found`] found.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum NodesFound {
    /// The text is another than the one asked of, or typed edits waited in it. A later event brings the
    /// finding.
    NotNow,
    /// For each node sought, in their order.
    Found(Vec<NodeFound>),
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

/// A file as it was at one moment, with all that finding needs worked out: its nodes that fill whole
/// lines, each with its mark. It is a value, and what is done to the file
/// later does not change it.
#[derive(Clone, Debug)]
pub struct MarkedFile {
    /// `None` when typed edits waited in the file, whose nodes were not known then.
    nodes: Option<Nodes>,
}

impl MarkedFile {
    /// `file` with its nodes marked. This is where the time of a finding goes: it grows with the file,
    /// and not with the blocks that are then looked for.
    pub fn of(file: SettledFile, facts: &LineFacts) -> MarkedFile {
        let nodes = Nodes {
            marked: MarkedNodes::of(&file, facts),
            facts: *facts,
            file,
        };
        MarkedFile { nodes: Some(nodes) }
    }

    /// A file that typed edits waited in, with nothing marked. Nothing is found in it.
    pub fn with_edits_waiting() -> MarkedFile {
        MarkedFile { nodes: None }
    }

    /// Whether typed edits waited in the file, so that nothing will be found in it.
    pub fn has_edits_waiting(&self) -> bool {
        self.nodes.is_none()
    }

    /// Finds the node of each block `sought`, in their order, for a caller whose blocks are measured in
    /// the text of `version` that holds the changes up to `last_change`. When this file is of another
    /// text, or of the same text at another time, the answer is `NotNow`.
    ///
    /// With `later` typed below `now` in version A, the block of `now` is bytes 986 to 1,068. It is
    /// divided: `now` and the blank line, 986 to 1,045, are its own part, and `later` is 1,045 to 1,068.
    /// After a checkout nothing is known of the edges, and `now` is wherever a node has its hash, or else
    /// its first line.
    ///
    /// It takes no lock and reads nothing but this value.
    pub fn nodes_found(
        &self,
        version: Version,
        last_change: LastChange,
        sought: &[NodeSought],
    ) -> NodesFound {
        match &self.nodes {
            Some(nodes) if nodes.are_of(version, last_change) => {
                NodesFound::Found(sought.iter().map(|block| nodes.find(block)).collect())
            }
            _ => NodesFound::NotNow,
        }
    }
}

/// The nodes that a block is looked for among.
#[derive(Clone, Debug)]
struct Nodes {
    file: SettledFile,
    marked: MarkedNodes,
    facts: LineFacts,
}

impl Nodes {
    fn are_of(&self, version: Version, last_change: LastChange) -> bool {
        self.file.changes.last_change() == last_change && self.file.text().version() == version
    }

    fn find(&self, block: &NodeSought) -> NodeFound {
        if block.whole_file {
            return NodeFound::Here(WholeLines::of_the_file(&self.file));
        }
        match &block.edges {
            EdgesKept::Trusted(bytes) => self.find_inside(bytes, &block.mark),
            EdgesKept::Unknown => match most_like(&self.marked, &block.mark) {
                Some(node) => NodeFound::Here(WholeLines::of_node(&self.file, node)),
                None => NodeFound::Nowhere,
            },
        }
    }

    /// What the block of `bytes`, whose edges are trusted, holds now. It keeps every byte. With one node
    /// in it, it takes that node's mark. With nothing but comments and attributes it takes that of the
    /// first, so the block of a comment above a function goes on having the comment's mark. With nothing
    /// in it, or with two nodes on one line, it keeps its own.
    fn find_inside(&self, bytes: &Range<usize>, mark: &NodeMark) -> NodeFound {
        let whole = |mark: &NodeMark| {
            NodeFound::Here(WholeLines::of_stretch(
                &self.file,
                bytes.clone(),
                mark.clone(),
            ))
        };
        let Some(nodes) = self.nodes_to_divide_by(bytes) else {
            return whole(mark);
        };
        match &nodes[..] {
            [] => whole(
                self.first_comment_inside(bytes)
                    .map_or(mark, |node| &node.mark),
            ),
            [only] => whole(&only.mark),
            several => NodeFound::Divided {
                parts: self.parts_of(bytes, several),
                own: own_among(several, mark),
            },
        }
    }

    /// The nodes that the block of `bytes` is divided by: the outermost ones inside it that fill
    /// their lines, comments and attributes left out. `None` when two of the outermost share a line, as
    /// the block cannot be parted there: `later` typed on the line of `now`'s closing bracket.
    ///
    /// A node is passed over first when it shares a line with a node around it that reaches outside and
    /// begins or ends there. In a block that ends with the line `[t2] # why`, whose pairs are below the
    /// block, the key `t2` is such a node.
    fn nodes_to_divide_by(&self, bytes: &Range<usize>) -> Option<Vec<&MarkedNode>> {
        let outermost = self.outermost_inside(bytes);
        if self.two_share_a_line(&outermost) {
            return None;
        }
        let but_for_comments = outermost
            .into_iter()
            .filter(|node| !self.is_a_comment(*node));
        Some(
            but_for_comments
                .filter_map(|node| self.marked.at(node))
                .collect(),
        )
    }

    /// The outermost nodes inside `bytes`, down the file, comments and attributes too.
    fn outermost_inside(&self, bytes: &Range<usize>) -> Vec<u32> {
        let mut inside = Vec::new();
        let mut position = 0;
        while let Some(node) = self.file.tree().nodes().get(position as usize) {
            if node.range.start >= bytes.end {
                break;
            }
            position = match self.step(position, bytes) {
                Step::Into => position + 1,
                Step::Over => node.end,
                Step::Take => {
                    inside.push(position);
                    node.end
                }
            };
        }
        inside
    }

    /// What to do with the node at `position` on the way to the outermost ones inside `bytes`.
    ///
    /// It goes only into a node that reaches outside `bytes`, and takes one that is inside them or is
    /// a comment. It passes over one that stands on the line where the node around it, which reaches
    /// outside, begins or ends: that line is the outer node's. No node further out need be asked, as
    /// one that begins or ends on the line has the parent do so too.
    ///
    /// No comment or attribute divides a block. One that leads a node goes with it, and any other is
    /// kept with the part above it: whoever writes the comment first has not begun a new block. It is
    /// taken whole, as an attribute may run over several lines with nodes on them.
    ///
    /// A node is inside by its own bytes, without its lead. A doc comment that an agent puts above the
    /// block of `now` is outside the block, and `now` is still inside it.
    fn step(&self, position: u32, bytes: &Range<usize>) -> Step {
        if is_a_root(&self.file, position) {
            return Step::Into;
        }
        if self.file.tree().nodes()[position as usize].range.end <= bytes.start {
            return Step::Over;
        }
        if self.is_a_comment(position) {
            return Step::Take;
        }
        if !self.is_inside(position, bytes) {
            return Step::Into;
        }
        if self.is_on_an_edge_line_of_its_parent(position) {
            return Step::Over;
        }
        Step::Take
    }

    /// Whether the node at `position` shares a line with the start or the end of the node around it,
    /// which is no root. In `fn g(x: u8) {` with the body below it, both `g` and `(x: u8)` do.
    ///
    /// A node that fills whole lines shares none. The first pair of a YAML mapping begins where the
    /// mapping does, and is still a node to divide by.
    fn is_on_an_edge_line_of_its_parent(&self, position: u32) -> bool {
        if self.marked.at(position).is_some() {
            return false;
        }
        let (first, last) = self.file.lines(position);
        self.file.tree().nodes()[position as usize]
            .parent
            .filter(|parent| !is_a_root(&self.file, *parent))
            .map(|parent| self.file.lines(parent))
            .is_some_and(|parent| parent.0 == first || parent.1 == last)
    }

    /// Whether two neighbors among the `outermost` nodes stand on one line and cannot be parted, as one
    /// of them does not fill whole lines. A function and the comment after it can stay together, and so
    /// can two comments.
    fn two_share_a_line(&self, outermost: &[u32]) -> bool {
        let is_unmarked = |node: &u32| !self.is_a_comment(*node) && self.marked.at(*node).is_none();
        outermost.windows(2).any(|pair| {
            pair.iter().any(is_unmarked) && self.file.lines(pair[0]).1 == self.file.lines(pair[1]).0
        })
    }

    /// The first comment or attribute that fills whole lines inside `bytes`.
    fn first_comment_inside(&self, bytes: &Range<usize>) -> Option<&MarkedNode> {
        self.marked.iter().find(|node| {
            let position = node.unit.node;
            self.is_a_comment(position) && self.is_inside(position, bytes)
        })
    }

    /// Whether the node at `position` is a comment or an attribute: of a kind that can lead another node,
    /// whether it does or not, or of a kind that never does, as an inner attribute.
    fn is_a_comment(&self, position: u32) -> bool {
        let kind = self.file.tree().kind(position);
        self.facts.is_leading_kind(kind) || self.facts.is_inner_attribute_kind(kind)
    }

    /// Whether all bytes of the node at `position`, its lead left out, are inside `bytes`. Its last line
    /// may go on past them, when the line end after it was deleted. A line end that the node itself ends with, as a
    /// doc comment does in Rust, may be outside them too.
    fn is_inside(&self, position: u32, bytes: &Range<usize>) -> bool {
        let node = &self.file.tree().nodes()[position as usize].range;
        bytes.contains(&node.start)
            && (node.end <= bytes.end || self.is_a_line_end(bytes.end..node.end))
    }

    fn is_a_line_end(&self, bytes: Range<usize>) -> bool {
        bytes.len() <= 2 && matches!(&*self.file.slice(bytes), "\n" | "\r\n")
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
                WholeLines::of_stretch(&self.file, start..end, node.mark.clone())
            })
            .collect()
    }
}

/// Where to go from a node on the way down a tree.
enum Step {
    /// To the first node inside it.
    Into,
    /// To the node after it and all that is inside it.
    Over,
    /// The same, with this node taken.
    Take,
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

/// The whole lines of the node of `file` that is most like `mark`: what a block whose edges are not known is found by.
pub fn lines_most_like(
    file: &SettledFile,
    facts: &LineFacts,
    mark: &NodeMark,
) -> Option<WholeLines> {
    let marked = MarkedNodes::of(file, facts);
    most_like(&marked, mark).map(|node| WholeLines::of_node(file, node))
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
