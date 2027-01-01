//! A block: the whole lines of one node of a file, as a document keeps them, and the block as it
//! is now, with its text.

use std::collections::VecDeque;
use std::fmt;
use std::iter;
use std::ops::Range;
use std::sync::Arc;

use crate::kernel::edit::Edit;
use crate::kernel::hash::Version;
use crate::kernel::hex_start::HexStart;
use crate::kernel::text::Text;
use crate::workspace::{
    ChangeMade, EdgesKept, FilePath, FileText, LastChange, NodeMark, NodeSought, Refusal, TextEdit,
    TimeOfTheVersion, WholeLines,
};

use super::block_change::{BlockChange, BlockEdit};
use super::block_text_edit::BlockTextEdit;
use super::brought::Brought;
use super::finding::{BytesFound, FindingNumber};
use super::folding::Fold;
use super::kept_lines::KeptLines;
use super::passed::{AllPassed, FindingPassed, Moment, Passed, Step, StillToPass};
use super::refusal::DocumentsRefusal;
use super::role::Role;
use super::stretch::{
    Edges, TypedIn, guess_on, has_a_text_typed_in_it, is_guessed_inside, overlap, through_edit,
};

/// The number of a block, from 1 in each document. A number is never used twice in one
/// document: the third block added is block 3, wherever it is placed.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct BlockNumber(pub u64);

impl BlockNumber {
    /// The number of a document's first block.
    pub const FIRST: BlockNumber = BlockNumber(1);

    /// The number after this one: 2 after 1.
    pub fn next(self) -> BlockNumber {
        BlockNumber(self.0 + 1)
    }
}

impl fmt::Display for BlockNumber {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "{}", self.0)
    }
}

/// Whether a block's text can be shown now. Only a shown block has text; in the two other
/// states it keeps its place, its label, its lines and its own version.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum BlockState {
    /// The text is there.
    Shown,
    /// The bytes at the path of the block's file are not UTF-8 text, and `reason` is the workspace's
    /// refusal, `NotUtf8`. The block's node is looked for again once they are.
    Unreadable { reason: Refusal },
    /// The block's node is not found in its file, or the file is not there: it was deleted or moved
    /// away, or a folder stands at its path. The node is looked for each time the file has new nodes, so
    /// a checkout that brings it back shows the block again.
    Lost,
}

/// A block as it is now, as `document_text` gives it.
///
/// The block of `now` in version A of `fixed_clock.rs` is lines 35 to 37, the 58 bytes from 986
/// to 1,044, labeled `function_item` and `fn now(&self) -> SystemTime {`, shown, at version
/// `5613ed51`. Once `at` is renamed above it, it is shown with the same text at the file's new
/// version, and holds change 1.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BlockNow {
    pub number: BlockNumber,
    pub file: FilePath,
    /// The kind of the block's node, such as `function_item`; `file` for the
    /// file's own node.
    pub kind: String,
    /// The first line of that node as it was last found, its lead left out.
    pub first_line: String,
    pub state: BlockState,
    /// The first and the last line, counted from 1, both included. A block that is not shown
    /// gives the lines it was last measured in.
    pub lines: (usize, usize),
    /// The block's whole lines, each line end included; empty when it is not shown.
    pub text: String,
    /// The file's version now when the block is shown; the version it has followed the file to
    /// when it is not.
    pub version: Version,
    /// The last change to the file that the block's text holds, read together with the
    /// text: none yet when it holds none. Whoever starts from this text has had the changes up to that
    /// one, and names it in what they type (see `BlockTextEdit`). For a block that is not shown it
    /// is the last change followed.
    pub last_change: LastChange,
    /// The last finding that the block went through: the next one may move its edges. Whoever types in this
    /// text names it too. 0 when the block went through none.
    pub finding: FindingNumber,
    /// Whether the file has changes not yet saved. False for a block that is lost or cannot be
    /// read.
    pub unsaved: bool,
    /// Who brought it and why, where that was an agent. A block that a person added has none, nor has one that a
    /// finding divided off.
    pub brought: Option<Brought>,
    /// What it is in a document for work with agents, such as a question. `None` for a block of the code buffer.
    pub role: Option<Role>,
    /// Whether what is under it is folded away.
    pub fold: Fold,
}

