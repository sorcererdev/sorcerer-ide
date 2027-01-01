//! Which blocks an undo or a redo shows again, and which go away for them.

use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet};

use crate::workspace::{FilePath, FileText};

use super::block::{Block, BlockNow, BlockNumber};
use super::brought::Brought;

use super::document::Document;
use super::document_event::DocumentEvent;
use super::document_name::DocumentName;
use super::finding::FindingNumber;
use super::folding::AsListed;
use super::groups::{BlocksAway, Group, Step, Way};
use super::moving::{Moved, Stood};
use super::refusal::DocumentsRefusal;
use super::role::Role;

/// The text of each file that could be read.
pub type Texts = BTreeMap<FilePath, FileText>;

/// A document whose blocks were shown and taken out as a turn of a group asks, and which ones they were.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BlocksTurned {
    pub document: Document,
    /// Those that are shown again.
    pub shown: Vec<BlockNumber>,
    /// Those that were to be shown again and are not: there is nothing to show, or a shown block has bytes of it and
    /// is not inside it.
    pub stayed_away: Vec<BlockNumber>,
    /// Those that went, whichever way that came.
    went: Vec<BlockNumber>,
    /// Where those of them stood that have a role.
    stood: Vec<Stood>,
    /// Those that the turn is about and that were folded away. What was over them is open now.
    was_folded_away: Vec<BlockNumber>,
    /// The list as it was before.
    before: Vec<AsListed>,
}

impl Document {
    /// This document, just taken through the changes that turned `group`, with the blocks turned that the group
    /// has away. `texts` has the text of each of their files, to which the document was followed.
    ///
    /// - An undo takes out those that the group brought, and shows those again that went when it was made.
    /// - A redo takes those out once more, and shows again the ones that went for them when it was undone. For a
    ///   deleted definition it takes out whatever the deletion leaves blank this time, among `had_text`, the shown
    ///   blocks that had a text before it.
    /// - Each that is taken out goes with its run. An answer came by itself under the question that is undone, and nobody
    ///   made it in a step of its own.
    pub fn with_blocks_turned(
        self,
        way: Way,
        group: &Group,
        had_text: &[BlockNumber],
        texts: &Texts,
    ) -> BlocksTurned {
        let away = &group.away;
        let finding = self.findings.next();
        let in_sight = BlocksTurned::of(self).with_all_in_sight_of(way, group);
        if let Step::Moved(moved) = group.step {
            return in_sight.with_it_moved(way, moved);
        }
        let document = &in_sight.document;
        let turned = match (way, group.step) {
            (Way::Undo, _) => {
                let brought = document.runs_of(&away.brought);
                let without_those_brought = in_sight.without_these(&brought, texts);
                without_those_brought.with_these_back_in_place(
                    &away.once_made,
                    &away.stood,
                    texts,
                    finding,
                )
            }
            (Way::Redo, Step::Deleted) => in_sight
                .without_those_left_blank(had_text, texts)
                .with_these_back(&away.once_undone, texts, finding),
            (Way::Redo, _) => {
                let went = document.runs_of(&away.once_made);
                let without_those_that_went = in_sight.without_these(&went, texts);
                without_those_that_went.with_these_back_in_place(
                    &away.once_undone,
                    &away.stood,
                    texts,
                    finding,
                )
            }
        };
        turned.with_those_shown_in_sight()
    }

    /// The files of each block that a turn of `group` that way may show, take out or give another depth.
    pub fn files_that_turn(&self, way: Way, group: &Group) -> BTreeSet<FilePath> {
        let away = &group.away;
        let taken_out = match way {
            Way::Undo => self.runs_of(&away.brought),
            Way::Redo => self.runs_of(&away.once_made),
        };
        let moved = match group.step {
            Step::Moved(moved) => {
                let turned = BlocksTurned::of(self.clone()).with_it_moved(way, moved);
                let told_anew = turned.document.told_anew_since(&turned.before);
                [turned.shown, told_anew].concat()
            }
            _ => Vec::new(),
        };
        let files = taken_out.iter().chain(&moved);
        let files = files.filter_map(|number| self.shown_or_away(*number));
        let files = files.map(|block| block.file().clone());
        files
            .chain(self.files_of(away))
            .chain(self.files_of_each_fold())
            .collect()
    }

    /// The shown blocks of `file` that have more than blanks in its `text`, to which the document was followed.
    pub fn blocks_with_a_text(&self, file: &FilePath, text: &FileText) -> Vec<BlockNumber> {
        let blocks = self.blocks_of(file);
        blocks
            .filter(|block| block.is_at(text.version) && !block.is_blank_in(text))
            .map(Block::number)
            .collect()
    }

