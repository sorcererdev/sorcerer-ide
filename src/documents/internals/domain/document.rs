//! A document: a named, ordered list of blocks, where a new block goes in it, and the groups of
//! what was typed in it.

use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::sync::Arc;

use crate::kernel::hash::Version;

use crate::workspace::{ChangeMade, FilePath, LastChange, WholeLines};

use super::block::{Block, BlockNow, BlockNumber};
use super::block_change::BlockChange;
use super::block_text_edit::BlockTextEdit;
use super::document_name::DocumentName;
use super::finding::FindingNumber;
use super::groups::{BlocksAway, Groups};
use super::list_number::ListNumber;
use super::own_changes::{BlockBytes, EditOfABlock};
use super::refusal::DocumentsRefusal;
use super::stretch::TypedIn;

/// How many blocks that a finding took out a document remembers.
pub(super) const KEPT_GONE: usize = 64;

/// Where a new block goes in a document: above every block, below every one, or right below one of them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Place {
    Top,
    Bottom,
    /// Right below this block, which has to be shown.
    Below(BlockNumber),
    /// The last one under this block, which has to be shown: below all that is under it. A block with a role that is made
    /// there is one deeper than that.
    LastUnder(BlockNumber),
    /// Below this block, which has to be shown, and all that is under it. A block with a role that is made there is as deep
    /// as that.
    Behind(BlockNumber),
}

/// A document as `open_document` and `document_text` give it: its name and its blocks as they
/// are now, top first.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DocumentNow {
    pub name: DocumentName,
    /// The number of the list when the document was read (see [`ListNumber`]).
    pub list: ListNumber,
    pub blocks: Vec<BlockNow>,
}

/// A document's blocks in order, top first, those that are away among them, each at its place in the list. Then the
/// number its next block gets, and the groups of what
/// was typed in it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Document {
    /// How often the list of blocks was told of. Only `HeldDocuments` moves it on, as it puts an event in
    /// line. It is not kept between two runs of the core.
    pub(super) list: ListNumber,
    pub(super) blocks: Vec<Block>,
    /// Every block's number, so that of two blocks of one file the one higher up in the file comes
    /// first. Where a block is shown says nothing of that.
    ///
    /// The order is taken from the bytes when a block is added and when the nodes of its file's blocks
    /// are found. Until the next finding it holds: blocks never overlap, and following a change moves none
    /// past another. The bytes would not do meanwhile, as two blocks that touch and were emptied are both
    /// at the one byte.
    ///
    /// All that holds of the blocks that are shown. An away block may share bytes with any other, so it is put in its
    /// place among them, by its first byte, when it comes back.
    pub(super) down_the_files: Vec<BlockNumber>,
    pub(super) groups: Groups,
    pub(super) next_number: BlockNumber,
    /// How many findings there were that moved an edge, made a block or took one out.
    pub(super) findings: FindingNumber,
    /// The blocks that a finding took out, each as it was then, the last one at the end, at most
    /// [`KEPT_GONE`]. A key that was pressed before may still name one, and what it went through leads to the
    /// block that has its bytes now. They are in no list and in no reading.
    pub(super) gone: VecDeque<Arc<Gone>>,
    /// The files with no block here in which a request on the document changed a text since they were saved last, as
    /// `type_in_files` may. A save of the document writes them too. They are not kept between two runs of the core,
    /// and neither is what is unsaved in them. Each is here with the version that the document has followed it to.
    pub(super) changed_with_no_block: BTreeMap<FilePath, Version>,
}

/// A block that a finding took out, as it was then.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Gone {
    pub block: Block,
    /// The block that was just above it in its file. It may have gone too.
    pub above: Option<BlockNumber>,
}

impl Default for Document {
    fn default() -> Document {
        Document {
            list: ListNumber::default(),
            blocks: Vec::new(),
            down_the_files: Vec::new(),
            groups: Groups::default(),
            next_number: BlockNumber::FIRST,
            findings: FindingNumber::default(),
            gone: VecDeque::new(),
            changed_with_no_block: BTreeMap::new(),
        }
    }
}

impl Document {
    /// The blocks that are shown, top first. Whatever holds between two blocks holds among these: an away one is
    /// in the way of none.
    pub fn blocks(&self) -> impl Iterator<Item = &Block> {
        self.blocks.iter().filter(|block| block.is_shown())
    }