/// A block as a document keeps it: its number, its file, and the whole lines of one node of the file,
/// with what the node is found again by and the version the lines were measured in. Its text is never
/// kept: it is read from the workspace each time.
///
/// Between two findings the block is followed by its bytes, through one change to its file after another
/// (see `Block::follow`). So it may hold more than its node: what was typed in it and is no node yet, and
/// lines of no node, such as a blank line. Once the file has new nodes, its own is found again (see
/// `Document::found_again`), and the block's label is that node's.
///
/// The block of a file's own node is the whole file, with all that anyone puts at the file's first or
/// last byte. A block of less than a file is a stretch, and what somebody else puts exactly at its edge
/// is outside it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Block {
    number: BlockNumber,
    file: FilePath,
    shown: Shown,
    /// The away blocks that it took the place of. Each is shown again by an undo, or once this one goes back to them.
    stands_for: Vec<BlockNumber>,
    /// Who brought it and why, where that was an agent.
    brought: Option<Brought>,
    /// What it is in a document for work with agents.
    role: Option<Role>,
    /// Whether what is under it is folded away. One that is away keeps it for when it comes back.
    fold: Fold,
    /// Where the block is now, and the mark of its node as it was last found.
    /// `measured.last_change` is the last change it has followed. The bytes and lines of a stretch that is
    /// nowhere are those of an older text.
    measured: WholeLines,
    whereabouts: Whereabouts,
    /// The last finding that moved an edge of a block of the file while this one was in the document. It
    /// stays 0 for a block of a whole file, where a byte of the block is that byte of the file whatever is
    /// found.
    finding: FindingNumber,
    /// What a stretch went through since it was last nowhere, changes and findings. An edit may be measured
    /// in the text before any of them.
    passed: AllPassed,
    /// Where the block was after the last change told of, or counted as told. It may have followed
    /// later ones already, ahead of their announcement.
    told: WholeLines,
    /// The changes followed and not yet told, oldest first. Each is taken out when it is announced
    /// and `follow_changes` is called, or before that with a list that has this block in full,
    /// and all of them by `catch_up`. So they pile up if nobody ever calls any of these.
    untold: VecDeque<Arc<Step>>,
}

/// Whether a block is among those that a document shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Shown {
    Yes,
    /// It is away: a person or an agent took it out, or a block around it came back in its place. It goes on through the changes
    /// to its file all the same, and an undo may bring it back.
    Away {
        /// Whether it had more than blanks as it went. One that has none now, and had some, has nothing to show.
        had_text: bool,
        /// Whether it went, or its file was typed in or turned in this document, since the file was saved last. If
        /// not, a save leaves the file alone: what is unsaved there is somebody else's, and nobody sees it here.
        waits_for_a_save: bool,
    },
}

/// Whether it is known where a block is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Whereabouts {
    /// It is where `measured` says, as far as its edges are known since its node was last found.
    InTheText(Edges),
    /// It is not known. A stretch then has no bytes. A block of a whole file is lost only by what was told
    /// of it: once its file has a text, it is all of that.
    Nowhere(ToldAs),
}

/// What whoever watches was last told that a block is, when it is not known where it is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ToldAs {
    /// Still shown: another file was put at its path, or too many changes were missed. Finding its node
    /// again settles it.
    Shown,
    Unreadable,
    Lost,
}

/// How well it is known where a block is in a text of its file, the best first.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Known {
    /// Both edges were kept, so the block is at most divided.
    Exactly,
    /// By a guess. The block is looked for in the whole file.
    ByAGuess,
    /// Not at all, and it is looked for too.
    NotAtAll,
}

impl Block {
    /// Block `number` of `file`, over the whole lines `measured`.
    pub fn new(number: BlockNumber, file: FilePath, measured: WholeLines) -> Block {
        Block {
            number,
            file,
            shown: Shown::Yes,
            stands_for: Vec::new(),
            brought: None,
            role: None,
            fold: Fold::Open,
            whereabouts: Whereabouts::InTheText(Edges::Kept),
            finding: FindingNumber::default(),
            passed: AllPassed::default(),
            told: measured.clone(),
            untold: VecDeque::new(),
            measured,
        }
    }

    /// This block with who brought it and why.
    pub fn brought_by(self, brought: Brought) -> Block {
        Block {
            brought: Some(brought),
            ..self
        }
    }

    /// Who brought the block and why, where that was an agent.
    pub fn brought(&self) -> Option<&Brought> {
        self.brought.as_ref()
    }

    /// This block with the role `role`, whatever it had before.
    pub fn with_role(self, role: Option<Role>) -> Block {
        Block { role, ..self }
    }

    /// What the block is in a document for work with agents. A block of the code buffer has none.
    pub fn role(&self) -> Option<&Role> {
        self.role.as_ref()
    }

    /// This block with what is under it folded away, or open.
    pub fn with_fold(self, fold: Fold) -> Block {
        Block { fold, ..self }
    }

    /// Whether what is under the block is folded away.
    pub fn fold(&self) -> Fold {
        self.fold
    }

    /// Block `number` of `file` as an earlier core kept it: lost, until its node is looked for by `mark`.
    /// `lines` are those it had then. No change was followed, so it is at the version of an empty text.
    pub fn not_looked_for_yet(
        number: BlockNumber,
        file: FilePath,
        lines: (usize, usize),
        mark: NodeMark,
    ) -> Block {
        let measured = WholeLines {
            bytes: 0..0,
            lines,
            version: Text::new("").version(),
            last_change: LastChange::NoneYet,
            whole_file: mark.is_of_the_file(),
            mark,
        };
        Block::new(number, file, measured).lost()
    }

    /// The first and the last line, as last known.
    pub fn lines(&self) -> (usize, usize) {
        self.measured.lines
    }

