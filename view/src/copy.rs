//! The view's copy of a document: its blocks as the core's replies gave them, and as the changes the
//! core tells of have left them since.

use std::collections::{BTreeMap, BTreeSet};

use sorcerer_ide::protocol::messages::{
    Answer, Reply, WireBlock, WireBlockChange, WireDocument, WireMade,
};

use crate::kept_blocks::KeptBlocks;
use crate::out_of_date::{LOST, OutOfDate, SHOWN, is_in_the_list, is_up_to_date, why_out_of_date};
use crate::to_review::{LinesChanged, SaidToReview, marks_after};

/// A document's name and its blocks, top first. A `Document` reply replaces it whole; a
/// push about the list changes which blocks there are; a change is applied to the block it is about. A block's
/// text that is out of date, as when its file is gone, stays until the core gives another, or tells of a
/// change that goes on from it.
///
/// What the core tells of the list has a number, and so has the document. A copy at number 4 has what the
/// pushes up to 4 say, takes the one with 5, and is to be read again at 6, as one is missing.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DocumentCopy {
    name: String,
    /// The number of the last list or loss that is in the blocks.
    list: u64,
    blocks: Vec<WireBlock>,
    /// The version of each file on the disk, where the copy knows it. A block at any other version
    /// is not saved.
    on_the_disk: BTreeMap<String, String>,
    /// The numbers of the blocks that the core gave no text of, and that had none here to keep, as when
    /// their file was gone before the window connected. No change goes on from nothing.
    never_had: BTreeSet<u64>,
}

/// What [`DocumentCopy::after_changes`] did.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Applied {
    /// Those of the changes that were applied, in order.
    pub changes: Vec<WireBlockChange>,
    pub left: Left,
    pub blocks: Blocks,
}

/// Whether any block of the copy is shown otherwise than it was. One can be with no change applied:
/// a lost block whose file is there again with the text it kept.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Blocks {
    AsTheyWere,
    Changed,
}

/// Whether the copy is in step with all it was told.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Left {
    /// It is.
    Nothing,
    /// A change could not be applied. The document is to be read again.
    ToReadAgain,
}

/// What a push about the list did to the copy.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Told {
    /// Nothing: the copy has what it says already.
    HadIt,
    /// The copy is as the push says now.
    Taken,
    /// Nothing: one before it is missing, or it says too little. The document is to be read again.
    ToReadAgain,
}

/// What one change does to the copy.
enum Step {
    /// The copy holds the change already, or shows no such block.
    Nothing,
    /// The block is this one, whose text has the change already: its file is there again.
    ThereAgain(Box<WireBlock>),
    /// The change's block is this one now.
    To(Box<WireBlock>),
    /// It does not go on from the text of the block.
    ToReadAgain,
}

impl DocumentCopy {
    /// The copy of `document` as the core sent it.
    pub fn of(document: WireDocument) -> DocumentCopy {
        DocumentCopy {
            name: document.name,
            list: document.list,
            on_the_disk: document.blocks.iter().filter_map(saved_version).collect(),
            blocks: document.blocks,
            never_had: BTreeSet::new(),
        }
    }

    /// This copy as `reply` leaves it: a document replaces it, but for each text that it does not give, and
    /// every other reply leaves it as it was. That of a block added does not say where in the list it is.
    pub fn after(self, reply: &Reply) -> DocumentCopy {
        match reply {
            Reply::Ok(Answer::Document(document)) => self.read_again_as(document.clone()),
            _ => self,
        }
    }

    /// The copy of `document`. Where the core gave no text of a block, as it is out of date, the block keeps
    /// what this copy had of it (see `had_of` and `text_kept`). With nothing to keep, the block is one of
    /// `never_had`, and the next change that a reply gives to it has the document
    /// read again.
    fn read_again_as(&self, document: WireDocument) -> DocumentCopy {
        let mut read = DocumentCopy::of(document);
        for block in read.blocks.iter_mut().filter(|block| !is_up_to_date(block)) {
            if let Some(held) = self.had_of(block) {
                *block = text_kept(held, block);
            } else {
                read.never_had.insert(block.number);
            }
        }
        read
    }

    /// `block` as this copy has it, with its text: the one of the same number and of the same file. `None`
    /// when it is not here, or its text never was.
    fn had_of(&self, block: &WireBlock) -> Option<&WireBlock> {
        self.block(block.number)
            .filter(|held| held.file == block.file && !self.never_had.contains(&held.number))
    }

