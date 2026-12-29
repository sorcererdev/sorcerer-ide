//! The syntax tree: plain data built from the spans a parser supplies. The kernel parses nothing
//! itself; it checks that the spans nest, adds the file node and hashes every node from the
//! leaves up.

use std::collections::HashMap;
use std::ops::Range;

use super::hash::{Hash, Version};
use super::node_id::NodeId;
use super::text::Text;

/// Whether the parser read the whole text without an error.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Parse {
    Clean,
    Broken,
}

/// One node of a tree. Its kind is kept by the tree: see [`Tree::kind`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Node {
    /// The bytes the node covers.
    pub range: Range<usize>,
    /// The position of the node's parent, or `None` for the file node.
    pub parent: Option<u32>,
    /// One past the position of its last descendant, so its descendants are the positions from
    /// its own plus 1 up to `end`. A node with no children has `end` equal to its position plus 1.
    pub end: u32,
    /// The hash of the node's kind, its own bytes and its children's hashes.
    pub hash: Hash,
}

/// Why a list of spans was refused. `span` is the index of the first bad span in the list given.
#[derive(Debug, PartialEq, Eq)]
pub enum TreeError {
    /// The span ends past the end of the text.
    OutsideTheText { span: usize },
    /// The span overlaps an earlier span without lying inside it, or starts before an earlier
    /// span that is not its parent ends.
    NotNested { span: usize },
    /// The span ends before it starts.
    Backwards { span: usize },
    /// The span starts or ends in the middle of a character, such as the second byte of `€`.
    InsideACharacter { span: usize },
}

/// The syntax tree of one version of a file: its nodes in pre-order, each with a kind. Node 0 is
/// the kernel's own, of kind `file`, and covers the whole text. A tree that exists is always well
/// formed: its nodes nest and lie inside the text.
#[derive(Clone, Debug)]
pub struct Tree {
    version: Version,
    parse: Parse,
    nodes: Vec<Node>,
    /// For each node, an index into `kind_names`.
    kinds: Vec<u32>,
    /// Each kind once, in the order it first appears.
    kind_names: Vec<String>,
}

/// The name of the kind of node 0, which covers the whole text.
pub const FILE_KIND: &str = "file";

/// The tags that tell, inside a node's hash, a stretch of the node's own bytes from a child's
/// hash.
const OWN_BYTES_TAG: u8 = 0;
const CHILD_TAG: u8 = 1;

impl Tree {
    /// The tree of `text` from `spans`, the (kind, range) of each node a parser found, in
    /// pre-order. Node 0, of kind `file`, is added over the whole text; spans of zero width (such
    /// as a missing `)`) are left out, and nothing else is. Spans that share a range nest in the
    /// order given, the first outermost.
    ///
    /// A node's hash covers its kind, its own bytes and its children's hashes. So two nodes of one
    /// kind, over equal bytes and with the same nodes inside them, hash equal, wherever they are.
    /// It is worked out from the leaves up, once for each node, so building takes time in
    /// proportion to the length of the text.
    ///
    /// ```
    /// use sorcerer_ide::kernel::text::Text;
    /// use sorcerer_ide::kernel::tree::{Parse, Tree};
    ///
    /// let text = Text::new("f(x) + f(x)");
    /// let spans = [("call", 0..4), ("name", 2..3), ("call", 7..11), ("name", 9..10)];
    /// let tree = Tree::build(&text, &spans, Parse::Clean).unwrap();
    ///
    /// assert_eq!(tree.nodes().len(), 5);
    /// assert_eq!(tree.kind(3), "call");
    /// assert_eq!(tree.nodes()[3].parent, Some(0));
    /// assert_eq!(tree.nodes()[1].hash, tree.nodes()[3].hash);
    /// ```
    pub fn build(
        text: &Text,
        spans: &[(&str, Range<usize>)],
        parse: Parse,
    ) -> Result<Tree, TreeError> {
        let bytes = text.to_string();
        check_spans(&bytes, spans)?;
        let shape = Shape::of_nested_spans(bytes.len(), spans)?;
        let hashes = hashes_from_the_leaves(bytes.as_bytes(), &shape);
        Ok(shape.into_tree(text.version(), parse, hashes))
    }

    /// The nodes in pre-order. Node 0 is the file.
    pub fn nodes(&self) -> &[Node] {
        &self.nodes
    }

