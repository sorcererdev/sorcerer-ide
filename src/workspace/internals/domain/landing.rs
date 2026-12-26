//! The check that new text lands in the place it was given, and leaves every block beside it as it
//! was (§5.11).

use std::collections::{HashMap, HashSet};
use std::iter;
use std::ops::Range;

use crate::kernel::tree::Tree;

use super::edited_place::EditMade;
use super::line_facts::{Indent, LineFacts};
use super::refusal::{NewText, Refusal};
use super::unit::is_a_root;

/// Refuses an edit whose text would land outside the place asked for, in a language where the
/// indent of a line decides what it is part of. The parse is clean and no value changed, so nothing
/// else would tell.
///
/// 1. The nodes beside the edit stand in the blocks they stood in (see `Blocks::followed`).
/// 2. The outermost nodes of the new text stand together, beside the node that names the place.
///
/// In a workflow of the jobs `build` and `test`, `- name: c` and `  run: z` put after the last step
/// of `build` would make `run` a job, against rule 2. With `env:` as the second line, `test` would be
/// inside `env`, against rule 1.
///
/// Comments are left out of both: a comment has no meaning that depends on its block, and may
/// change sides in an edit.
pub fn refuse_text_that_lands_elsewhere(edit: &EditMade, facts: &LineFacts) -> Result<(), Refusal> {
    if facts.indent == Indent::Free {
        return Ok(());
    }
    let landing = Landing { edit, facts };
    let lands_in_its_place =
        Blocks::followed(&landing).is_some_and(|blocks| landing.is_in_its_place(&blocks));
    if lands_in_its_place {
        Ok(())
    } else {
        Err(refusal_of_the_text(edit))
    }
}

/// The refusal, with the column where the first line of the new text starts.
fn refusal_of_the_text(edit: &EditMade) -> Refusal {
    let put_in = &edit.place.put_in;
    let text = edit.after.slice(put_in.clone());
    let white_space = text.len() - text.trim_ascii_start().len();
    Refusal::LandsElsewhere {
        column: edit.after.column_of(put_in.start + white_space),
        text: if text.trim_ascii().contains('\n') {
            NewText::SeveralLines
        } else {
            NewText::OneLine
        },
    }
}

/// The blocks of the file before that hold more than the edit, each with the block it is in the file
/// after. A block is any node with nodes inside it: a mapping, an item, a pair.
///
/// A block is known by the nodes beside the edit that it holds, or by its start when that is above
/// the edit, and not by the kernel's map: a mapping whose first comment changes sides in an edit has
/// no partner there, and is still the same mapping. The start is all there is of `- a: 1` when `a: 1` is
/// replaced, since the `-` is no node.
struct Blocks {
    now_of: HashMap<u32, u32>,
    now: HashSet<u32>,
}

impl Blocks {
    /// The blocks, or `None` when the edit moved a node beside it to another block: two nodes that
    /// stood together are parted, two blocks have become one, or a block stands in another one.
    fn followed(landing: &Landing) -> Option<Blocks> {
        let now_of = landing
            .blocks_of_the_nodes_beside_the_edit()
            .chain(landing.blocks_that_start_above_the_edit())
            .try_fold(HashMap::new(), |mut now_of, (block, now)| {
                let known = *now_of.entry(block).or_insert(now);
                (known == now).then_some(now_of)
            })?;
        let now: HashSet<u32> = now_of.values().copied().collect();
        let blocks = Blocks { now_of, now };
        (blocks.none_became_one() && blocks.stand_where_they_did(landing.edit)).then_some(blocks)
    }

    fn none_became_one(&self) -> bool {
        self.now.len() == self.now_of.len()
    }

    /// Whether each block is as deep in the file as it was, and in the same one of the others. The
    /// depth tells where nothing else does: with `new:` in the place of the comment in `k:`, `  # c` and
    /// `  - a`, the list is still in `k`, but now as the value of `new`.
    fn stand_where_they_did(&self, edit: &EditMade) -> bool {
        self.now_of.iter().all(|(block, now)| {
            let block_around = parent(edit.before.tree(), *block);
            let around_now = parent(edit.after.tree(), *now);
            depth(edit.before.tree(), *block) == depth(edit.after.tree(), *now)
                && self.nearest_of_before(edit, block_around)
                    == self.nearest_of_after(edit, around_now)
        })
    }