    /// The files whose unsaved edits are in this copy and in no core any more: `document`, the first of another
    /// connection, came from a core that was started since, and shows no block of the file at the version here.
    /// There are none where only the connection broke, or where the edits had been saved.
    pub(crate) fn files_whose_edits_went(&self, document: &WireDocument) -> BTreeSet<&str> {
        let is_there = |held: &WireBlock| {
            let mut blocks = document.blocks.iter().filter(|block| is_up_to_date(block));
            blocks.any(|block| block.file == held.file && block.version == held.version)
        };
        let went = |held: &&WireBlock| held.unsaved && !is_there(held);
        self.blocks
            .iter()
            .filter(|_| self.is_from_an_earlier_core_than(document))
            .filter(went)
            .map(|held| held.file.as_str())
            .collect()
    }

    /// Whether the core of `document` has counted less than the one this copy is from. The same core counts up
    /// only, and one that is started begins anew. A block that is out of date here may have the number of a core
    /// before that one, and says nothing.
    fn is_from_an_earlier_core_than(&self, document: &WireDocument) -> bool {
        let counts_less = |block: &WireBlock| {
            let held = self.block(block.number).filter(|held| is_up_to_date(held));
            held.is_some_and(|held| held.file == block.file && block.last_change < held.last_change)
        };
        document.list < self.list || document.blocks.iter().any(counts_less)
    }

    /// The copy with `changes` applied, in the order of their numbers, and what was applied. For each
    /// block they are given the oldest first.
    ///
    /// For a block at change 3 and version `v`, a change with a lower number is skipped, and so is
    /// number 3 when its `new` is `v`. Number 4 is applied when its `old` is `v` and it was counted after
    /// the finding that the block names, for its ranges are of that text. It moves the version,
    /// the number and the lines on, even with no edits. Any other change leaves the copy as it was, to
    /// be read again. A block that is lost is judged the same, by the text it keeps, and a change that
    /// is applied shows it again. Only a reply brings one: what is pushed for such a block is passed over. So does
    /// the change that gave that text, when it comes after the loss (see `there_again`). A change to a text that
    /// is out of date for any other reason, or that never was here, has it read again. One to a block that
    /// the copy does not have does nothing.
    pub fn after_changes(self, changes: &[WireBlockChange]) -> (DocumentCopy, Applied) {
        changes.iter().fold(
            (self, Applied::nothing()),
            |(copy, applied), change| match copy.step_of(change) {
                Step::Nothing => (copy, applied),
                Step::ThereAgain(block) => (
                    copy.moved_on(*block, change),
                    applied.with_a_block_changed(),
                ),
                Step::To(block) => (copy.moved_on(*block, change), applied.with(change)),
                Step::ToReadAgain => (copy, applied.left_to_read_again()),
            },
        )
    }

    /// This copy once the core told that block number `block` is lost: the block is marked so, and keeps
    /// the text it had. A block that the copy does not have is not added. `list` is the number of the push,
    /// which is judged as that of a list is (see `after_the_list`).
    pub fn after_a_loss(mut self, block: u64, list: u64) -> (DocumentCopy, Told) {
        let told = self.told_by(list);
        if told == Told::Taken {
            self.list = list;
            self.mark_as_lost(block);
        }
        (self, told)
    }

    fn mark_as_lost(&mut self, block: u64) {
        for held in self.blocks.iter_mut().filter(|held| held.number == block) {
            held.state = LOST.to_string();
            held.reason = None;
            held.unsaved = false;
        }
    }

    /// This copy with the blocks of `order`, in that order, as the core's list number `list` has them.
    /// `blocks` are those that the core gave in full: the new ones, and those that were divided or found
    /// again. Any other is as this copy has it, and a block that is not in `order` goes.
    ///
    /// With blocks 1 and 2 at list 4, the list 5 of `[3, 1]` with block 3 in full leaves blocks 3 and 1. The
    /// list 4 says nothing new, and at 6 the document is to be read, as 5 is missing. So it is when `order`
    /// has a block that neither the push nor this copy has. The copy is then as it was.
    pub fn after_the_list(
        self,
        list: u64,
        order: &[u64],
        blocks: &[WireBlock],
    ) -> (DocumentCopy, Told) {
        match self.told_by(list) {
            Told::Taken => match self.with_the_list(list, order, blocks) {
                Some(copy) => (copy, Told::Taken),
                None => (self, Told::ToReadAgain),
            },
            told => (self, told),
        }
    }