    /// Every block in the document's order, each one that is away at its place.
    pub fn shown_and_away(&self) -> impl Iterator<Item = &Block> {
        self.blocks.iter()
    }

    /// Whether it ever had a block, in this run of the core or in one before. Its numbers say so, as none is used twice.
    pub fn had_a_block(&self) -> bool {
        self.next_number != BlockNumber::FIRST
    }

    /// The document with no block, shown or away, and with nothing to undo or to redo. Its numbers go on.
    pub fn with_no_blocks(&self) -> Document {
        Document {
            list: self.list,
            groups: self.groups.clone().forgotten(),
            next_number: self.next_number,
            findings: self.findings,
            ..Document::default()
        }
    }

    /// The files of the blocks, shown and away, each once.
    pub fn files(&self) -> BTreeSet<&FilePath> {
        self.blocks.iter().map(Block::file).collect()
    }

    /// The files of the blocks that are `away` on either side of a group or that it brought, each once. One that is not in the
    /// document any more has none.
    pub fn files_of(&self, away: &BlocksAway) -> BTreeSet<FilePath> {
        let turned = away.once_made.iter().chain(&away.once_undone);
        let turned = turned.chain(&away.brought);
        turned
            .filter_map(|number| self.shown_or_away(*number))
            .map(|block| block.file().clone())
            .collect()
    }

    /// The files that a save of the document writes, each once: those of the shown blocks, in their order, and then of the
    /// away ones that wait for a save.
    pub fn files_to_save(&self) -> Vec<&FilePath> {
        let away = self.blocks.iter().filter(|block| block.waits_for_a_save());
        let mut named = BTreeSet::new();
        let files = self.blocks().chain(away).map(Block::file);
        let files = files.chain(self.changed_with_no_block.keys());
        files.filter(|file| named.insert(*file)).collect()
    }

    /// The document after a save, whoever asked for it. What was done here to a file, that of an away block or one
    /// with no block here, waits no more once its version `is_on_the_disk`. Then the document is without each
    /// away block that waits for none, that no undo and no redo can show again, and that no block stands for.
    pub fn after_a_save(&self, is_on_the_disk: impl Fn(&FilePath, Version) -> bool) -> Document {
        let mut saved = self.with_each_block(|block| {
            let is_saved = is_on_the_disk(block.file(), block.version_followed());
            let waits = block.waits_for_a_save() && !is_saved;
            block.waiting_for_a_save(waits)
        });
        let with_no_block = &mut saved.changed_with_no_block;
        with_no_block.retain(|file, version| !is_on_the_disk(file, *version));
        saved.without_those_done_with()
    }

    /// The document without each away block that waits for no save, that no group names and that no block stands for.
    /// Those that a forgotten one stood for are looked at again, as nothing may show them any more.
    fn without_those_done_with(self) -> Document {
        let is_stood_for = |number: BlockNumber| {
            let mut blocks = self.blocks.iter();
            blocks.any(|block| block.stands_for().contains(&number))
        };
        let away = self.blocks.iter().filter(|block| !block.is_shown());
        let done_with = away
            .filter(|block| !block.waits_for_a_save())
            .map(Block::number)
            .filter(|number| !self.groups.names(*number) && !is_stood_for(*number));
        let forgotten: Vec<BlockNumber> = done_with.collect();
        if forgotten.is_empty() {
            return self;
        }
        self.without(&forgotten).without_those_done_with()
    }

    /// The document once a request on it changed `file`, which is at `new` then: the away blocks of that file wait for
    /// a save.
    pub(super) fn having_changed(&self, file: &FilePath, new: Version) -> Document {
        let mut changed = self.with_each_block(|block| {
            let waits = block.waits_for_a_save() || block.file() == file;
            block.waiting_for_a_save(waits)
        });
        if !self.has_a_block_of(file) {
            changed.changed_with_no_block.insert(file.clone(), new);
        }
        changed
    }

    /// The document once `from` was renamed to `to`: what waits for a save there waits under the new name.
    pub(super) fn with_its_file_renamed(mut self, from: &FilePath, to: &FilePath) -> Document {
        if let Some(version) = self.changed_with_no_block.remove(from) {
            self.changed_with_no_block.insert(to.clone(), version);
        }
        self
    }