    /// The mark of the block's node as it was last found.
    pub fn mark(&self) -> &NodeMark {
        &self.measured.mark
    }

    /// The block's number in its document.
    pub fn number(&self) -> BlockNumber {
        self.number
    }

    /// The file whose text the block shows.
    pub fn file(&self) -> &FilePath {
        &self.file
    }

    /// Whether the block is shown. One that a person took out is not: it is away.
    pub fn is_shown(&self) -> bool {
        self.shown == Shown::Yes
    }

    /// This block once it is away. `had_text` says whether it holds more than blanks as it goes.
    pub fn away(self, had_text: bool) -> Block {
        Block {
            shown: Shown::Away {
                had_text,
                waits_for_a_save: true,
            },
            ..self
        }
    }

    /// Whether the block is away, and something was done to its file here that no save has written since.
    pub fn waits_for_a_save(&self) -> bool {
        matches!(
            self.shown,
            Shown::Away {
                waits_for_a_save: true,
                ..
            }
        )
    }

    /// This block, which waits for a save from now on, or no more, if it is away. The file of a shown one is always
    /// saved.
    pub fn waiting_for_a_save(self, waits_for_a_save: bool) -> Block {
        let shown = match self.shown {
            Shown::Yes => Shown::Yes,
            Shown::Away { had_text, .. } => Shown::Away {
                had_text,
                waits_for_a_save,
            },
        };
        Block { shown, ..self }
    }

    /// This block, which was away, shown again with the finding number `finding`, which no text of it had yet.
    ///
    /// It is told in full, as a new block is, so nothing that it went through waits to be told. A key that was
    /// typed in it before it went names an older finding and is refused: nobody was told of what the block went
    /// through since. A whole file keeps 0, as ever.
    pub fn back(self, finding: FindingNumber) -> Block {
        let finding = if self.is_a_whole_file() {
            self.finding
        } else {
            finding
        };
        let back = Block {
            shown: Shown::Yes,
            finding,
            passed: AllPassed::default(),
            ..self
        };
        back.with_all_told()
    }

    /// The away blocks that this one took the place of. Empty for most.
    ///
    /// Blocks 1 and 2 are `at` and `now`, and block 3, their whole file, was added since: it stands for 1 and 2. Once one
    /// of them is shown again, block 3 stands for it no more.
    pub fn stands_for(&self) -> &[BlockNumber] {
        &self.stands_for
    }

    /// This block, which has just taken the place of `blocks` too.
    pub fn standing_for(mut self, blocks: &[BlockNumber]) -> Block {
        self.stands_for.extend(blocks);
        self
    }

    /// This block, now that block `number` is shown again.
    pub fn no_more_standing_for(mut self, number: BlockNumber) -> Block {
        self.stands_for.retain(|away| *away != number);
        self
    }

    /// Whether this block, which is away, has something to show in `text`, that of its file. A block that is
    /// nowhere has not, nor has one with nothing but blanks that had more as it went. One that was emptied before
    /// it went has: it is shown empty.
    pub fn has_something_to_show_in(&self, text: &FileText) -> bool {
        let was_blank = matches!(
            self.shown,
            Shown::Away {
                had_text: false,
                ..
            }
        );
        self.bytes().is_some() && self.is_at(text.version) && (was_blank || !self.is_blank_in(text))
    }

    /// Whether this block holds nothing but blanks and line ends in `text`, or nothing at all.
    pub fn is_blank_in(&self, text: &FileText) -> bool {
        let bytes = self.bytes().filter(|_| self.is_at(text.version));
        let shown = bytes.and_then(|bytes| text.text.get(bytes.clone()));
        shown.is_some_and(|shown| shown.trim().is_empty())
    }

    /// `Ok` when `new`, just measured, lies apart from this block, so the two may be in one document.
    ///
    /// Blocks of two files are apart. In one file, the whole file overlaps every block, a lost one too,
    /// and two stretches overlap when they share a byte: `now`, bytes 986 to 1,044, and the `}` after
    /// it, bytes 1,044 to 1,046, are apart. A stretch that is nowhere in the text of `new` is in the way of
    /// no other stretch.
    pub fn apart_from(&self, new: &Block) -> Result<(), DocumentsRefusal> {
        if self.file != new.file {
            return Ok(());
        }
        if self.measured.whole_file || new.measured.whole_file {
            return Err(self.overlaps());
        }
        let is_there = self.how_known_in(&new.measured) != Known::NotAtAll;
        if is_there && overlap(&self.measured.bytes, &new.measured.bytes) {
            return Err(self.overlaps());
        }
        Ok(())
    }

    /// How well it is known where this block is in the text that `other` is measured in: not at all when
    /// it was followed to another text, or to the same one at another time.
    pub fn how_known_in(&self, other: &WholeLines) -> Known {
        self.how_known_at(other.version, other.last_change)
    }

