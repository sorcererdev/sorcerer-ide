//! The edits of the actions that type: `insert_text` and `delete_back`.

use sorcerer_ide::protocol::messages::WireBlock;

use crate::actions::edits::{Landing, PlannedEdits, Replaced};
use crate::keys::mapping::Covers;
use crate::selections::position::Position;
use crate::selections::selection::{Covered, Selection};
use crate::selections::text::DocumentText;
use crate::view::View;

/// Where something is typed: at each of the `selections`, which cover text as `covers` says, in the
/// `text` of `blocks`.
pub(crate) struct Typing<'a> {
    selections: &'a [Selection],
    covers: Covers,
    text: DocumentText<'a>,
    blocks: &'a [WireBlock],
}

impl Typing<'_> {
    /// At the selections of `view`, as they and its text are now.
    pub(crate) fn in_view(view: &View) -> Typing<'_> {
        Typing {
            selections: view.selections(),
            covers: view.settings_in_force().selection,
            text: view.text(),
            blocks: view.blocks(),
        }
    }

    /// `text` in place of what each selection covers, or at the head of one that covers nothing. Each
    /// is then empty, after its text.
    ///
    /// With `time` of version A of `fixed_clock.rs` selected, `now` is one edit, `now` for 1033..1037,
    /// and the head goes to 1036. Of a selection across two blocks the text goes in the first.
    pub(crate) fn insert(&self, text: &str) -> PlannedEdits {
        let covered: Vec<Covered> = self.selections.iter().map(|one| self.taken(one)).collect();
        let replaced = covered
            .iter()
            .flat_map(|covered| self.replaced(covered, text))
            .collect();
        let landings = covered
            .iter()
            .map(|covered| Landing::at(covered.start))
            .collect();
        PlannedEdits::of(replaced, landings, self.blocks)
    }

    /// What `selection` covers, which for a cursor and nothing more is no text at its head.
    fn taken(&self, selection: &Selection) -> Covered {
        let covered = selection.covered(self.covers, &self.text);
        covered.unwrap_or(Covered {
            start: selection.head(),
            end: selection.head(),
            whole_lines: false,
        })
    }

    /// `text` at the start of `covered`, and nothing in place of each piece of what is there.
    fn replaced(&self, covered: &Covered, text: &str) -> Vec<Replaced> {
        let put_in = Replaced {
            block: covered.start.block,
            bytes: covered.start.byte..covered.start.byte,
            text: text.to_string(),
        };
        let pieces = self.text.pieces_between(covered.start, covered.end);
        let taken_out = pieces
            .into_iter()
            .map(|piece| nothing_for(piece.at, piece.text.len()));
        std::iter::once(put_in).chain(taken_out).collect()
    }

    /// Takes out the character before each head, or at a line's start the line end before it, `\n` or
    /// `\r\n`. At a block's start there is nothing to take, and with no other head there is no edit.
    pub(crate) fn delete_back(&self) -> PlannedEdits {
        let heads = self.selections.iter().map(Selection::head);
        let (replaced, landings) = heads
            .map(|head| {
                let start = self.one_back(head);
                let bytes = head.byte - start.byte;
                (nothing_for(start, bytes), Landing::at(start))
            })
            .unzip();
        PlannedEdits::of(replaced, landings, self.blocks)
    }

    /// The place of the character before `head`, or `head` itself at its block's start.
    fn one_back(&self, head: Position) -> Position {
        let before = self.text.character_before(head);
        before
            .filter(|before| before.block == head.block)
            .unwrap_or(head)
    }
}

/// Nothing in place of `count` bytes from `start` on.
fn nothing_for(start: Position, count: usize) -> Replaced {
    Replaced {
        block: start.block,
        bytes: start.byte..start.byte + count,
        text: String::new(),
    }
}