    /// This document, just taken through the deletion of a definition, without the blocks that it left blank: those
    /// of `had_text` that have nothing but blanks in `texts` now. The block of a deleted `now` goes, and that of the
    /// `impl` around it stays.
    pub fn without_those_left_blank(self, had_text: &[BlockNumber], texts: &Texts) -> BlocksTurned {
        BlocksTurned::of(self).without_those_left_blank(had_text, texts)
    }

    /// This document with its shown block `number` away, and those shown again that it stands for, each at its place in
    /// the list. The blocks of its file were followed to `text`. An undo has the same rule for what comes back: one that is
    /// lost, or was left with nothing but blanks, stays away.
    ///
    /// Block 3, the whole file, took the place of `at` and `now`, and `now` was deleted in it since. Then `at` is shown
    /// alone. Where none of them can be shown, it is refused as `NothingToGoBackTo`.
    pub fn with_those_it_stands_for(
        self,
        number: BlockNumber,
        text: &FileText,
    ) -> Result<BlocksTurned, DocumentsRefusal> {
        let block = self.block(number)?;
        let stands_for = block.stands_for().to_vec();
        let texts = Texts::from([(block.file().clone(), text.clone())]);
        let finding = self.findings.next();
        let turned = BlocksTurned::of(self)
            .without(number, &texts)
            .with_these_back(&stands_for, &texts, finding);
        if turned.shown.is_empty() {
            return Err(DocumentsRefusal::NothingToGoBackTo { block: number });
        }
        Ok(turned)
    }

    /// The document with its shown block `number` away. `text` is that of its file, or `None` when it cannot be
    /// read, or the block had a text and its definition was deleted: it then counts as one that had a text.
    pub fn with_block_away(self, number: BlockNumber, text: Option<&FileText>) -> Document {
        self.with_block_changed(number, |block| {
            let is_blank = text.is_some_and(|text| block.is_blank_in(text));
            block.away(!is_blank)
        })
    }

    /// The document with its away block `number` shown again, with the number `finding`. It stands for the blocks that
    /// `made_way` for it now too, and no block stands for it any more.
    fn with_block_back(
        self,
        number: BlockNumber,
        made_way: &[BlockNumber],
        finding: FindingNumber,
    ) -> Document {
        let shown = self
            .with_none_standing_for(number)
            .with_block_changed(number, |block| block.back(finding).standing_for(made_way));
        let file = shown.shown_or_away(number).map(|it| it.file().clone());
        let in_order = match file {
            Some(file) => shown.with_their_order_from_the_bytes(&file),
            None => shown,
        };
        Document {
            findings: finding,
            ..in_order
        }
    }

    fn with_none_standing_for(mut self, number: BlockNumber) -> Document {
        let blocks = self.blocks.into_iter();
        self.blocks = blocks
            .map(|block| block.no_more_standing_for(number))
            .collect();
        self
    }

    /// The document with who brought its block `number` and why.
    pub fn with_brought(self, number: BlockNumber, brought: &Brought) -> Document {
        self.with_block_changed(number, |block| block.brought_by(brought.clone()))
    }

    /// The document with the role `role` on its block `number`, shown or away.
    pub fn with_role(self, number: BlockNumber, role: &Role) -> Document {
        self.with_block_changed(number, |block| block.with_role(Some(role.clone())))
    }

    pub(super) fn with_block_changed(
        mut self,
        number: BlockNumber,
        changed: impl Fn(Block) -> Block,
    ) -> Document {
        let blocks = self.blocks.into_iter().map(|block| {
            if block.number() == number {
                changed(block)
            } else {
                block
            }
        });
        self.blocks = blocks.collect();
        self
    }

    /// The shown blocks that go when `block`, an away one, is shown again: those that share a byte with it. `None`
    /// when it stays away, as it has nothing to show in `text`, that of its file, or does not hold all of one of them
    /// and more.
    ///
    /// The `impl` around `now` takes the place of `now`. The other way round `now` stays away, as the `impl` shows
    /// it. So does a section while a shown paragraph of it has gone on with a line below the section: that line would
    /// be shown nowhere. No text that is shown is hidden by a block that comes back.
    fn that_make_way_for(&self, block: &Block, text: &FileText) -> Option<Vec<BlockNumber>> {
        if !block.has_something_to_show_in(text) {
            return None;
        }
        self.those_inside(block).ok()
    }
}

impl BlocksTurned {
    /// `document` with no block turned yet.
    fn of(document: Document) -> BlocksTurned {
        BlocksTurned {
            before: document.as_listed(),
            document,
            shown: Vec::new(),
            stayed_away: Vec::new(),
            went: Vec::new(),
            stood: Vec::new(),
            was_folded_away: Vec::new(),
        }
    }