    /// What a push with the number `list` is to this copy. A core counts from 1, so 0 comes from one that
    /// is older than the numbers: nothing says then what the copy has of it.
    fn told_by(&self, list: u64) -> Told {
        if list == 0 || list > self.list + 1 {
            Told::ToReadAgain
        } else if list == self.list + 1 {
            Told::Taken
        } else {
            Told::HadIt
        }
    }

    /// Whether `document` has a list that this copy was not told of yet: number 4 where the copy has taken those up to 3.
    pub(crate) fn is_behind(&self, document: &WireDocument) -> bool {
        document.list > self.list
    }

    /// This copy with the blocks of `order`, or `None` when one of them can be made of nothing here.
    fn with_the_list(&self, list: u64, order: &[u64], given: &[WireBlock]) -> Option<DocumentCopy> {
        let in_full = |number: u64| given.iter().find(|given| given.number == number);
        let as_it_is_now = |number: &u64| match in_full(*number) {
            Some(given) => self.given_in_full(given),
            None => self.listed_block(*number).cloned(),
        };
        let blocks: Vec<WireBlock> = order.iter().map(as_it_is_now).collect::<Option<_>>()?;
        let has_no_text = |number: &u64| match in_full(*number) {
            Some(given) => !is_up_to_date(given) && self.had_of(given).is_none(),
            None => self.never_had.contains(number),
        };
        // An older block says which version was on the disk then, and not which one is now.
        let taken_whole = given.iter().filter(|given| blocks.contains(given));
        let mut on_the_disk = self.on_the_disk.clone();
        on_the_disk.extend(taken_whole.filter_map(saved_version));
        Some(DocumentCopy {
            name: self.name.clone(),
            list,
            never_had: order.iter().copied().filter(has_no_text).collect(),
            blocks,
            on_the_disk,
        })
    }

    /// The block that a list gave in full as `given`, or `None` when the document has to be read for it.
    ///
    /// One that came with no text keeps the text it had. The reply to a key can be here before a list from
    /// before that key: the block at change 5 is then given at change 4. The text here is the newer one, and
    /// only the label is taken. After another finding the ranges are of another part of the file, so
    /// nothing says how the two texts go together. Nor does it where the text here is out of date: it may have
    /// been kept from a core that ran before this one, and the two counted their changes apart.
    fn given_in_full(&self, given: &WireBlock) -> Option<WireBlock> {
        let Some(held) = self.had_of(given) else {
            return Some(given.clone());
        };
        if !is_up_to_date(given) {
            return Some(text_kept(held, given));
        }
        if given.last_change >= held.last_change {
            return Some(given.clone());
        }
        let is_an_older_text_of_it = is_up_to_date(held) && given.finding == held.finding;
        is_an_older_text_of_it.then(|| labeled_as(held, given))
    }

    fn step_of(&self, change: &WireBlockChange) -> Step {
        let Some(block) = self.listed_block(change.block) else {
            return Step::Nothing;
        };
        if !self.has_a_text_to_go_on_from(block) {
            return Step::ToReadAgain;
        }
        if holds(block, change) {
            return there_again(block, change)
                .map_or(Step::Nothing, |block| Step::ThereAgain(Box::new(block)));
        }
        block_after(block, change).map_or(Step::ToReadAgain, |after| Step::To(Box::new(after)))
    }

    /// Whether the text here of `block` is the one that the next change to its file starts from.
    fn has_a_text_to_go_on_from(&self, block: &WireBlock) -> bool {
        let why = why_out_of_date(block);
        !self.never_had.contains(&block.number)
            && why.as_ref().is_none_or(OutOfDate::ends_with_a_change)
    }

    /// This copy with `block`, which `change` has made, in place of the one with its number.
    ///
    /// Where the version on the disk is not known the mark stays as it is. A change by `disk` gives it: the core
    /// takes a text in from the disk where nothing is unsaved, or where a person discards their edits after another
    /// program wrote the file. Its version is then the one on the disk.
    fn moved_on(mut self, block: WireBlock, change: &WireBlockChange) -> DocumentCopy {
        if change.author == "disk" {
            self.on_the_disk
                .insert(block.file.clone(), block.version.clone());
        }
        let saved_version = self.on_the_disk.get(&block.file);
        let unsaved = saved_version.map_or(block.unsaved, |saved| *saved != block.version);
        for old in &mut self.blocks {
            if old.number == block.number {
                *old = WireBlock {
                    unsaved,
                    ..block.clone()
                };
            }
        }
        self
    }

