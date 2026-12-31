//! The blocks that stay in the window though the core's list has them no more: where they are among the others.

use sorcerer_ide::protocol::messages::WireBlock;

/// The blocks that stay, and the blocks as they were before, which say where each of them goes.
///
/// With blocks 1, 2 and 3 of before and block 2 to stay, the new list of 1 and 3 is shown as 1, 2, 3, and that of 3 and 1
/// as 3, 1, 2. With block 1 gone too it is shown as 2, 3.
pub(crate) struct KeptBlocks<'a> {
    before: &'a [WireBlock],
    stay: Vec<WireBlock>,
}

impl<'a> KeptBlocks<'a> {
    /// Those of `before` that `stays` gives something for, as it gives them.
    pub(crate) fn of(
        before: &'a [WireBlock],
        stays: impl Fn(&WireBlock) -> Option<WireBlock>,
    ) -> KeptBlocks<'a> {
        KeptBlocks {
            before,
            stay: before.iter().filter_map(stays).collect(),
        }
    }

    /// The new list `blocks` with those that stay in it, each right below the nearest block that was above it and is there
    /// still, or else at the top.
    pub(crate) fn put_in(&self, blocks: Vec<WireBlock>) -> Vec<WireBlock> {
        self.stay.iter().fold(blocks, |mut blocks, stays| {
            let index = self.index_for(stays, &blocks);
            blocks.insert(index, stays.clone());
            blocks
        })
    }

    fn index_for(&self, stays: &WireBlock, blocks: &[WireBlock]) -> usize {
        let index_of = |above: &WireBlock| blocks.iter().position(|one| one.number == above.number);
        let above = self
            .before
            .iter()
            .take_while(|one| one.number != stays.number);
        let nearest_first = above.collect::<Vec<_>>().into_iter().rev();
        nearest_first
            .filter_map(index_of)
            .next()
            .map_or(0, |index| index + 1)
    }
}
