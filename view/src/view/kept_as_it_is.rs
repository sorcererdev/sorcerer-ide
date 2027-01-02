//! Blocks of the notes that are kept as they are: what was sent to an agent, and what it answered. A person reads and copies
//! them and types nothing there, and the keys that begin to type make a note.

use sorcerer_ide::protocol::messages::WireBlock;

use crate::actions::edits::PlannedEdits;
use crate::frame::CursorShape;
use crate::role_header::{is_at_work, is_kept_as_it_is};
use crate::view::View;
use crate::view::starting::key_at_the_start;

impl View {
    /// Has the context `text` say whether the text that the cursor is in can be changed. The next key is looked up by it.
    pub(super) fn say_what_the_cursor_is_in(&mut self) {
        self.forget_what_was_told();
        let is_kept = self.has_the_cursor_in_what_is_kept();
        self.keys.set_what_the_cursor_is_in(is_kept);
    }

    fn has_the_cursor_in_what_is_kept(&self) -> bool {
        let head = self.first_head();
        let block = head.and_then(|head| self.block_number(head.block));
        block.is_some_and(|block| self.is_kept(block))
    }

    /// The shape of the cursor where the mapping gives it `shape`: a block over a text that is kept is hollow.
    pub(super) fn shape_over_this_text(&self, shape: CursorShape) -> CursorShape {
        match shape {
            CursorShape::Block if self.has_the_cursor_in_what_is_kept() => CursorShape::Hollow,
            shape => shape,
        }
    }

    /// Why `planned` is not made: `this was sent, so it stays as it is: space o writes a note`. `None` where each of its
    /// edits is in a text that can be changed.
    pub(super) fn why_it_stays_as_it_is(&self, planned: &PlannedEdits) -> Option<String> {
        let edited = planned.edits.iter();
        let mut edited = edited.filter_map(|edit| self.block_number(edit.block));
        let kept = edited.find(|block| self.is_kept(block))?;
        let what = match &kept.role {
            Some(role) if role.kind == "answer" => "this is what the agent said",
            _ => "this was sent",
        };
        let key = key_at_the_start(self.keys.mapping(), self.buffer(), "insert_note");
        Some(format!("{what}, so it stays as it is: {key} writes a note"))
    }

    /// The blocks that go as all are taken out: every one but those that an agent is at work on, each with all that
    /// belongs to it.
    pub(super) fn blocks_that_go_with_all(&self) -> Vec<u64> {
        let blocks = self.blocks();
        let is_at_work =
            |block: &&WireBlock| has_an_agent_at_work(block) || self.was_sent_just_now(block);
        let at_work: Vec<u64> = blocks
            .iter()
            .filter(is_at_work)
            .map(|block| block.number)
            .collect();
        let go = blocks
            .iter()
            .filter(|block| !at_work.contains(&exchange_of(block)));
        go.map(|block| block.number).collect()
    }

    fn is_kept(&self, block: &WireBlock) -> bool {
        block.role.as_deref().is_some_and(is_kept_as_it_is) || self.was_sent_just_now(block)
    }
}

fn has_an_agent_at_work(block: &WireBlock) -> bool {
    block.role.as_deref().is_some_and(is_at_work)
}

/// The number of the question or the task that `block` belongs to, or its own where it belongs to none.
fn exchange_of(block: &WireBlock) -> u64 {
    let of = block.role.as_deref().and_then(|role| role.of);
    of.unwrap_or(block.number)
}