    /// This copy once `file` was written to the disk at `version`: its blocks at that version are
    /// saved, and those at any other are not.
    ///
    /// The core may tell of a save after it gave a newer text, saved too. The copy then knows better,
    /// and stays as it is.
    pub fn after_a_save(mut self, file: &str, version: &str) -> DocumentCopy {
        let mut blocks_of_it = self.blocks.iter().filter(|block| block.file == file);
        if blocks_of_it.any(|block| is_saved(block) && block.version != version) {
            return self;
        }
        for block in &mut self.blocks {
            if block.file == file && is_up_to_date(block) {
                block.unsaved = block.version != version;
            }
        }
        self.on_the_disk
            .insert(file.to_string(), version.to_string());
        self
    }

    /// This copy once the core said what is to review in a file.
    ///
    /// A block that has another text than the one it was said of has no mark on a line of this (see
    /// [`SaidToReview::put_in`]).
    pub fn after_what_is_to_review(mut self, said: &SaidToReview) -> DocumentCopy {
        for block in &mut self.blocks {
            said.put_in(block);
        }
        self
    }

    /// Whether `change`, which was applied, has left it in doubt if the block is saved, with its mark not
    /// changed. It is where the version on the disk is not known and a person made the change: that may
    /// have been an undo, back to the saved text. An agent has no undo.
    pub fn is_in_doubt_after(&self, change: &WireBlockChange) -> bool {
        let block = self.block(change.block);
        change.author == "person"
            && block.is_some_and(|block| !self.on_the_disk.contains_key(&block.file))
    }

    /// Those of `changes` that are new to the copy, in their order, but for those to a block it does not
    /// have. For a block at change 3 they are the ones from 4 on.
    pub fn not_had(&self, changes: &[WireBlockChange]) -> Vec<WireBlockChange> {
        let is_new = |change: &&WireBlockChange| {
            let block = self.listed_block(change.block);
            block.is_some_and(|block| !holds(block, change))
        };
        changes.iter().filter(is_new).cloned().collect()
    }

    /// Whether one of `changes`, which came with a reply, is counted after a finding that its block here has not
    /// gone through. The list that tells of the finding is then on its way: the core puts it in line before it
    /// makes the change.
    pub fn is_before_the_finding_of(&self, changes: &[WireBlockChange]) -> bool {
        changes.iter().any(|change| {
            let block = self.block(change.block);
            block.is_some_and(|block| is_up_to_date(block) && block.finding < change.finding)
        })
    }

    /// Whether each of `blocks` is here. An undo that shows block 2 again is answered before the list that has it.
    pub(crate) fn has_each(&self, blocks: &[u64]) -> bool {
        blocks.iter().all(|block| self.has(*block))
    }

    /// Whether block number `block` is here, whatever its state is.
    pub(crate) fn has(&self, block: u64) -> bool {
        self.listed_block(block).is_some()
    }

    /// The number of the last change that made the view's own edits, for each block of the copy whose file is
    /// one that `made` has a number for. `made` names the blocks that the request named. One that is not here
    /// any more may have been of any file, and counts for each.
    ///
    /// With block 1 divided in 1 and 2 while a key was in flight, `made` has the 7 of block 1, and both have 7.
    pub(crate) fn own_changes(&self, made: &[WireMade]) -> BTreeMap<u64, u64> {
        let number_in = |file: &str| {
            let of_the_file = made.iter().filter(|made| {
                let its_file = self.file_of(made.block);
                its_file.is_none_or(|its_file| its_file == file)
            });
            of_the_file.map(|made| made.number).max()
        };
        let blocks = self.blocks.iter();
        blocks
            .filter_map(|block| Some((block.number, number_in(&block.file)?)))
            .collect()
    }

    /// Whether `change` is one of those that `made` numbers: the view's own edit, and nobody else's.
    pub(crate) fn is_own(&self, change: &WireBlockChange, made: &[WireMade]) -> bool {
        let is_of_its_file = |made: &WireMade| {
            let file = self.file_of(made.block);
            file.is_none_or(|file| Some(file) == self.file_of(change.block))
        };
        made.iter()
            .any(|made| made.number == change.number && is_of_its_file(made))
    }

    /// The file of block number `block`.
    pub(crate) fn file_of(&self, block: u64) -> Option<&str> {
        self.block(block).map(|block| block.file.as_str())
    }

    /// The finding that block number `block` went through last.
    pub(crate) fn finding_of(&self, block: u64) -> Option<u64> {
        self.block(block).map(|block| block.finding)
    }