    fn how_known_at(&self, version: Version, last_change: LastChange) -> Known {
        let of_that_time =
            self.measured.version == version && self.measured.last_change == last_change;
        match self.whereabouts {
            Whereabouts::InTheText(Edges::Kept) if of_that_time => Known::Exactly,
            Whereabouts::InTheText(Edges::Guessed) if of_that_time => Known::ByAGuess,
            Whereabouts::InTheText(_) | Whereabouts::Nowhere(_) => Known::NotAtAll,
        }
    }

    /// The block's node as it is to be looked for in the text of `version`, which holds the changes up to
    /// `last_change`.
    pub fn sought_in(&self, version: Version, last_change: LastChange) -> NodeSought {
        NodeSought {
            mark: self.measured.mark.clone(),
            whole_file: self.measured.whole_file,
            edges: match self.how_known_at(version, last_change) {
                Known::Exactly => EdgesKept::Trusted(self.measured.bytes.clone()),
                Known::ByAGuess | Known::NotAtAll => EdgesKept::Unknown,
            },
        }
    }

    /// The block's bytes in the text it has followed its file to, unless it is nowhere.
    pub fn bytes(&self) -> Option<&Range<usize>> {
        matches!(self.whereabouts, Whereabouts::InTheText(_)).then_some(&self.measured.bytes)
    }

    /// Whether this block has something to tell since `before`, which is the same block, followed to the
    /// same text, before its node was looked for: it was nowhere, or is at another place, or has another
    /// label. Another hash alone is not told, as the text did not change.
    pub fn is_news_after(&self, before: &Block) -> bool {
        let (now, then) = (&self.measured, &before.measured);
        before.bytes().is_none()
            || (&now.bytes, now.lines, now.version, now.last_change)
                != (&then.bytes, then.lines, then.version, then.last_change)
            || !now.mark.has_the_label_of(&then.mark)
    }

    /// Whether the block is lost, and whoever watches is told so.
    pub fn is_lost(&self) -> bool {
        self.whereabouts == Whereabouts::Nowhere(ToldAs::Lost)
    }

    /// This block with its node found on `lines`. Its edges are known again.
    ///
    /// It still remembers what it went through. Where its bytes went, when they are others now, is for
    /// `after_the_finding` to say.
    pub fn found_at(self, lines: WholeLines) -> Block {
        let was_somewhere = self.bytes().is_some();
        let found = Block {
            measured: lines,
            whereabouts: Whereabouts::InTheText(Edges::Kept),
            ..self
        };
        if was_somewhere && !found.untold.is_empty() {
            found
        } else {
            found.with_all_told()
        }
    }

    /// This stretch with its node still the one found, over `bytes` of `text`, the text it was found in.
    pub fn over(self, bytes: Range<usize>, text: &str) -> Block {
        if self.measured.bytes == bytes {
            return self;
        }
        let measured = WholeLines {
            lines: lines_in(text, &bytes),
            bytes,
            ..self.measured.clone()
        };
        self.found_at(measured)
    }

    /// Whether this is a block of a whole file, and nowhere.
    pub fn is_a_whole_file_nowhere(&self) -> bool {
        self.measured.whole_file && self.bytes().is_none()
    }

    /// This block with all of `text` when it is one of the whole file and was nowhere. It needs no node for
    /// that, and keeps its label until the nodes of the file are known.
    pub fn with_its_whole_file(self, text: &FileText) -> Block {
        if !self.is_a_whole_file_nowhere() {
            return self;
        }
        let measured = WholeLines {
            bytes: 0..text.text.len(),
            lines: (1, last_line(&text.text)),
            version: text.version,
            last_change: text.last_change,
            ..self.measured.clone()
        };
        self.found_at(measured)
    }

    /// This block once it is lost: its file went, or its node was not found in it.
    pub fn lost(self) -> Block {
        self.nowhere(ToldAs::Lost)
    }

    /// This block once the bytes of its file are not UTF-8 text any more.
    pub fn unreadable(self) -> Block {
        self.nowhere(ToldAs::Unreadable)
    }

    /// This block once another file is at its path, with a text that no change leads to. One that was told
    /// lost stays so until its node is found.
    pub fn with_no_history(self) -> Block {
        match self.whereabouts {
            Whereabouts::InTheText(_) => self.nowhere(ToldAs::Shown),
            Whereabouts::Nowhere(_) => self,
        }
    }

    fn nowhere(self, told_as: ToldAs) -> Block {
        let nowhere = Block {
            whereabouts: Whereabouts::Nowhere(told_as),
            passed: AllPassed::default(),
            ..self
        };
        nowhere.with_all_told()
    }

    /// Whether this is a stretch, and nowhere. A whole file goes on through the changes also when it was
    /// told lost, so that the reply to a key typed in it says what the key did.
    fn is_a_stretch_nowhere(&self) -> bool {
        !self.measured.whole_file && self.bytes().is_none()
    }

