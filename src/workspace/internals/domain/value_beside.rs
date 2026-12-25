//! The check that an edit of whole lines leaves the values beside it as they were (§5.11).

use std::ops::Range;

use crate::kernel::carry::Map;

use super::line_facts::{Indent, LineFacts};
use super::open_file::OpenFile;
use super::refusal::Refusal;

/// Refuses an edit that took `range` out of the file `before`, or put text in there, and gave a
/// value outside it another text. `map` says where each node went in `after`.
///
/// This can only happen where the indent of a line says what it is part of. In YAML, with
/// `run: |`, a line of script, `# off` and a comment indented as the script is, deleting `# off`
/// would make the comment a line of the script. The parse stays clean, so nothing else would tell.
/// A value is a node with no nodes inside it. A `document` or an item with nothing in it is not
/// one: text put into it is its first content, and changes no value beside it.
pub fn refuse_a_changed_value(
    before: &OpenFile,
    after: &OpenFile,
    map: &Map,
    range: &Range<usize>,
    facts: &LineFacts,
) -> Result<(), Refusal> {
    if facts.indent == Indent::Free {
        return Ok(());
    }
    let nodes = before.tree.nodes();
    let is_a_value_outside = |position: &u32| {
        let node = &nodes[*position as usize];
        let is_outside = node.range.end <= range.start || range.end <= node.range.start;
        let holds_nothing = matches!(
            before.tree.kind(*position),
            "document" | "block_sequence_item"
        );
        node.end == position + 1 && is_outside && !holds_nothing
    };
    let is_changed = |position: &u32| {
        let hash_now = map
            .new_of(*position)
            .map(|pair| after.tree.nodes()[pair.new as usize].hash);
        hash_now != Some(nodes[*position as usize].hash)
    };
    let changed = (0..nodes.len() as u32)
        .filter(is_a_value_outside)
        .find(is_changed);
    match changed {
        Some(position) => Err(Refusal::ChangesANodeBeside {
            node: before.tree.id(position),
        }),
        None => Ok(()),
    }
}