    /// The number of the last change to `file` that a block here has.
    pub(crate) fn last_change_to(&self, file: &str) -> Option<u64> {
        let blocks = self.blocks.iter().filter(|block| block.file == file);
        blocks.map(|block| block.last_change).max()
    }

    /// Whether block number `block` is here with a text that is not that of its file now.
    pub fn is_out_of_date(&self, block: u64) -> bool {
        self.block(block).is_some_and(|block| !is_up_to_date(block))
    }

    /// Whether block number `block` is here with the text that its file has now.
    pub(crate) fn is_up_to_date(&self, block: u64) -> bool {
        self.block(block).is_some_and(is_up_to_date)
    }

    /// Whether block number `block` is here with no text of its file, and the list of the blocks is what
    /// gives it the next one: it is lost, or its file cannot be read. A change that is told of meanwhile was
    /// made before that, and there is nothing here for it to go on from.
    pub fn waits_for_the_list(&self, block: u64) -> bool {
        let why = self.block(block).and_then(why_out_of_date);
        why.is_some_and(|why| why.ends_with_the_list())
    }

    /// The document's name, such as `main`.
    pub fn name(&self) -> &str {
        &self.name
    }

    /// The number of the last list or loss that the copy has. The next push about the list is one more.
    pub fn list(&self) -> u64 {
        self.list
    }

    /// The blocks, top first.
    pub fn blocks(&self) -> &[WireBlock] {
        &self.blocks
    }

    /// Those of the blocks that the core's list has, top first: all but those that stay here though an agent took them out.
    pub(crate) fn listed(&self) -> impl DoubleEndedIterator<Item = &WireBlock> {
        self.blocks.iter().filter(|block| is_in_the_list(block))
    }

    /// The numbers of those that stay here though an agent took them out.
    pub(crate) fn taken_out(&self) -> impl Iterator<Item = u64> {
        let not_listed = self.blocks.iter().filter(|block| !is_in_the_list(block));
        not_listed.map(|block| block.number)
    }

    /// Whether block number `block` stays here though an agent took it out.
    pub(crate) fn is_taken_out(&self, block: u64) -> bool {
        self.taken_out().any(|number| number == block)
    }

    /// The nearest block of the core's list to put a new one below, where the cursor is in block number `block`: that one
    /// itself, or with it taken out the nearest above it. `None` where there is none above.
    pub(crate) fn listed_at_or_above(&self, block: u64) -> Option<u64> {
        let index = self.blocks.iter().position(|one| one.number == block)?;
        let mut upwards = self.blocks[..=index].iter().rev();
        let listed = upwards.find(|block| is_in_the_list(block));
        listed.map(|block| block.number)
    }

    /// This copy with the blocks `kept` in it that stay here, though the core's list has them no more.
    pub(crate) fn with_the_kept(self, kept: &KeptBlocks) -> DocumentCopy {
        DocumentCopy {
            blocks: kept.put_in(self.blocks),
            ..self
        }
    }

    /// This copy without the blocks of `numbers`, which stayed here and stay no longer.
    pub(crate) fn without(mut self, numbers: &[u64]) -> DocumentCopy {
        self.blocks.retain(|block| !numbers.contains(&block.number));
        self
    }

    fn block(&self, number: u64) -> Option<&WireBlock> {
        self.blocks.iter().find(|block| block.number == number)
    }

    /// Block number `number`, where the core's list has it.
    fn listed_block(&self, number: u64) -> Option<&WireBlock> {
        self.block(number).filter(|block| is_in_the_list(block))
    }

    /// Whether any block shows part or all of `file`.
    pub fn shows(&self, file: &str) -> bool {
        self.listed().any(|block| block.file == file)
    }

    /// The document's name and how many blocks it has, two spaces apart: `main  no blocks`,
    /// `main  1 block`, `main  2 blocks`.
    pub fn summary_text(&self) -> String {
        let blocks = match self.listed().count() {
            0 => "no blocks".to_string(),
            1 => "1 block".to_string(),
            count => format!("{count} blocks"),
        };
        format!("{}  {blocks}", self.name)
    }
}

impl Applied {
    /// What no changes do.
    pub(crate) fn nothing() -> Applied {
        Applied {
            changes: Vec::new(),
            left: Left::Nothing,
            blocks: Blocks::AsTheyWere,
        }
    }

    fn with(mut self, change: &WireBlockChange) -> Applied {
        self.changes.push(change.clone());
        self.with_a_block_changed()
    }