    /// Whether this block begins above `new` in the file they share, or where it does. `new` has just been
    /// measured. `now`, bytes 986 to 1,044, is above the `}` that starts at 1,044, and so is `now` once it is
    /// emptied and bytes 1,044 to 1,044. The `impl` around `now` is above it too, though the two share bytes: it is
    /// away then, or they could not be in one document. A block that is nowhere is above none.
    pub fn is_above(&self, new: &Block) -> bool {
        let begins_above = |bytes: &Range<usize>| bytes.start <= new.measured.bytes.start;
        self.file == new.file && self.bytes().is_some_and(begins_above)
    }

    /// The last change to its file that the block has followed.
    pub fn last_change(&self) -> LastChange {
        self.measured.last_change
    }

    /// The version that the block has followed its file to. One that is nowhere follows it too.
    pub fn version_followed(&self) -> Version {
        self.measured.version
    }

    /// Whether the block's place is known in `version` of its file, the latest one: that of a whole
    /// file always is.
    pub fn is_at(&self, version: Version) -> bool {
        self.measured.whole_file || (self.bytes().is_some() && self.measured.version == version)
    }

    /// The block's bytes in `version`, if it is there now.
    pub fn bytes_at(&self, version: Version) -> Option<Range<usize>> {
        self.is_at(version).then(|| self.measured.bytes.clone())
    }

    /// Whether the block shows the byte `byte` of its file in `version`, the latest one. A whole file shows every byte.
    pub fn has_byte(&self, version: Version, byte: usize) -> bool {
        let shown = self.bytes_at(version);
        self.is_a_whole_file() || shown.is_some_and(|shown| shown.contains(&byte))
    }

    /// Whether this is the block of its file's own node.
    pub fn is_a_whole_file(&self) -> bool {
        self.measured.whole_file
    }

    /// How many bytes long the block's text is.
    pub fn length(&self) -> usize {
        self.measured.bytes.len()
    }

    /// Whether this block holds every byte of `other`, which overlaps it, and more. Both are of one file and measured in
    /// one text of it. A whole file holds every block of less, also a lost one, and no block holds a whole file.
    pub fn holds_more_than(&self, other: &Block) -> bool {
        self.holds_all_of(other) && !other.holds_all_of(self)
    }

    /// Whether this block holds every byte of `other`, which overlaps it. A whole file holds all of any block.
    pub fn holds_all_of(&self, other: &Block) -> bool {
        if self.is_a_whole_file() || other.is_a_whole_file() {
            return self.is_a_whole_file();
        }
        let (own, its) = (&self.measured.bytes, &other.measured.bytes);
        own.start <= its.start && its.end <= own.end
    }

    /// `edit`, which was typed in this block of a whole file, as an edit of the file.
    pub fn edit_as_named(&self, edit: &BlockTextEdit) -> TextEdit {
        TextEdit {
            file: self.file.clone(),
            version: edit.version.clone(),
            time: TimeOfTheVersion::Holding(edit.last_change),
            range: edit.range.clone(),
            text: edit.text.clone(),
        }
    }

    /// `text` in place of the bytes `range` of this stretch's text now, as an edit of the file. `51..51` in
    /// the block of `now` is the point 1,037 of version A.
    pub fn edit_now(&self, range: &Range<usize>, text: &str) -> TextEdit {
        let start = self.measured.bytes.start;
        TextEdit {
            file: self.file.clone(),
            version: naming(self.measured.version),
            time: TimeOfTheVersion::Latest,
            range: start + range.start..start + range.end,
            text: text.to_string(),
        }
    }