    /// The name of the kind of the node at `position`, such as `call_expression`. Kinds compare by
    /// name, so the kinds of two trees can be compared. Panics if there is no such node.
    pub fn kind(&self, position: u32) -> &str {
        &self.kind_names[self.kinds[position as usize] as usize]
    }

    /// The version of the text the tree was built from.
    pub fn version(&self) -> Version {
        self.version
    }

    /// Whether the parser that supplied the spans read the text without an error.
    pub fn parse(&self) -> Parse {
        self.parse
    }

    /// The id of the node at `position`. Panics if there is no such node.
    pub fn id(&self, position: u32) -> NodeId {
        NodeId {
            version: self.version,
            position,
            hash: self.nodes[position as usize].hash,
        }
    }

    /// The position the id names in this tree, or `None` when the id is of another version or the
    /// node at its position has another hash. An id is never matched to a different node.
    ///
    /// ```
    /// use sorcerer_ide::kernel::text::Text;
    /// use sorcerer_ide::kernel::tree::{Parse, Tree};
    ///
    /// let spans = [("name", 0..1)];
    /// let x = Tree::build(&Text::new("x"), &spans, Parse::Clean).unwrap();
    /// let y = Tree::build(&Text::new("y"), &spans, Parse::Clean).unwrap();
    ///
    /// assert_eq!(x.find(&x.id(1)), Some(1));
    /// assert_eq!(y.find(&x.id(1)), None);
    /// ```
    pub fn find(&self, id: &NodeId) -> Option<u32> {
        let node = self.nodes.get(id.position as usize)?;
        let same_node = id.version == self.version && node.hash == id.hash;
        same_node.then_some(id.position)
    }
}

/// Refuses the first span that is backwards, ends past the text or splits a character.
fn check_spans(text: &str, spans: &[(&str, Range<usize>)]) -> Result<(), TreeError> {
    spans
        .iter()
        .enumerate()
        .try_for_each(|(span, (_, range))| check_span(text, span, range))
}

fn check_span(text: &str, span: usize, range: &Range<usize>) -> Result<(), TreeError> {
    if range.start > range.end {
        return Err(TreeError::Backwards { span });
    }
    if range.end > text.len() {
        return Err(TreeError::OutsideTheText { span });
    }
    if !text.is_char_boundary(range.start) || !text.is_char_boundary(range.end) {
        return Err(TreeError::InsideACharacter { span });
    }
    Ok(())
}

/// The nodes of a tree without their hashes: each one's kind, range, parent and end.
struct Shape {
    kinds: Kinds,
    nodes: Vec<Unhashed>,
}

struct Unhashed {
    kind: u32,
    range: Range<usize>,
    parent: Option<u32>,
    /// 0 while the node is open; set when a later span, or the end of the list, closes it.
    end: u32,
}

impl Shape {
    /// Lays the spans out as a tree under a file node of `length` bytes, or refuses the first
    /// span that does not nest. The spans have been checked to lie inside the text.
    ///
    /// The open nodes are the file node and the nodes the next span may still lie inside, from
    /// the outermost. A span closes each open node it does not lie inside; it must start at or
    /// after the end of each node it closes, or it overlaps that node.
    fn of_nested_spans(length: usize, spans: &[(&str, Range<usize>)]) -> Result<Shape, TreeError> {
        let mut kinds = Kinds::default();
        let mut nodes = vec![Unhashed {
            kind: kinds.index_of(FILE_KIND),
            range: 0..length,
            parent: None,
            end: 0,
        }];
        let mut open: Vec<u32> = vec![0];
        let non_empty = spans
            .iter()
            .enumerate()
            .filter(|(_, (_, range))| !range.is_empty());
        for (span, (kind, range)) in non_empty {
            close_nodes_outside(&mut open, &mut nodes, range, span)?;
            let parent = *open
                .last()
                .expect("the file node is never closed by a span");
            let position = nodes.len() as u32;
            nodes.push(Unhashed {
                kind: kinds.index_of(kind),
                range: range.clone(),
                parent: Some(parent),
                end: 0,
            });
            open.push(position);
        }
        let count = nodes.len() as u32;
        open.into_iter()
            .for_each(|position| nodes[position as usize].end = count);
        Ok(Shape { kinds, nodes })
    }