    fn with_a_block_changed(self) -> Applied {
        Applied {
            blocks: Blocks::Changed,
            ..self
        }
    }

    fn left_to_read_again(self) -> Applied {
        Applied {
            left: Left::ToReadAgain,
            ..self
        }
    }

    /// What this did, and then `later`.
    pub(crate) fn and_then(mut self, later: Applied) -> Applied {
        self.changes.extend(later.changes);
        let left = match self.left {
            Left::Nothing => later.left,
            Left::ToReadAgain => Left::ToReadAgain,
        };
        let blocks = match self.blocks {
            Blocks::AsTheyWere => later.blocks,
            Blocks::Changed => Blocks::Changed,
        };
        Applied {
            left,
            blocks,
            ..self
        }
    }
}

/// The file of `block` and its version, when that is the one on the disk.
fn saved_version(block: &WireBlock) -> Option<(String, String)> {
    is_saved(block).then(|| (block.file.clone(), block.version.clone()))
}

fn is_saved(block: &WireBlock) -> bool {
    is_up_to_date(block) && !block.unsaved
}

/// The text that `held` has, with what `given` says of it: `given` came with no text, as it is lost or its file
/// cannot be read. The version and the last change are kept with the text, as they say which text it is.
fn text_kept(held: &WireBlock, given: &WireBlock) -> WireBlock {
    WireBlock {
        state: given.state.clone(),
        reason: given.reason.clone(),
        unsaved: given.unsaved,
        role: given.role.clone(),
        ..held.clone()
    }
}

/// `held` with the label of `given`, an older text of the same block.
fn labeled_as(held: &WireBlock, given: &WireBlock) -> WireBlock {
    WireBlock {
        kind: given.kind.clone(),
        first_line: given.first_line.clone(),
        role: given.role.clone(),
        ..held.clone()
    }
}

/// Whether the text of `block` has `change` in it already.
///
/// The last number the block had can be given to another change: a reading takes in a move of the disk
/// without keeping it, and numbers it. So the block has a change of that number only if it is at the
/// version the change made.
fn holds(block: &WireBlock, change: &WireBlockChange) -> bool {
    change.number < block.last_change
        || (change.number == block.last_change && change.new == block.version)
}

/// `block`, which holds `change`, shown again, or `None` when it is shown, or the change is older than its
/// text. Only a block that is lost is asked about here.
///
/// The core tells of what happened in order, but a reading, or the reply to an edit, can come before what
/// was told late. So a window can have the text of a file that is back, and then hear of the loss. The
/// change that gave that text comes after the loss, and says that the file is there with it. Where a reading
/// told of the loss first, the change may be older than it: the loss is told next then, and marks the block
/// again.
///
/// It is marked as unsaved here, for where the version on the disk is not known: a text that was read as
/// saved gives that version. `moved_on` says better where it is known.
fn there_again(block: &WireBlock, change: &WireBlockChange) -> Option<WireBlock> {
    let gave_the_text = change.number == block.last_change;
    (gave_the_text && !is_up_to_date(block)).then(|| WireBlock {
        state: SHOWN.to_string(),
        reason: None,
        unsaved: true,
        ..block.clone()
    })
}

/// `block` after `change`, or `None` when the change does not go on from its text.
fn block_after(block: &WireBlock, change: &WireBlockChange) -> Option<WireBlock> {
    let goes_on = change.number == block.last_change + 1
        && change.old == block.version
        && change.finding == block.finding;
    let (text, lines_changed) = goes_on.then(|| text_after(block, change))??;
    Some(WireBlock {
        state: SHOWN.to_string(),
        reason: None,
        text,
        version: change.new.clone(),
        last_change: change.number,
        lines: change.lines,
        ..marks_after(block.clone(), &lines_changed, change.lines.0)
    })
}

/// The text of `block` with the edits of `change` made in order, and what each did to its lines. `None` when an edit is
/// not of this text: when it
/// reaches past the end or cuts a character.
fn text_after(block: &WireBlock, change: &WireBlockChange) -> Option<(String, Vec<LinesChanged>)> {
    let start = (block.text.clone(), Vec::new());
    change
        .edits
        .iter()
        .try_fold(start, |(text, mut lines_changed), edit| {
            let (start, end) = edit.range;
            text.get(start..end)?;
            let after = [&text[..start], &edit.text, &text[end..]].concat();
            lines_changed.push(LinesChanged::by(edit, &text, &after, block.lines.0));
            Some((after, lines_changed))
        })
}