    /// All that this stretch went through since the text that `edit` is measured in, or `None` when it no
    /// longer knows that text. A text typed and taken out again gives one version twice, and the last change
    /// that the edit names says which of the two it is. A finding gives another text at one version and one
    /// change, and the edit names that too. Three that no one text had together are not known either.
    pub fn passed_since(&self, edit: &BlockTextEdit) -> Option<StillToPass<'_>> {
        if self.moment().is_named_by(edit) {
            return Some(StillToPass::default());
        }
        self.passed.since(edit)
    }

    /// All that this stretch went through after the finding `number`, or `None` when it no longer knows.
    pub fn passed_after(&self, number: FindingNumber) -> Option<StillToPass<'_>> {
        self.passed.after_the_finding(number)
    }

    /// Whether this is a stretch and still knows the text that `edit` is measured in. Of a whole file the
    /// workspace knows it.
    pub fn knows_the_text_of(&self, edit: &BlockTextEdit) -> bool {
        !self.is_a_whole_file() && self.passed_since(edit).is_some()
    }

    fn moment(&self) -> Moment {
        Moment {
            version: self.measured.version,
            last_change: self.measured.last_change,
            finding: self.finding,
        }
    }

    /// What the changes after `last` did to this stretch, oldest first, as far as it remembers.
    pub fn changes_after(&self, last: LastChange) -> impl Iterator<Item = &BlockChange> {
        self.passed.changes_after(last)
    }

    /// This block after a finding that moved an edge of a block of its file, which put its bytes where
    /// `found` says. `before` is the same block before that finding, or `None` for one that the finding made.
    ///
    /// One that is nowhere remembers nothing. It has the number too, as all the blocks of the file are told
    /// again.
    pub fn after_the_finding(mut self, found: BytesFound, before: Option<&Block>) -> Block {
        let had_a_text = before.filter(|before| before.bytes().is_some());
        let before = had_a_text.map(|before| (before.moment(), before.length()));
        self.finding = found.number;
        if self.bytes().is_some() {
            let finding = FindingPassed { before, found };
            self.passed.remember(Passed::Finding(Arc::new(finding)));
        }
        self
    }

    /// What `change` did to a block of the whole file, which remembers no changes. `None` for a
    /// stretch.
    pub fn whole_file_through(&self, change: &ChangeMade) -> Option<BlockChange> {
        let whole_file = self.measured.whole_file;
        let step = whole_file.then(|| self.step_from(&self.measured, change, &[]));
        step.flatten().map(|step| step.change)
    }

    /// The block as it is now, given what the workspace answered when its file's text was asked
    /// for. Bytes that are not UTF-8 give an unreadable block; any other refusal says that the file is not
    /// there, and gives a lost one. Only a workspace that is closed, as the core stops, is a refusal here
    /// too.
    pub fn now(&self, file: &Result<FileText, Refusal>) -> Result<BlockNow, DocumentsRefusal> {
        match file {
            Ok(file) => Ok(self.read_in(file)),
            Err(Refusal::Closed) => Err(DocumentsRefusal::Workspace(Refusal::Closed)),
            Err(Refusal::NotUtf8 { .. }) => Ok(self.now_unreadable()),
            Err(_) => Ok(self.without_text(BlockState::Lost)),
        }
    }

    /// The block in the text of its file: the whole file, measured again; the stretch, where it is in that
    /// text; else the block as it was last told, until its node is looked for.
    pub fn read_in(&self, file: &FileText) -> BlockNow {
        if self.measured.whole_file {
            let lines = (1, last_line(&file.text));
            self.shown(lines, file.text.clone(), file.last_change, file)
        } else if self.is_at(file.version) {
            // Changes may wait that led back to this version: these bytes are from before them.
            let text = file.text[self.measured.bytes.clone()].to_string();
            self.shown(self.measured.lines, text, self.measured.last_change, file)
        } else if self.is_unreadable() {
            self.now_unreadable()
        } else {
            self.without_text(BlockState::Lost)
        }
    }

    /// The block while the bytes of its file are not UTF-8 text.
    pub fn now_unreadable(&self) -> BlockNow {
        let file = self.file.clone();
        let reason = Refusal::NotUtf8 { file };
        self.without_text(BlockState::Unreadable { reason })
    }

    /// Whether whoever watches was told last that the block cannot be read.
    pub fn is_unreadable(&self) -> bool {
        self.whereabouts == Whereabouts::Nowhere(ToldAs::Unreadable)
    }

    /// This block once the change `change` to its file is announced, and what is to be told of it.
    ///
    /// - A change already told gives nothing.
    /// - A change the block went through ahead of its announcement gives what it did then, once.
    /// - One that it went past without going through moves nothing, and is told as it is for the
    ///   place the block was last told to be. It is seldom so: with more than the 10,000 changes
    ///   waiting than its file keeps, a whole file typed in goes through those kept alone: change 1 is
    ///   then told from the text before it, and the others after that.
    /// - The block goes through any other, with every text put at its edges outside it, but for a guess
    ///   inside it (see `is_guessed_inside`).
    /// - Of a block that is nowhere nothing is told: whoever watches knows it as lost, or is told all of it
    ///   once its node is found.
    pub fn follow(self, change: &ChangeMade) -> (Block, Option<BlockChange>) {
        if self.told.last_change.holds(change.number) {
            return (self, None);
        }
        let (block, _) = self.through(change, &[]);
        if block.is_a_stretch_nowhere() {
            return (block, None);
        }
        let step = block.waiting(change);
        match step.or_else(|| block.skipped(change).map(Arc::new)) {
            Some(step) => block.telling(&step),
            None => (block, None),
        }
    }

    /// What `change` did to this block when the block went through it, if that is not told yet.
    fn waiting(&self, change: &ChangeMade) -> Option<Arc<Step>> {
        let mut untold = self.untold.iter();
        untold
            .find(|step| step.change.number == change.number)
            .cloned()
    }

    /// What `change` does to this block where it was last told to be, if the block is past the
    /// change. So one that it went past without going through is told all the same.
    fn skipped(&self, change: &ChangeMade) -> Option<Step> {
        if !self.measured.last_change.holds(change.number) {
            return None;
        }
        self.step_from(&self.told, change, &[])
    }

    /// This block with `change` followed, and what the change did to it, which waits in the block
    /// until the change is announced.
    ///
    /// The block stays as it is, with `None`, when it has passed the change already. A stretch that is
    /// nowhere takes the change's number and version alone. So does one at another version than the change
    /// starts from, and it is nowhere from then on. A block may go past changes whose events still wait:
    /// `follow` tells of those too.
    ///
    /// `typed_in` says where each edit of the change was typed, in the order of the edits, as
    /// this block sees it. One that is missing was typed elsewhere, so `&[]` is somebody else's
    /// change. It decides whether text put exactly at the block's first or last byte is
    /// inside the block or outside it, as two blocks may touch there, and whether the block's edges
    /// count as kept again after a guess (see `edges_after`).
    ///
    /// The block of `now` in version A, bytes 986 to 1,044, goes through `(` at 1,037 to bytes 986
    /// to 1,045, with the one edit `51..51 "("`. A whole file is always bytes 0 to the file's
    /// length, and every edit is inside it.
    pub fn through(
        self,
        change: &ChangeMade,
        typed_in: &[TypedIn],
    ) -> (Block, Option<BlockChange>) {
        if self.measured.last_change.holds(change.number) {
            return (self, None);
        }
        if self.is_a_stretch_nowhere() {
            return (self.past(change), None);
        }
        match self.step_from(&self.measured, change, typed_in) {
            Some(step) => {
                let block_change = step.change.clone();
                (self.moved_by(step), Some(block_change))
            }
            None => (self.with_no_history().past(change), None),
        }
    }

    /// This block, which is nowhere, with the number and the version of `change`.
    fn past(mut self, change: &ChangeMade) -> Block {
        self.measured.version = change.new;
        self.measured.last_change = LastChange::Numbered(change.number);
        self
    }

    /// What `change` does to this block when it is at `place`: where the block is then, and what is
    /// to be told. `None` for a stretch at another version than the change starts from.
    fn step_from(
        &self,
        place: &WholeLines,
        change: &ChangeMade,
        typed_in: &[TypedIn],
    ) -> Option<Step> {
        let (bytes, edits) = if place.whole_file {
            let edits = change.edits.iter().map(whole).collect();
            (0..change.text.len(), edits)
        } else if place.version == change.old {
            stretch_through(&place.bytes, &change.edits, typed_in)
        } else {
            return None;
        };
        let lines = lines_of(&change.text, &bytes);
        let guess = guess_on(&place.bytes, &change.edits, change.before.len());
        let is_a_touched_stretch = guess.touched_it() && !place.whole_file;
        Some(Step {
            change: BlockChange {
                block: self.number,
                number: change.number,
                old: change.old,
                new: change.new,
                finding: self.finding,
                author: change.author,
                edits,
                lines,
            },
            last_change_before: place.last_change,
            length_before: place.bytes.len(),
            edges: self.edges_after(guess.edges(), change, typed_in),
            kept_by_a_guess: is_a_touched_stretch
                .then(|| KeptLines::of(change, &place.bytes, &bytes)),
            measured: WholeLines {
                bytes,
                lines,
                version: change.new,
                last_change: LastChange::Numbered(change.number),
                ..place.clone()
            },
        })
    }

    /// This block after `step`, which waits to be told. It is where the step left it, and what is
    /// known of its edges is then what the step says. A whole file that is nowhere stays so.
    fn moved_by(mut self, step: Step) -> Block {
        let step = Arc::new(step);
        self.measured = step.measured.clone();
        if let Whereabouts::InTheText(_) = self.whereabouts {
            self.whereabouts = Whereabouts::InTheText(step.edges);
        }
        // The bytes of a whole file are the file's in any version, so it has nothing to remember.
        if !self.is_a_whole_file() {
            self.passed.remember(Passed::Change(Arc::clone(&step)));
        }
        self.untold.push_back(step);
        self
    }

    /// What is known of this block's edges after `change`, which alone does `of_the_change` to them.
    ///
    /// An edge that is a guess stays one until the block's node is found, or until a text is typed in the
    /// block: that text is the person's own and must stay in it, so both edges
    /// count as kept until the next guess that reaches them.
    ///
    /// A checkout makes the edges of an emptied block a guess. Once `fn fresh() {}` is typed in it they count
    /// as kept, and the block is that function when its node is looked for.
    fn edges_after(
        &self,
        of_the_change: Edges,
        change: &ChangeMade,
        typed_in: &[TypedIn],
    ) -> Edges {
        match self.whereabouts {
            Whereabouts::InTheText(Edges::Guessed)
                if !has_a_text_typed_in_it(&change.edits, typed_in) =>
            {
                Edges::Guessed
            }
            _ => of_the_change,
        }
    }

    /// This block with `step` told, and what is to be told of it: nothing of a block that was told lost.
    fn telling(mut self, step: &Step) -> (Block, Option<BlockChange>) {
        self.untold
            .retain(|waiting| waiting.change.number > step.change.number);
        self.told = step.measured.clone();
        let change = self.bytes().is_some().then(|| step.change.clone());
        (self, change)
    }

    /// This block with every change it has followed counted as told, so that `follow` gives nothing of
    /// any of them.
    pub fn with_all_told(self) -> Block {
        Block {
            told: self.measured.clone(),
            untold: VecDeque::new(),
            ..self
        }
    }

    /// Whether this block followed a change that nobody was told of yet.
    pub fn has_changes_to_tell(&self) -> bool {
        !self.untold.is_empty()
    }

    /// Counts every change that this block has followed as told, and gives what those did to it that nobody was
    /// told of yet, oldest first. Of a block that is nowhere nothing is told, as in `follow`.
    pub fn tell_its_changes(&mut self) -> Vec<BlockChange> {
        let is_told_of = self.bytes().is_some();
        self.told = self.measured.clone();
        let untold = std::mem::take(&mut self.untold);
        let told = untold.iter().filter(|_| is_told_of);
        told.map(|step| step.change.clone()).collect()
    }

    /// The block with its `text`, which is on `lines` and holds the changes up to `last_change`.
    fn shown(
        &self,
        lines: (usize, usize),
        text: String,
        last_change: LastChange,
        file: &FileText,
    ) -> BlockNow {
        BlockNow {
            number: self.number,
            file: self.file.clone(),
            kind: self.measured.mark.kind.clone(),
            first_line: self.measured.mark.first_line.clone(),
            state: BlockState::Shown,
            lines,
            text,
            version: file.version,
            last_change,
            finding: self.finding,
            unsaved: file.unsaved,
            brought: self.brought.clone(),
            role: self.role.clone(),
            fold: self.fold,
        }
    }

    fn without_text(&self, state: BlockState) -> BlockNow {
        BlockNow {
            number: self.number,
            file: self.file.clone(),
            kind: self.measured.mark.kind.clone(),
            first_line: self.measured.mark.first_line.clone(),
            state,
            lines: self.measured.lines,
            text: String::new(),
            version: self.measured.version,
            last_change: self.measured.last_change,
            finding: self.finding,
            unsaved: false,
            brought: self.brought.clone(),
            role: self.role.clone(),
            fold: self.fold,
        }
    }

    fn overlaps(&self) -> DocumentsRefusal {
        DocumentsRefusal::BlockOverlaps {
            block: self.number,
            kind: self.measured.mark.kind.clone(),
            first_line: self.measured.mark.first_line.clone(),
        }
    }
}