    /// The document once `change` was made to `file`, of which it may have no block: what waits for a save there is
    /// at the version after it. One that the document has been through already changes nothing.
    pub(super) fn with_its_file_changed(
        mut self,
        file: &FilePath,
        change: &ChangeMade,
    ) -> Document {
        let waiting = self.changed_with_no_block.get_mut(file);
        if let Some(version) = waiting.filter(|version| **version == change.old) {
            *version = change.new;
        }
        self
    }

    /// The document once `file`, of which it may have no block, is gone: it is saved no more.
    pub(super) fn with_nothing_to_save_in(mut self, file: &FilePath) -> Document {
        self.changed_with_no_block.remove(file);
        self
    }

    fn with_each_block(&self, changed: impl Fn(Block) -> Block) -> Document {
        let mut document = self.clone();
        document.blocks = document.blocks.into_iter().map(changed).collect();
        document
    }

    /// The number of each block that is shown, top first.
    pub fn order(&self) -> Vec<BlockNumber> {
        self.in_sight().map(Block::number).collect()
    }

    /// The number of each block that is shown, top first, those that are folded away among them.
    pub fn numbers_shown(&self) -> Vec<BlockNumber> {
        self.blocks().map(Block::number).collect()
    }

    /// The block of that number, or the refusal `NoSuchBlock`. An away one is refused so too.
    pub fn block(&self, number: BlockNumber) -> Result<&Block, DocumentsRefusal> {
        self.blocks()
            .find(|block| block.number() == number)
            .ok_or(DocumentsRefusal::NoSuchBlock { block: number })
    }

    /// The block of that number, shown or away.
    pub fn shown_or_away(&self, number: BlockNumber) -> Option<&Block> {
        self.blocks.iter().find(|block| block.number() == number)
    }

    /// The same, or the one of that number that a finding took out, as it was then. Only the last
    /// [`KEPT_GONE`] of those are known.
    pub fn block_or_one_that_went(&self, number: BlockNumber) -> Result<&Block, DocumentsRefusal> {
        let mut gone = self.gone.iter().map(|gone| &gone.block);
        self.block(number)
            .or_else(|refusal| gone.find(|block| block.number() == number).ok_or(refusal))
    }

    /// How often the document's list was told of.
    pub fn list(&self) -> ListNumber {
        self.list
    }

    /// The groups of what was typed in the document.
    pub fn groups(&self) -> &Groups {
        &self.groups
    }

    /// The document with what `change` makes of its groups.
    pub fn with_groups(self, change: impl FnOnce(Groups) -> Groups) -> Document {
        Document {
            groups: change(self.groups),
            ..self
        }
    }

    /// The document after a person did something in it that is no group (see `Groups::closed_to_agents`).
    pub fn closed_to_agents(self) -> Document {
        self.with_groups(Groups::closed_to_agents)
    }

    /// The first block, top first, that a block over the lines `measured` of `file` would overlap, as
    /// `with_block` judges it, or `None` when such a block could be added.
    pub fn block_in_the_way_of(
        &self,
        file: &FilePath,
        measured: &WholeLines,
    ) -> Option<BlockNumber> {
        let new = Block::new(self.next_number, file.clone(), measured.clone());
        let in_the_way = self.blocks().find(|held| held.apart_from(&new).is_err());
        in_the_way.map(Block::number)
    }

    /// Whether a block of the document is of `file`, shown or away.
    pub fn has_a_block_of(&self, file: &FilePath) -> bool {
        self.shown_and_away_of(file).next().is_some()
    }

    /// The blocks of `file` that are shown, in the document's order, top first.
    pub(super) fn blocks_of<'a>(&'a self, file: &'a FilePath) -> impl Iterator<Item = &'a Block> {
        self.blocks().filter(move |block| block.file() == file)
    }

