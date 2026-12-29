//! Edits that go on from one block into the next, and how the two lines meet there.

use sorcerer_ide::protocol::messages::WireBlock;

use crate::actions::edits::{MadeOf, Replaced};
use crate::selections::position::Position;
use crate::selections::through_the_list::{are_neighbors, goes_on_in};

/// One edit of a text of the file: in one block, or from one block into its neighbors, which are one text.
///
/// `fn a` and `fn b` are blocks of their own, and `b` is right below `a` in the file. What is deleted from the
/// name of `a` up to that of `b` is one edit, and leaves one line. With a function between them that no block
/// shows, it is two edits, and the two lines do not meet.
pub(crate) struct OverBlocks {
    /// Top first, one for each block. All but the last go up to the end of their block, and all but the first
    /// begin at the start of theirs.
    pub(crate) edits: Vec<Replaced>,
    /// What was taken out goes on from a block above that is no neighbor.
    pub(crate) above: Beyond,
    /// The same with a block below.
    pub(crate) below: Beyond,
}

/// What is taken out beyond an edit.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Beyond {
    Nothing,
    /// The text of a block that is somewhere else in the file.
    TextThatIsApart,
}

/// How what is taken out at the end of one block and at the start of another meets.
enum Meeting {
    /// It does not: they are two edits that have nothing to do with each other.
    None,
    InOneText,
    /// It is one stretch for the person, and two in the file.
    Apart,
}

impl OverBlocks {
    /// The edits `apart` of `blocks`, none of which overlaps or touches another in its block, top first.
    pub(crate) fn of_all(mut apart: Vec<Replaced>, blocks: &[WireBlock]) -> Vec<OverBlocks> {
        apart.sort_by_key(|edit| blocks.iter().position(|block| block.number == edit.block));
        let together = apart.into_iter().fold(Vec::new(), |mut above, edit| {
            let meeting = above.last().map_or(Meeting::None, |last: &OverBlocks| {
                last.meeting(&edit, blocks)
            });
            match (meeting, above.last_mut()) {
                (Meeting::InOneText, Some(last)) => last.edits.push(edit),
                (Meeting::Apart, Some(last)) => {
                    last.below = Beyond::TextThatIsApart;
                    above.push(OverBlocks::beginning_with(edit, Beyond::TextThatIsApart));
                }
                _ => above.push(OverBlocks::beginning_with(edit, Beyond::Nothing)),
            }
            above
        });
        let with_what_is_joined = |over: OverBlocks| over.with_the_line_it_joins(blocks);
        together.into_iter().map(with_what_is_joined).collect()
    }

    fn beginning_with(edit: Replaced, above: Beyond) -> OverBlocks {
        OverBlocks {
            edits: vec![edit],
            above,
            below: Beyond::Nothing,
        }
    }

    /// How the end of this meets `next`, which is below it.
    fn meeting(&self, next: &Replaced, blocks: &[WireBlock]) -> Meeting {
        let goes_on = |(above, below): &(&WireBlock, &WireBlock)| {
            let may_meet = takes_characters(next) || goes_on_in(above, below);
            below.number == next.block && next.bytes.start == 0 && may_meet
        };
        match self.end_and_what_is_below(blocks).filter(goes_on) {
            Some((above, below)) if are_neighbors(above, below) => Meeting::InOneText,
            Some(_) => Meeting::Apart,
            None => Meeting::None,
        }
    }

    /// This, and nothing in place of nothing at the start of the neighbor whose first line it joins: that is where
    /// the last line end of a block is taken out and nothing of the block below, and where that line goes on below
    /// already.
    fn with_the_line_it_joins(mut self, blocks: &[WireBlock]) -> OverBlocks {
        let joined = self
            .end_and_what_is_below(blocks)
            .filter(|(above, below)| are_neighbors(above, below))
            .map(|(_, below)| Position {
                block: below.number,
                byte: 0,
            });
        self.edits
            .extend(joined.map(|start| Replaced::by_nothing(start, 0)));
        self
    }

    /// The last block, where characters are taken out up to its end, and the block below it that has a text. Whole
    /// lines meet nothing below them, as no line is left of them. Where the line at the end goes on below already,
    /// any edit there meets the rest of it.
    fn end_and_what_is_below<'a>(
        &self,
        blocks: &'a [WireBlock],
    ) -> Option<(&'a WireBlock, &'a WireBlock)> {
        let last = self.edits.last()?;
        let mut from_it = blocks.iter().skip_while(|block| block.number != last.block);
        let above = from_it.next()?;
        let below = from_it.find(|block| !block.text.is_empty())?;
        let may_meet = takes_characters(last) || goes_on_in(above, below);
        (last.bytes.end == above.text.len() && may_meet).then_some((above, below))
    }
}

fn takes_characters(edit: &Replaced) -> bool {
    !edit.bytes.is_empty() && edit.made_of != MadeOf::WholeLines
}
