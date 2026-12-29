//! The view's copy of a document: its blocks as the core's replies gave them, and as the changes the
//! core tells of have left them since.

use std::collections::{BTreeMap, BTreeSet};

use sorcerer_ide::protocol::messages::{Answer, Reply, WireBlock, WireBlockChange, WireDocument};

use crate::out_of_date::{LOST, OutOfDate, SHOWN, is_up_to_date, why_out_of_date};

/// A document's name and its blocks, top first. A `Document` reply replaces it whole; a
/// `BlockAdded` reply puts its block first; a change is applied to the block it is about. A block's
/// text that is out of date, as when its file is gone, stays until the core gives another, or tells of a
/// change that goes on from it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DocumentCopy {
    name: String,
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
            on_the_disk: document.blocks.iter().filter_map(saved_version).collect(),
            blocks: document.blocks,
            never_had: BTreeSet::new(),
        }
    }

    /// This copy with `block` above every other.
    pub fn with_block_first(mut self, block: WireBlock) -> DocumentCopy {
        self.on_the_disk.extend(saved_version(&block));
        self.blocks.insert(0, block);
        self
    }

    /// This copy as `reply` leaves it: a document replaces it, but for each text that it does not give, a
    /// block added goes first, and every other reply leaves it as it was.
    pub fn after(self, reply: &Reply) -> DocumentCopy {
        match reply {
            Reply::Ok(Answer::Document(document)) => self.read_again_as(document.clone()),
            Reply::Ok(Answer::BlockAdded { block }) => self.with_block_first(block.clone()),
            _ => self,
        }
    }

    /// The copy of `document`. Where the core gave no text of a block, as it is out of date, the block keeps
    /// what this copy had of it (see `had_of`). The version and the last change are kept with the text, as
    /// they say which text it is. With nothing to keep, the block is one of `never_had`, and the next change
    /// to it has the document read again.
    fn read_again_as(&self, document: WireDocument) -> DocumentCopy {
        let mut read = DocumentCopy::of(document);
        for block in read.blocks.iter_mut().filter(|block| !is_up_to_date(block)) {
            if let Some(held) = self.had_of(block) {
                *block = WireBlock {
                    state: block.state.clone(),
                    reason: block.reason.clone(),
                    unsaved: block.unsaved,
                    ..held.clone()
                };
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

    /// The copy with `changes` applied, in the order of their numbers, and what was applied. For each
    /// block they are given the oldest first.
    ///
    /// For a block at change 3 and version `v`, a change with a lower number is skipped, and so is
    /// number 3 when its `new` is `v`. Number 4 is applied when its `old` is `v` and it was counted after
    /// the finding that the block names, for its ranges are of that text. It moves the version,
    /// the number and the lines on, even with no edits. Any other change leaves the copy as it was, to
    /// be read again. A block whose file is gone is judged the same, by the text it keeps, and a change that
    /// is applied shows it again. So does the change that gave that text, told of after the loss (see
    /// `there_again`). A change to a text that is out of date for any other reason, or that never
    /// was here, has it read again. One to a block that the copy does not have does nothing.
    pub fn after_changes(self, changes: &[WireBlockChange]) -> (DocumentCopy, Applied) {
        let nothing_yet = Applied {
            changes: Vec::new(),
            left: Left::Nothing,
            blocks: Blocks::AsTheyWere,
        };
        changes
            .iter()
            .fold((self, nothing_yet), |(copy, applied), change| {
                match copy.step_of(change) {
                    Step::Nothing => (copy, applied),
                    Step::ThereAgain(block) => (
                        copy.moved_on(*block, change),
                        applied.with_a_block_changed(),
                    ),
                    Step::To(block) => (copy.moved_on(*block, change), applied.with(change)),
                    Step::ToReadAgain => (copy, applied.left_to_read_again()),
                }
            })
    }

    /// This copy once the core told that block number `block` is lost: the block is marked so, and keeps
    /// the text it had. A block that the copy does not have is not added.
    pub fn after_a_loss(mut self, block: u64) -> DocumentCopy {
        for held in self.blocks.iter_mut().filter(|held| held.number == block) {
            held.state = LOST.to_string();
            held.reason = None;
            held.unsaved = false;
        }
        self
    }

    fn step_of(&self, change: &WireBlockChange) -> Step {
        let Some(block) = self.block(change.block) else {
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
    /// Where the version on the disk is not known the mark stays as it is. A change by `disk` gives it:
    /// the core takes a text in from the disk only where nothing is unsaved, so its version is then the
    /// one on the disk.
    ///
    /// Not covered: `discard` in another window takes the disk's text in too, and is told as a person's
    /// change. If the disk had moved under the edits, the version kept here is an old one until the next
    /// save or reading: the text on the disk is marked as unsaved, and an undo back to the old one is not.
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
            let block = self.block(change.block);
            block.is_some_and(|block| !holds(block, change))
        };
        changes.iter().filter(is_new).cloned().collect()
    }

    /// Whether block number `block` is here with a text that is not that of its file now.
    pub fn is_out_of_date(&self, block: u64) -> bool {
        self.block(block).is_some_and(|block| !is_up_to_date(block))
    }

    /// Whether the core has a text to give in a moment, of a block that is out of date.
    pub fn has_a_text_to_come(&self) -> bool {
        let mut why = self.blocks.iter().filter_map(why_out_of_date);
        why.any(|why| why.passes_in_a_moment())
    }

    /// The document's name, such as `main`.
    pub fn name(&self) -> &str {
        &self.name
    }

    /// The blocks, top first.
    pub fn blocks(&self) -> &[WireBlock] {
        &self.blocks
    }

    fn block(&self, number: u64) -> Option<&WireBlock> {
        self.blocks.iter().find(|block| block.number == number)
    }

    /// Whether any block shows part or all of `file`.
    pub fn shows(&self, file: &str) -> bool {
        self.blocks.iter().any(|block| block.file == file)
    }

    /// The document's name and how many blocks it has, two spaces apart: `main  no blocks`,
    /// `main  1 block`, `main  2 blocks`.
    pub fn summary_text(&self) -> String {
        let blocks = match self.blocks.len() {
            0 => "no blocks".to_string(),
            1 => "1 block".to_string(),
            count => format!("{count} blocks"),
        };
        format!("{}  {blocks}", self.name)
    }
}

impl Applied {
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
}

/// The file of `block` and its version, when that is the one on the disk.
fn saved_version(block: &WireBlock) -> Option<(String, String)> {
    is_saved(block).then(|| (block.file.clone(), block.version.clone()))
}

fn is_saved(block: &WireBlock) -> bool {
    is_up_to_date(block) && !block.unsaved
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
/// text. Only a block whose file is gone is asked about here.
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
    Some(WireBlock {
        state: SHOWN.to_string(),
        reason: None,
        text: goes_on.then(|| text_after(&block.text, change))??,
        version: change.new.clone(),
        last_change: change.number,
        lines: change.lines,
        ..block.clone()
    })
}

/// `text` with the edits of `change` made in order, or `None` when one is not of this text: when it
/// reaches past the end or cuts a character.
fn text_after(text: &str, change: &WireBlockChange) -> Option<String> {
    change
        .edits
        .iter()
        .try_fold(text.to_string(), |text, edit| {
            let (start, end) = edit.range;
            text.get(start..end)?;
            Some([&text[..start], &edit.text, &text[end..]].concat())
        })
}
