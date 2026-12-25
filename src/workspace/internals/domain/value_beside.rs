//! The check that an edit leaves the values beside it as they were (§5.11).

use super::edited_place::EditMade;
use super::line_facts::{Indent, LineFacts};
use super::refusal::Refusal;

/// Refuses an edit that gave a value outside its place another text.
///
/// This can only happen where the indent of a line says what it is part of. In YAML, with
/// `run: |`, a line of script, `# off` and a comment indented as the script is, deleting `# off`
/// would make the comment a line of the script. The parse stays clean, so nothing else would tell.
/// A value is a node with no nodes inside it. A node that may hold nothing yet (a bare `---` or
/// `-`, see `kinds_that_hold_nothing`) is not one while the edit leaves it in the file: text put
/// into it is its first content, and changes no value beside it. Were it to vanish, as `-` does
/// when a word is put above it (`w` and `-` are the one word `w -`), it counts as a value.
pub fn refuse_a_changed_value(edit: &EditMade, facts: &LineFacts) -> Result<(), Refusal> {
    if facts.indent == Indent::Free {
        return Ok(());
    }
    let (before, after) = (&edit.before.tree, &edit.after.tree);
    let nodes = before.nodes();
    let is_a_value_outside = |position: &u32| {
        let node = &nodes[*position as usize];
        let may_gain_content = facts
            .kinds_that_hold_nothing
            .contains(&before.kind(*position))
            && edit.now(*position).is_some();
        node.end == position + 1 && edit.is_outside(*position) && !may_gain_content
    };
    let is_changed = |position: &u32| {
        let hash_now = edit
            .now(*position)
            .map(|now| after.nodes()[now as usize].hash);
        hash_now != Some(nodes[*position as usize].hash)
    };
    let changed = (0..nodes.len() as u32)
        .filter(is_a_value_outside)
        .find(is_changed);
    match changed {
        Some(position) => Err(Refusal::ChangesANodeBeside {
            node: before.id(position),
        }),
        None => Ok(()),
    }
}
