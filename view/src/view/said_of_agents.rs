//! What the status row says of the blocks that agents bring and take out.

use sorcerer_ide::protocol::messages::{WireBlock, WireBrought};

use crate::brought::who_text;
use crate::exchange::Way;
use crate::review_rows::count_text;
use crate::view::View;
use crate::view::starting::key_at_the_start;

impl View {
    /// What the agent `by` did to the blocks that are shown now, where they are those of `order` from then on and `blocks`
    /// come with it: `task 1 brought 4 blocks`, or `task 1 took out 2 blocks: u brings them back`. One call does only one
    /// of the two. `None` where no block came or went.
    pub(super) fn what_an_agent_did_text(
        &self,
        by: &str,
        order: &[u64],
        blocks: &[WireBlock],
    ) -> Option<String> {
        let copy = self.document.copy();
        let has_come = |block: &&WireBlock| !copy.has(block.number);
        let has_gone = |block: &&WireBlock| !order.contains(&block.number);
        let came: Vec<&WireBlock> = blocks.iter().filter(has_come).collect();
        let went: Vec<&WireBlock> = copy.listed().filter(has_gone).collect();
        if !came.is_empty() {
            let blocks = count_text(came.len(), "block");
            return Some(format!("{} brought {blocks}", who_of(by, &came)));
        }
        (!went.is_empty()).then(|| self.took_out_text(by, &went))
    }

    /// `task 1 took out 2 blocks: u brings them back`. The key is not named where the agent `by` had brought one of the
    /// blocks itself, as an undo may not bring that one back.
    fn took_out_text(&self, by: &str, went: &[&WireBlock]) -> String {
        let blocks = count_text(went.len(), "block");
        let took_out = format!("{} took out {blocks}", who_of(by, went));
        if went.iter().any(|block| brought_by(block, by).is_some()) {
            return took_out;
        }
        format!("{took_out}: {}", self.brings_back_text("undo", went.len()))
    }

    /// What an undo or a redo of an agent's step says of the blocks that `went`: `4 blocks went: ctrl-r brings them back`,
    /// with the key that the mapping has. `None` where none went.
    pub(super) fn what_went_text(&self, way: Way, went: &[u64]) -> Option<String> {
        let that_brings_it_back = match way {
            Way::Undo => "redo",
            Way::Redo => "undo",
        };
        (!went.is_empty()).then(|| {
            let blocks = count_text(went.len(), "block");
            format!(
                "{blocks} went: {}",
                self.brings_back_text(that_brings_it_back, went.len())
            )
        })
    }

    /// `u brings it back` for a `block` that an agent took out, and `None` where nobody can say so: that agent had brought it
    /// itself, or nobody named the agent.
    pub(super) fn brings_a_block_back_text(&self, block: &WireBlock) -> Option<String> {
        let by = block.reason.as_deref()?;
        let is_its_own = brought_by(block, by).is_some();
        (!is_its_own).then(|| self.brings_back_text("undo", 1))
    }

    /// `u brings them back` for the action `undo` and more than one block.
    fn brings_back_text(&self, action: &str, blocks: usize) -> String {
        let key = key_at_the_start(self.keys.mapping(), self.buffer(), action);
        let what = if blocks == 1 { "it" } else { "them" };
        format!("{key} brings {what} back")
    }
}

/// Who the agent `by` is, one of whose blocks may be among `blocks`: `task 1` where that says so.
fn who_of(by: &str, blocks: &[&WireBlock]) -> String {
    let mut of_the_agent = blocks.iter().filter_map(|block| brought_by(block, by));
    who_text(by, of_the_agent.find_map(|brought| brought.task))
}

/// What `block` says of who brought it, where that was the agent `by`.
fn brought_by<'a>(block: &'a WireBlock, by: &str) -> Option<&'a WireBrought> {
    let brought = block.brought.as_deref();
    brought.filter(|brought| brought.by == by)
}