    /// This with each block in sight that the turn of `group` changes, takes out or moves. A block that goes with the one
    /// that it is under is folded away with that, if it was so.
    fn with_all_in_sight_of(self, way: Way, group: &Group) -> BlocksTurned {
        let typed_in = group.changes.iter().flat_map(|change| &change.typed_in);
        let typed_in: Vec<BlockNumber> = typed_in.copied().collect();
        let away = &group.away;
        let goes = match (group.step, way) {
            (Step::Moved(moved), _) => vec![moved.block],
            (_, Way::Undo) => self.document.topmost_of(&away.brought),
            (_, Way::Redo) => self.document.topmost_of(&away.once_made),
        };
        self.with_in_sight(&typed_in).with_in_sight(&goes)
    }

    /// This with nothing folded over those that are shown again. One that came back with the block that it is under is
    /// folded away under that, if it was so.
    fn with_those_shown_in_sight(self) -> BlocksTurned {
        let shown = self.document.topmost_of(&self.shown);
        self.with_in_sight(&shown)
    }

    fn with_in_sight(mut self, blocks: &[BlockNumber]) -> BlocksTurned {
        let order = self.document.order();
        let is_folded_away =
            |block: &&BlockNumber| self.document.block(**block).is_ok() && !order.contains(block);
        let folded_away: Vec<BlockNumber> = blocks.iter().filter(is_folded_away).copied().collect();
        self.document = self.document.with_in_sight(&folded_away);
        self.was_folded_away.extend(folded_away);
        self
    }

    /// As `Document::without_those_left_blank` has it.
    fn without_those_left_blank(self, had_text: &[BlockNumber], texts: &Texts) -> BlocksTurned {
        let is_blank_now = |number: &&BlockNumber| {
            let block = self.document.block(**number);
            block.is_ok_and(|block| {
                let text = texts.get(block.file());
                text.is_some_and(|text| block.is_blank_in(text))
            })
        };
        let left_blank: Vec<BlockNumber> = had_text.iter().filter(is_blank_now).copied().collect();
        left_blank
            .into_iter()
            .fold(self, |turned, block| turned.without_one_shown(block, None))
    }

    /// This with the block back where it was moved from, or there again where it was moved to. It counts as one that is shown
    /// again: the person goes to it. Nothing is turned where it has no place there any more.
    fn with_it_moved(self, way: Way, moved: Moved) -> BlocksTurned {
        let to = match way {
            Way::Undo => moved.from,
            Way::Redo => moved.to,
        };
        let Some(document) = self.document.with_it_moved(moved.block, to) else {
            return self;
        };
        let moved = BlocksTurned {
            document,
            shown: vec![moved.block],
            ..self
        };
        moved.with_those_shown_in_sight()
    }

    fn without_these(mut self, blocks: &[BlockNumber], texts: &Texts) -> BlocksTurned {
        self.stood.extend(self.document.where_they_stand(blocks));
        blocks
            .iter()
            .fold(self, |turned, block| turned.without(*block, texts))
    }

    /// This with the block `number` away, if it is shown.
    fn without(self, number: BlockNumber, texts: &Texts) -> BlocksTurned {
        let Ok(block) = self.document.block(number) else {
            return self;
        };
        let text = texts.get(block.file());
        self.without_one_shown(number, text)
    }

    /// This without the shown block `number`, whose file has `text`, or `None` as for `Document::with_block_away`.
    fn without_one_shown(mut self, number: BlockNumber, text: Option<&FileText>) -> BlocksTurned {
        self.went.push(number);
        BlocksTurned {
            document: self.document.with_block_away(number, text),
            ..self
        }
    }

    /// This with those of `blocks` shown again that can be. First come those of `stood`, top first, each where it stood: the
    /// one that it is under is back before it.
    fn with_these_back_in_place(
        self,
        blocks: &[BlockNumber],
        stood: &[Stood],
        texts: &Texts,
        finding: FindingNumber,
    ) -> BlocksTurned {
        let (in_place, others): (Vec<BlockNumber>, Vec<BlockNumber>) = blocks
            .iter()
            .partition(|block| stood.iter().any(|stood| stood.block == **block));
        let in_place = stood.iter().filter(|stood| in_place.contains(&stood.block));
        in_place
            .fold(self, |turned, stood| {
                turned.with_this_back_in_place(*stood, texts, finding)
            })
            .with_these_back(&others, texts, finding)
    }

    fn with_this_back_in_place(
        self,
        stood: Stood,
        texts: &Texts,
        finding: FindingNumber,
    ) -> BlocksTurned {
        if self.document.block(stood.block).is_ok() {
            return self;
        }
        let document = self.document.with_it_where_it_stood(stood);
        BlocksTurned { document, ..self }.with_this_back(stood.block, texts, finding)
    }