    /// The nearest of the blocks at or around a node of the file before, as it is in the file after.
    /// One that holds only the edit and comments is passed over, as it may be gone: the mapping of
    /// `a: 1` is, when `x` replaces it.
    fn nearest_of_before(&self, edit: &EditMade, node: Option<u32>) -> Option<u32> {
        at_or_around(edit.before.tree(), node).find_map(|block| self.now_of.get(&block).copied())
    }

    /// The same for a node of the file after.
    fn nearest_of_after(&self, edit: &EditMade, node: Option<u32>) -> Option<u32> {
        at_or_around(edit.after.tree(), node).find(|block| self.now.contains(block))
    }
}

/// An edit, and what its language says of its lines.
struct Landing<'a> {
    edit: &'a EditMade<'a>,
    facts: &'a LineFacts,
}

impl Landing<'_> {
    /// For each node beside the edit, comments left out, the block it stood in and the one it stands
    /// in now. A node with no partner is left out too: if it is a value, `refuse_a_changed_value` has
    /// refused the edit, and if not, the nodes inside it are looked at.
    fn blocks_of_the_nodes_beside_the_edit(&self) -> impl Iterator<Item = (u32, u32)> {
        let (before, after) = (self.edit.before.tree(), self.edit.after.tree());
        positions(before)
            .filter(|node| self.edit.is_beside(*node) && !self.is_a_comment(before, *node))
            .filter_map(|node| Some((parent(before, node)?, parent(after, self.edit.now(node)?)?)))
    }

    /// For each block around the edit that starts above it, the node of its kind that starts there
    /// now, if there is one. The mapping of `# c` and `a: 1` has none when `x` replaces `a: 1`.
    fn blocks_that_start_above_the_edit(&self) -> impl Iterator<Item = (u32, u32)> {
        let (before, after) = (self.edit.before.tree(), self.edit.after.tree());
        let start_above = |tree: &Tree, node: u32| {
            let start = tree.nodes()[node as usize].range.start;
            (start < self.edit.place.taken_out.start).then_some(start)
        };
        let now_at: HashMap<(usize, &str), u32> = positions(after)
            .filter_map(|node| Some(((start_above(after, node)?, after.kind(node)), node)))
            .collect();
        positions(before)
            .filter(|node| !self.edit.is_beside(*node))
            .filter_map(move |node| {
                let start = start_above(before, node)?;
                Some((node, *now_at.get(&(start, before.kind(node)))?))
            })
    }

    /// Whether the outermost new nodes are all in one block, and the first of them in its place.
    fn is_in_its_place(&self, blocks: &Blocks) -> bool {
        let new_nodes = self.without_the_documents_at_the_end(self.outermost_new_nodes(blocks));
        let block_of = |node: &u32| parent(self.edit.after.tree(), *node);
        new_nodes.first().is_none_or(|first| {
            new_nodes
                .iter()
                .all(|node| block_of(node) == block_of(first))
                && self.stands_beside_the_node_named(*first, blocks)
        })
    }

    /// The nodes of the text alone that stand in a node that was there before, comments left out. One
    /// that ends with a comment from beside the text is of the text, as `d:` is above a comment
    /// indented more than it.
    fn outermost_new_nodes(&self, blocks: &Blocks) -> Vec<u32> {
        let after = self.edit.after.tree();
        let holds_what_was_there = self.nodes_that_hold_what_was_there(blocks);
        let is_in_a_block_that_was_there = |node: &u32| {
            parent(after, *node).is_some_and(|block| {
                holds_what_was_there[block as usize] || is_a_root(self.edit.after, block)
            })
        };
        positions(after)
            .filter(|node| !holds_what_was_there[*node as usize])
            .filter(|node| self.is_in_the_text(*node) && !self.is_a_comment(after, *node))
            .filter(is_in_a_block_that_was_there)
            .collect()
    }

    /// The nodes but for those at the end that stand directly in the grammar's root: the
    /// documents of a file of several, which begin at a `---` and not by an indent. One with other
    /// new text below it is left in, since that text is then the start of a document that was there.
    fn without_the_documents_at_the_end(&self, new_nodes: Vec<u32>) -> Vec<u32> {
        let is_in_a_block = |node: &u32| {
            parent(self.edit.after.tree(), *node)
                .is_some_and(|block| !is_a_root(self.edit.after, block))
        };
        let count = new_nodes.iter().rposition(is_in_a_block);
        let kept = count.map_or(0, |last| last + 1);
        new_nodes.into_iter().take(kept).collect()
    }

    /// Of each node of the file after, whether it is, or has inside it, one of the blocks or another
    /// node that the edit left, comments left out.
    fn nodes_that_hold_what_was_there(&self, blocks: &Blocks) -> Vec<bool> {
        let (before, after) = (self.edit.before.tree(), self.edit.after.tree());
        let mut holds = vec![false; after.nodes().len()];
        positions(before)
            .filter(|node| {
                self.edit.is_beside_or_around(*node) && !self.is_a_comment(before, *node)
            })
            .filter_map(|node| self.edit.now(node))
            .chain(blocks.now.iter().copied())
            .for_each(|now| holds[now as usize] = true);
        // A node comes before all those inside it, so each has its own answer when its parent asks.
        for node in positions(after).rev() {
            if let Some(block) = parent(after, node) {
                holds[block as usize] |= holds[node as usize];
            }
        }
        holds
    }

    fn is_in_the_text(&self, node: u32) -> bool {
        let node = &self.edit.after.tree().nodes()[node as usize].range;
        let put_in = &self.edit.place.put_in;
        node.start < put_in.end && put_in.start < node.end
    }

    /// Whether `new_node` stands in the block that holds the node named, or joins that node, as an
    /// item put after a whole list does.
    ///
    /// Beside a comment, any block is its place: the lines `# X: 1` below `env:` stand in the pair
    /// itself, and `X: 1` put there is in a mapping that is the value of `env`.
    fn stands_beside_the_node_named(&self, new_node: u32, blocks: &Blocks) -> bool {
        let named = self.edit.place.node;
        let (before, after) = (self.edit.before.tree(), self.edit.after.tree());
        let is_in_the_same_block = || {
            blocks.nearest_of_after(self.edit, parent(after, new_node))
                == blocks.nearest_of_before(self.edit, parent(before, named))
        };
        self.is_a_comment(before, named)
            || is_in_the_same_block()
            || self.joins(new_node, named, blocks)
    }

    /// Whether `new_node` is one more of the nodes that the one at `named` is made of. In a file of
    /// one mapping, `document`, `block_mapping` and its only pair may all be named for one place; so
    /// what is asked of the node named is asked of its only child too.
    fn joins(&self, new_node: u32, named: u32, blocks: &Blocks) -> bool {
        let (before, after) = (self.edit.before.tree(), self.edit.after.tree());
        let block = parent(after, new_node);
        iter::successors(Some(named), |node| self.only_child(*node)).any(|node| {
            let is_of_its_kind = |child: u32| before.kind(child) == after.kind(new_node);
            blocks.now_of.get(&node).copied() == block && self.children(node).any(is_of_its_kind)
        })
    }

    fn only_child(&self, node: u32) -> Option<u32> {
        let mut children = self.children(node);
        children.next().filter(|_| children.next().is_none())
    }

    /// The nodes directly inside a node of the file before, comments left out.
    fn children(&self, node: u32) -> impl Iterator<Item = u32> {
        let before = self.edit.before.tree();
        let end = before.nodes()[node as usize].end;
        let within = move |child: &u32| *child < end;
        iter::successors(Some(node + 1).filter(within), move |child| {
            Some(before.nodes()[*child as usize].end).filter(within)
        })
        .filter(|child| !self.is_a_comment(before, *child))
    }

    fn is_a_comment(&self, tree: &Tree, node: u32) -> bool {
        self.facts.is_leading_kind(tree.kind(node))
    }
}

fn positions(tree: &Tree) -> Range<u32> {
    0..tree.nodes().len() as u32
}

fn parent(tree: &Tree, node: u32) -> Option<u32> {
    tree.nodes()[node as usize].parent
}

/// How many nodes there are around the one at `node`.
fn depth(tree: &Tree, node: u32) -> usize {
    at_or_around(tree, parent(tree, node)).count()
}

/// The node and those around it, from the inside out.
fn at_or_around(tree: &Tree, node: Option<u32>) -> impl Iterator<Item = u32> {
    iter::successors(node, |node| parent(tree, *node))
}
