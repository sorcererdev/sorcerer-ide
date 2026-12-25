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
/// A value is a node with no nodes inside it. A node that may hold nothing yet (a bare `---` or
/// `-`, see `kinds_that_hold_nothing`) is not one while the edit leaves it in the file: text put
/// into it is its first content, and changes no value beside it. Were it to vanish, as `-` does
/// when a word is put above it (`w` and `-` are the one word `w -`), it counts as a value.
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
        let may_gain_content = facts
            .kinds_that_hold_nothing
            .contains(&before.tree.kind(*position))
            && map.new_of(*position).is_some();
        node.end == position + 1 && is_outside && !may_gain_content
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