    /// The blocks of `file`, those that are away too, in the document's order. Whatever takes a block through its
    /// file, or looks for its node, asks for these.
    pub(super) fn shown_and_away_of<'a>(
        &'a self,
        file: &'a FilePath,
    ) -> impl Iterator<Item = &'a Block> {
        self.blocks.iter().filter(move |block| block.file() == file)
    }

    /// The bytes that each block of `file`, shown or away, has in its text of `version`, from the top of the file
    /// down. A block that is not there now is left out. An away block may share bytes with any other.
    pub(super) fn bytes_of_shown_and_away(
        &self,
        file: &FilePath,
        version: Version,
    ) -> Vec<BlockBytes> {
        let down_the_file = self
            .down_the_files
            .iter()
            .filter_map(|number| self.shown_or_away(*number))
            .filter(|block| block.file() == file);
        let held = down_the_file.filter_map(|block| {
            Some(BlockBytes {
                block: block.number(),
                bytes: block.bytes_at(version)?,
            })
        });
        held.collect()
    }

    /// The same for the blocks that are shown.
    pub(super) fn bytes_of_blocks(&self, file: &FilePath, version: Version) -> Vec<BlockBytes> {
        let mut held = self.bytes_of_shown_and_away(file, version);
        held.retain(|held| self.block(held.block).is_ok());
        held
    }

    /// Where the block is among all the blocks down the files, from 0.
    pub(super) fn place_down_the_files(&self, block: BlockNumber) -> Option<usize> {
        place_of(block, &self.down_the_files)
    }

    /// The block just above `block` in its file. One of another file says nothing: a finding there moves it
    /// down the order.
    pub(super) fn block_above_in_its_file(&self, block: &Block) -> Option<BlockNumber> {
        let place = self.place_down_the_files(block.number())?;
        let mut above = self.down_the_files[..place].iter().rev().copied();
        above.find(|number| {
            self.block(*number)
                .is_ok_and(|above| above.file() == block.file())
        })
    }

    /// The place of a block among all of them and those that went, to sort by. One that went comes right after
    /// the block that it was below, and before the next: with blocks 1 and 3 there, 2 is between them. Of two
    /// that went from below the same block the one that went first is higher.
    pub(super) fn place_with_those_gone(&self, block: BlockNumber) -> Vec<usize> {
        if let Some(place) = self.place_down_the_files(block) {
            return vec![place + 1];
        }
        let mut gone = self.gone.iter().enumerate();
        // The 0 is above every block there is.
        let Some((which, gone)) = gone.find(|(_, gone)| gone.block.number() == block) else {
            return vec![0];
        };
        let above = gone.above.map(|above| self.place_with_those_gone(above));
        [above.unwrap_or_else(|| vec![0]), vec![which]].concat()
    }

    /// The document with what `change` makes of each block of `file`.
    pub(super) fn with_blocks_of(
        self,
        file: &FilePath,
        change: impl Fn(Block) -> Block,
    ) -> Document {
        let (document, _) = self.with_each_block_of(file, |block| (change(block), None));
        document
    }

    /// The document once `change` to `file` is announced, with each block of that file taken through
    /// it (see `Block::follow`), and what is to be told of the blocks, top first.
    ///
    /// With `at` renamed, a document with the blocks `at` and `now` gives two: one with the edit
    /// inside `at`, and one with none inside `now`.
    pub fn follow(&self, file: &FilePath, change: &ChangeMade) -> (Document, Vec<BlockChange>) {
        self.clone()
            .with_each_block_of(file, |block| block.follow(change))
    }

    /// The document with each block of `file` that has not passed `change` taken through it, ahead of
    /// its announcement (see `Block::through`), and what it did to those, top first.
    ///
    /// `edits` are the edits of the change with the blocks they were typed in, or none for somebody
    /// else's change.
    pub fn through(
        self,
        file: &FilePath,
        change: &ChangeMade,
        edits: &[EditOfABlock],
    ) -> (Document, Vec<BlockChange>) {
        let down_the_files = self.down_the_files.clone();
        self.with_each_block_of(file, |block| {
            let typed_in: Vec<TypedIn> = edits
                .iter()
                .map(|edit| typed_in_as_seen_by(&block, edit, &down_the_files))
                .collect();
            block.through(change, &typed_in)
        })
    }

    /// The document with every change that its blocks have followed counted as told (see
    /// `Block::with_all_told`).
    pub fn with_all_told(self) -> Document {
        let blocks = self.blocks.into_iter().map(Block::with_all_told).collect();
        Document { blocks, ..self }
    }

    /// Counts every change that the blocks `in_full` have followed as told, and gives what those did that nobody was
    /// told of yet (see `Block::tell_its_changes`), in the order of the changes.
    pub fn tell_the_changes_of(&mut self, in_full: &[BlockNow]) -> Vec<BlockChange> {
        let is_in_full = |block: &Block| in_full.iter().any(|one| one.number == block.number());
        let blocks = self.blocks.iter_mut();
        let to_tell = blocks.filter(|block| block.has_changes_to_tell() && is_in_full(block));
        let mut changes: Vec<BlockChange> = to_tell.flat_map(Block::tell_its_changes).collect();
        changes.sort_by_key(|change| change.number);
        changes
    }

    /// The document with `moved` put in place of each block of `file`, shown or away, and what it gave of
    /// those that are shown. Nobody is told what became of an away block.
    fn with_each_block_of(
        self,
        file: &FilePath,
        moved: impl Fn(Block) -> (Block, Option<BlockChange>),
    ) -> (Document, Vec<BlockChange>) {
        let blocks = self.blocks.into_iter().map(|block| {
            if block.file() == file {
                let (block, change) = moved(block);
                let told = change.filter(|_| block.is_shown());
                (block, told)
            } else {
                (block, None)
            }
        });
        let (blocks, changes): (Vec<Block>, Vec<Option<BlockChange>>) = blocks.unzip();
        let document = Document { blocks, ..self };
        (document, changes.into_iter().flatten().collect())
    }

    /// The last change to `file` that every block of it has followed, shown or away: none yet when one has
    /// followed none.
    pub fn last_change_followed(&self, file: &FilePath) -> LastChange {
        let followed = self.shown_and_away_of(file).map(Block::last_change);
        followed.min().unwrap_or_default()
    }

    /// What the changes to `file` did to its blocks, after the version that those of `edits` in the
    /// file name and as far as the blocks have followed: oldest first, and for each change top first.
    /// Those that were followed or told long ago are among them.
    ///
    /// A stretch remembers the changes it went through. A whole file does not, so for that `since` has
    /// the changes to the file after that version.
    pub fn changes_since(
        &self,
        file: &FilePath,
        edits: &[BlockTextEdit],
        since: &[ChangeMade],
    ) -> Vec<BlockChange> {
        let typed_in = edits.iter().find_map(|edit| {
            let block = self.block_or_one_that_went(edit.block).ok()?;
            (block.file() == file).then_some((block, edit))
        });
        let Some((block, edit)) = typed_in else {
            return Vec::new();
        };
        let followed = since
            .iter()
            .filter(|change| block.last_change().holds(change.number));
        let of_the_whole_file = followed.filter_map(|change| block.whole_file_through(change));
        let last_had = block
            .knows_the_text_of(edit)
            .then_some(edit.last_change)
            .into_iter();
        let of_the_stretches = last_had.flat_map(|last| {
            let blocks = self.blocks_of(file);
            blocks.flat_map(move |block| block.changes_after(last).cloned())
        });
        let mut changes: Vec<BlockChange> = of_the_whole_file.chain(of_the_stretches).collect();
        changes.sort_by_key(|change| change.number);
        changes
    }

    /// The document with `block`, which has the next number, before the one that is at `index` of all, shown and away.
    pub(super) fn with_placed(&self, block: Block, index: usize) -> Document {
        let down_the_files = self.down_the_files_with(&block);
        let mut blocks = self.blocks.clone();
        blocks.insert(index, block);
        Document {
            blocks,
            down_the_files,
            next_number: self.next_number.next(),
            ..self.clone()
        }
    }

    /// The order down the files with `new` in it: just after the lowest block that is above it in its
    /// file, or before all when none is.
    fn down_the_files_with(&self, new: &Block) -> Vec<BlockNumber> {
        let is_above = |number: &BlockNumber| {
            let mut above = self.blocks.iter().filter(|held| held.is_above(new));
            above.any(|held| held.number() == *number)
        };
        let lowest_above = self.down_the_files.iter().rposition(is_above);
        let mut order = self.down_the_files.clone();
        order.insert(lowest_above.map_or(0, |at| at + 1), new.number());
        order
    }
}

/// Where the text of `edit` was typed, or came back to, as `block` of the same file sees it.
///
/// An away block takes a text that comes back where it lay in it before, whichever shown block takes it too.
/// Everything else goes by the one shown block that the text is in.
fn typed_in_as_seen_by(
    block: &Block,
    edit: &EditOfABlock,
    down_the_files: &[BlockNumber],
) -> TypedIn {
    let number = block.number();
    if let (false, Some(where_it_lay)) = (block.is_shown(), edit.where_it_lay.get(&number)) {
        return *where_it_lay;
    }
    let place = place_of(number, down_the_files);
    edit.as_seen_by_a_shown_one(number, |typed_in| {
        place_of(typed_in, down_the_files) < place
    })
}

fn place_of(block: BlockNumber, down_the_files: &[BlockNumber]) -> Option<usize> {
    down_the_files.iter().position(|number| *number == block)
}
