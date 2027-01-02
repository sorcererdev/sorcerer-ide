//! What a person has done with a block of the notes, which changes no text.

use sorcerer_ide::protocol::messages::{Request, WireDirection};

/// One such step, for the block with this number.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ArrangeStep {
    /// It is moved one place, with the exchange that it is in.
    Move { block: u64, to: WireDirection },
    /// It is closed to its header, or opened again.
    Close { block: u64, closed: bool },
}

impl ArrangeStep {
    /// What the core is asked for it, in `document`.
    pub(crate) fn request(self, document: &str) -> Request {
        let document = document.to_string();
        match self {
            ArrangeStep::Move { block, to } => Request::MoveBlock {
                document,
                block,
                to,
            },
            ArrangeStep::Close { block, closed } => Request::CloseBlock {
                document,
                block,
                closed,
            },
        }
    }
}
