//! What the core has said yes to in the notes, before a list says what became of it: a block was sent, or all were taken out.

use sorcerer_ide::protocol::messages::{WireBlock, WireRole};

use crate::buffers::Buffer;
use crate::view::View;

/// Shown when all is to be taken out and an agent is at work on some of it.
pub(super) const STAYS_WHILE_AT_WORK: &str = "what an agent is at work on stays";

#[derive(Debug, Default)]
pub(super) struct NotToldYet {
    sent: Option<Sent>,
    /// Whether all blocks were taken out. What the document has as it is read again has stayed.
    all_went: bool,
}

/// The block that `enter` gives to an agent. The core says that it has the block, and tells a moment later that an agent is
/// at work on it. What is pressed in between is not for its text.
#[derive(Debug)]
struct Sent {
    block: u64,
    /// The role as `enter` was pressed. Any other one is news of the core, and says by itself how things are.
    role: Option<Box<WireRole>>,
    is_with_the_core: bool,
}

impl View {
    pub(super) fn the_block_is_to_be_sent(&mut self, number: u64) {
        let role = self
            .block_number(number)
            .and_then(|block| block.role.clone());
        self.not_told_yet.sent = Some(Sent {
            block: number,
            role,
            is_with_the_core: false,
        });
    }

    pub(super) fn the_block_was_sent(&mut self) {
        if let Some(sent) = &mut self.not_told_yet.sent {
            sent.is_with_the_core = true;
        }
    }

    /// Whether `block` was sent, and nothing was told of it since.
    pub(super) fn was_sent_just_now(&self, block: &WireBlock) -> bool {
        let sent = self.not_told_yet.sent.as_ref();
        sent.is_some_and(|sent| sent.is_with_the_core && sent.is_as_it_was(block))
    }

    /// Forgets the block that was sent once the core has told of it. Should it have the same role again, that is another time.
    pub(super) fn forget_what_was_told(&mut self) {
        let sent = self.not_told_yet.sent.take();
        self.not_told_yet.sent = sent.filter(|sent| {
            self.block_number(sent.block)
                .is_some_and(|block| sent.is_as_it_was(block))
        });
    }

    pub(super) fn all_were_taken_out(&mut self) {
        self.not_told_yet.all_went = self.buffer() == Buffer::Notes;
    }

    /// Says why there are blocks still after all were taken out. An agent can be at work on one that is folded away, so only
    /// what is left says it. `had_opened` is false where another core may be the one that gives the document.
    pub(super) fn say_what_stayed_as_all_went(&mut self, had_opened: bool) {
        let all_went = std::mem::take(&mut self.not_told_yet.all_went);
        if all_went && had_opened && !self.blocks().is_empty() {
            self.give_notice(STAYS_WHILE_AT_WORK.to_string());
        }
    }
}

impl Sent {
    fn is_as_it_was(&self, block: &WireBlock) -> bool {
        block.number == self.block && block.role == self.role
    }
}