    /// This with those of `blocks` shown again that can be, from the top of each file down. Of two that begin at
    /// one byte the larger is first. One that a finding took out of the document is passed over, and so is one that is
    /// shown already, as a whole file that it had gone for may have given way to it since.
    fn with_these_back(
        self,
        blocks: &[BlockNumber],
        texts: &Texts,
        finding: FindingNumber,
    ) -> BlocksTurned {
        let still_away = blocks.iter().filter_map(|number| {
            let block = self.document.shown_or_away(*number)?;
            let bytes = block.bytes().cloned().unwrap_or_default();
            let down_the_file = (block.file().clone(), bytes.start, Reverse(bytes.end));
            (!block.is_shown()).then_some((down_the_file, *number))
        });
        let in_order: BTreeSet<_> = still_away.collect();
        in_order.into_iter().fold(self, |turned, (_, number)| {
            turned.with_this_back(number, texts, finding)
        })
    }

    fn with_this_back(
        mut self,
        number: BlockNumber,
        texts: &Texts,
        finding: FindingNumber,
    ) -> BlocksTurned {
        let that_make_way = self.document.shown_or_away(number).and_then(|block| {
            let text = texts.get(block.file())?;
            self.document.that_make_way_for(block, text)
        });
        let Some(that_make_way) = that_make_way else {
            self.stayed_away.push(number);
            return self;
        };
        let mut turned = self.without_these(&that_make_way, texts);
        turned.shown.push(number);
        BlocksTurned {
            document: turned
                .document
                .with_block_back(number, &that_make_way, finding),
            ..turned
        }
    }

    /// What the group has away from now on, which had `before` and was turned `way`.
    ///
    /// Once undone it remembers which blocks went for those that came back, and which stayed away in the redo
    /// before. Once made again it has those away that went now, or went before and are away still.
    pub fn away_from_now_on(&self, way: Way, before: &BlocksAway) -> BlocksAway {
        let is_away = |number: &BlockNumber| self.document.block(*number).is_err();
        let still_away = |blocks: &[BlockNumber]| -> Vec<BlockNumber> {
            blocks.iter().copied().filter(is_away).collect()
        };
        let went = self.went.iter().copied();
        let once_undone = still_away(&before.once_undone).into_iter();
        let brought = before.brought.clone();
        let went_before = before.stood.iter().copied();
        let went_before = went_before.filter(|stood| is_away(&stood.block));
        let went_before = went_before.filter(|stood| !self.went.contains(&stood.block));
        let stood = went_before.chain(self.stood.iter().copied()).collect();
        match way {
            Way::Undo => BlocksAway {
                once_made: before.once_made.clone(),
                once_undone: once_each(once_undone.chain(went)),
                brought,
                stood,
            },
            Way::Redo => BlocksAway {
                once_made: once_each(still_away(&before.once_made).into_iter().chain(went)),
                once_undone: once_each(once_undone),
                brought,
                stood,
            },
        }
    }

    /// The blocks that are shown again, in the order of the document, top first.
    pub fn shown_top_first(&self) -> Vec<BlockNumber> {
        let mut order = self.document.order();
        order.retain(|number| self.shown.contains(number) || self.was_folded_away.contains(number));
        order
    }

    /// Whether no block was turned, and none stayed away that was to be shown.
    pub fn are_none(&self) -> bool {
        self.shown.is_empty() && self.went.is_empty() && self.stayed_away.is_empty()
    }

    /// The blocks that went and are not shown, in the order of the document, top first.
    pub fn gone_top_first(&self) -> Vec<BlockNumber> {
        let blocks = self.document.blocks.iter();
        blocks
            .filter(|block| !block.is_shown() && self.went.contains(&block.number()))
            .map(Block::number)
            .collect()
    }

    /// The files of the blocks that are shown again or went.
    pub fn files(&self) -> BTreeSet<FilePath> {
        let turned = self.shown.iter().chain(&self.went);
        turned
            .filter_map(|number| self.document.shown_or_away(*number))
            .map(|block| block.file().clone())
            .collect()
    }

    /// What is told of it to those who watch the document `name`: its list, with each block that is shown again in
    /// full. Nothing when no block was turned.
    pub fn told(&self, name: &DocumentName, texts: &Texts) -> Vec<DocumentEvent> {
        let told_anew = self.document.told_anew_since(&self.before);
        if self.shown.is_empty() && self.went.is_empty() && told_anew.is_empty() {
            return Vec::new();
        }
        let in_full = once_each(self.shown.iter().chain(&told_anew).copied());
        let in_full = in_full.iter().filter_map(|number| {
            let block = self.document.block(*number).ok()?;
            Some(block.read_in(texts.get(block.file())?))
        });
        let in_full: Vec<BlockNow> = in_full.collect();
        vec![self.document.list_changed(name, in_full)]
    }
}

fn once_each(blocks: impl Iterator<Item = BlockNumber>) -> Vec<BlockNumber> {
    let once: BTreeSet<BlockNumber> = blocks.collect();
    once.into_iter().collect()
}