/// All 32 digits of `version`, as an edit names it.
fn naming(version: Version) -> HexStart {
    HexStart::parse(&version.to_string()).expect("a version is written as 32 hex digits")
}

/// The bytes of `stretch` after `edits`, one after another, and the parts of them inside it. An edit
/// guessed inside the stretch counts as typed in it (see `is_guessed_inside`).
fn stretch_through(
    stretch: &Range<usize>,
    edits: &[Edit],
    typed_in: &[TypedIn],
) -> (Range<usize>, Vec<BlockEdit>) {
    let typed_in = typed_in.iter().chain(iter::repeat(&TypedIn::Elsewhere));
    let start = (stretch.clone(), Vec::new());
    edits
        .iter()
        .zip(typed_in)
        .fold(start, |(bytes, mut inside), (edit, typed_in)| {
            let typed_in = if is_guessed_inside(edit, stretch) {
                TypedIn::ThisStretch
            } else {
                *typed_in
            };
            let (bytes, part) = through_edit(&bytes, edit, typed_in);
            inside.extend(part);
            (bytes, inside)
        })
}

/// `edit` as an edit inside a block of the whole file, where a byte of the block is that byte of the
/// file.
fn whole(edit: &Edit) -> BlockEdit {
    BlockEdit {
        range: edit.replaced(),
        text: edit.inserted().to_string(),
    }
}