    /// The positions of the children of the node at `position`, in order.
    fn children(&self, position: u32) -> impl Iterator<Item = u32> + '_ {
        // The next child starts where the one before it ends, and none starts at `end`.
        let end = self.nodes[position as usize].end;
        let below_end = move |next: u32| (next < end).then_some(next);
        std::iter::successors(below_end(position + 1), move |child| {
            below_end(self.nodes[*child as usize].end)
        })
    }

    fn into_tree(self, version: Version, parse: Parse, hashes: Vec<Hash>) -> Tree {
        let (kinds, nodes) = self
            .nodes
            .into_iter()
            .zip(hashes)
            .map(|(node, hash)| {
                let hashed = Node {
                    range: node.range,
                    parent: node.parent,
                    end: node.end,
                    hash,
                };
                (node.kind, hashed)
            })
            .unzip();
        Tree {
            version,
            parse,
            nodes,
            kinds,
            kind_names: self.kinds.names,
        }
    }
}

/// Closes the open nodes `range` does not lie inside, setting each one's end, or refuses span
/// number `span` if it overlaps one of them.
fn close_nodes_outside(
    open: &mut Vec<u32>,
    nodes: &mut [Unhashed],
    range: &Range<usize>,
    span: usize,
) -> Result<(), TreeError> {
    let count = nodes.len() as u32;
    while let Some(&innermost) = open.last() {
        let node = &mut nodes[innermost as usize];
        if node.range.start <= range.start && range.end <= node.range.end {
            return Ok(());
        }
        if range.start < node.range.end {
            return Err(TreeError::NotNested { span });
        }
        node.end = count;
        open.pop();
    }
    unreachable!("the file node holds every span that lies inside the text")
}

/// Each kind name once, with its index.
#[derive(Default)]
struct Kinds {
    names: Vec<String>,
    index: HashMap<String, u32>,
}

impl Kinds {
    fn index_of(&mut self, kind: &str) -> u32 {
        if let Some(&index) = self.index.get(kind) {
            return index;
        }
        let index = self.names.len() as u32;
        self.names.push(kind.to_string());
        self.index.insert(kind.to_string(), index);
        index
    }
}

/// The hash of every node, in pre-order. The last node is hashed first, so each node's children
/// are hashed before it. One buffer holds each node's encoding in turn, so hashing a node costs
/// one call to the hasher and no new memory.
fn hashes_from_the_leaves(text: &[u8], shape: &Shape) -> Vec<Hash> {
    let count = shape.nodes.len();
    let mut reversed: Vec<Hash> = Vec::with_capacity(count);
    let mut encoding: Vec<u8> = Vec::new();
    for position in (0..count as u32).rev() {
        encoding.clear();
        let hash_of_child = |child: u32| reversed[count - 1 - child as usize];
        encode_node(&mut encoding, text, shape, position, hash_of_child);
        reversed.push(Hash::of(&[&encoding]));
    }
    reversed.into_iter().rev().collect()
}

/// Writes what a node's hash covers: its kind, then, in order, each stretch of the node's own
/// bytes between its children and each child's hash, each after a tag saying which it is. The
/// kind and each stretch are preceded by their length, so no two nodes encode alike. An empty
/// stretch, such as between two children that touch, is left out.
///
/// For `f(x)` as a `call` with a child `name` over `x`, the encoding is `call`, the own-bytes tag,
/// `f(`, the child tag, the hash of the `name`, the own-bytes tag and `)`.
fn encode_node(
    encoding: &mut Vec<u8>,
    text: &[u8],
    shape: &Shape,
    position: u32,
    hash_of_child: impl Fn(u32) -> Hash,
) {
    let node = &shape.nodes[position as usize];
    let encode_own_bytes = |encoding: &mut Vec<u8>, stretch: Range<usize>| {
        if !stretch.is_empty() {
            encoding.push(OWN_BYTES_TAG);
            encode_with_length(encoding, &text[stretch]);
        }
    };
    encode_with_length(encoding, shape.kinds.names[node.kind as usize].as_bytes());
    let own_bytes_from = shape
        .children(position)
        .fold(node.range.start, |from, child| {
            let child_range = &shape.nodes[child as usize].range;
            encode_own_bytes(encoding, from..child_range.start);
            encoding.push(CHILD_TAG);
            encoding.extend_from_slice(hash_of_child(child).as_bytes());
            child_range.end
        });
    encode_own_bytes(encoding, own_bytes_from..node.range.end);
}

fn encode_with_length(encoding: &mut Vec<u8>, bytes: &[u8]) {
    encoding.extend_from_slice(&(bytes.len() as u64).to_le_bytes());
    encoding.extend_from_slice(bytes);
}