/// The first and last lines of `bytes` in `text`, counted from 1. A line end at the end of `bytes`
/// starts no line of its own, so bytes 986 to 1,044 of version A are lines 35 to 37. With no bytes
/// it is the one line the place is on.
fn lines_of(text: &Text, bytes: &Range<usize>) -> (usize, usize) {
    let place = |offset: usize| {
        text.line_column(offset)
            .expect("a block's bytes lie inside its file's text, on character boundaries")
    };
    let first = place(bytes.start).line;
    let end = place(bytes.end);
    let ends_with_a_line_end = end.column == 0 && end.line > first;
    (first, end.line - usize::from(ends_with_a_line_end))
}

/// The same for a text that is not worked out into lines. It counts them, so it is for a block that
/// seldom needs it.
fn lines_in(text: &str, bytes: &Range<usize>) -> (usize, usize) {
    let first = last_line_begun(&text[..bytes.start]);
    let inside = &text[bytes.clone()];
    (first, first + last_line(inside) - 1)
}

/// The number of the line that a place just after `above` is on: 1 at the start of a text.
fn last_line_begun(above: &str) -> usize {
    1 + above.matches('\n').count()
}

/// The number of the line `text` ends on, counted from 1, a last line end not starting a line of
/// its own: 38 for the 1,046 bytes of version A, which end with one, and 1 for an empty text.
/// It is the workspace's count for the file's own node (see `WholeLines::of_the_file`), which a
/// test holds it to.
fn last_line(text: &str) -> usize {
    let before_the_last_line_end = text.strip_suffix('\n').unwrap_or(text);
    1 + before_the_last_line_end.matches('\n').count()
}
