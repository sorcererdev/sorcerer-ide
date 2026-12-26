//! A block: the whole lines of one node of a file, as a document keeps them, and the block as it
//! is now, with its text.

use std::fmt;
use std::iter;
use std::ops::Range;

use crate::kernel::edit::Edit;
use crate::kernel::hash::Version;
use crate::kernel::text::Text;
use crate::workspace::{ChangeMade, ChangeNumber, FilePath, FileText, Refusal, WholeLines};

use super::block_change::{BlockChange, BlockEdit};
use super::refusal::DocumentsRefusal;
use super::stretch::{TypedIn, through_edit};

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

/// Whether a block's text can be shown now. Only a shown block has text; in the three other
/// states it keeps its place, its label, its lines and its own version.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum BlockState {
    /// The text is there. The block is the whole file, or its file is still at the version its
    /// lines were measured in.
    Shown,
    /// The block's file is there and can be read, but it is at another version than the one the
    /// block's lines were measured in, so where they are now is not known. A block of less than a
    /// file is behind from a change to its file until `follow_changes` follows that change. It
    /// stays behind when the file changed while it was not open, as nobody saw that change.
    Behind,
    /// The block's file is there but cannot be read, and `reason` is the workspace's refusal:
    /// `NotUtf8` once its bytes are not UTF-8 text, or `Disk` with the system's message. It is
    /// shown again once the file can be read: a whole-file block at once, a stretch only if the
    /// file is back at its version.
    Unreadable { reason: Refusal },
    /// The block's file is not there: it was deleted or moved away, or a folder stands at its
    /// path.
    Lost,
}

/// A block as it is now, as `document_text` gives it.
///
/// The block of `now` in version A of `fixed_clock.rs` is lines 35 to 37, the 58 bytes from 986
/// to 1,044, labelled `function_item` and `fn now(&self) -> SystemTime {`, shown, at version
/// `5613ed51`. Once `at` is renamed above it, it is behind: no text, and still `5613ed51`. When the
/// rename is followed it is shown again, with the same text, at the file's new version.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BlockNow {
    pub number: BlockNumber,
    pub file: FilePath,
    /// The kind of the node the block was opened from, such as `function_item`; `file` for the
    /// file's own node.
    pub kind: String,
    /// The first line of that node, its lead left out.
    pub first_line: String,
    pub state: BlockState,
    /// The first and the last line, counted from 1, both included. A block that is not shown
    /// gives the lines it was last measured in.
    pub lines: (usize, usize),
    /// The block's whole lines, each line end included; empty when it is not shown.
    pub text: String,
    /// The file's version now when the block is shown; the version the block was measured in
    /// when it is not.
    pub version: Version,
    /// Whether the file has changes not yet saved. False for a block that is lost or cannot be
    /// read.
    pub unsaved: bool,
}

/// A block as a document keeps it: its number, its file, and the whole lines of the node it was
/// opened from, with that node's label and the version they were measured in. Its text is never
/// kept: it is read from the workspace each time.
///
/// A block opened from a file's own node is the whole file for good. It is measured again at
/// each read, so text that anyone adds at the file's first or last byte is in it. This departs
/// from the design (section 5.4: "an edit that someone else makes exactly at a block's edge is
/// outside the block"), which would leave an agent's new last function out of a whole-file
/// block. The exception stands unless the maintainer drops it.
///
/// A block of less than a file is a stretch. It follows each change to its file, one after another
/// (see `Block::follow`), and there that rule holds.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Block {
    number: BlockNumber,
    file: FilePath,
    /// Where the block is now, and its label, which stays that of the node it was opened from.
    /// `measured.last_change` is the last change it has followed.
    measured: WholeLines,
    /// Where it was in the file's versions before that one, oldest first, at most
    /// [`KEPT_VERSIONS`]: an edit may be measured in a version that is no longer the latest.
    earlier: Vec<Earlier>,
    /// The number of the last change told of. The block may have followed later ones already, ahead
    /// of their announcement.
    told: Option<ChangeNumber>,
    /// What the changes followed and not yet told did to it, oldest first.
    untold: Vec<BlockChange>,
}

/// How many of the versions before the one now a block remembers its bytes in.
const KEPT_VERSIONS: usize = 256;

/// The bytes a block had in a version of its file.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Earlier {
    version: Version,
    bytes: Range<usize>,
}

impl Block {
    /// Block `number` of `file`, over the whole lines `measured`.
    pub fn new(number: BlockNumber, file: FilePath, measured: WholeLines) -> Block {
        Block {
            number,
            file,
            told: measured.last_change,
            untold: Vec::new(),
            earlier: Vec::new(),
            measured,
        }
    }

    /// The file whose text the block shows.
    pub fn file(&self) -> &FilePath {
        &self.file
    }

    /// `Ok` when `new` lies apart from this block, so the two may be in one document.
    ///
    /// Blocks of two files are apart. In one file, the whole file overlaps every block, and two
    /// stretches overlap when they share a byte: `now`, bytes 986 to 1,044, and the `}` after
    /// it, bytes 1,044 to 1,046, are apart. A stretch measured in another version than `new` is
    /// refused as `BlockBehind`: where its lines are now is not known.
    pub fn apart_from(&self, new: &Block) -> Result<(), DocumentsRefusal> {
        if self.file != new.file {
            return Ok(());
        }
        if self.measured.whole_file || new.measured.whole_file {
            return Err(self.overlaps());
        }
        if self.measured.version != new.measured.version {
            return Err(DocumentsRefusal::BlockBehind { block: self.number });
        }
        if share_a_byte(&self.measured.bytes, &new.measured.bytes) {
            return Err(self.overlaps());
        }
        Ok(())
    }

    /// The block as it is now, given what the workspace answered when its file's text was asked
    /// for. A file that is not there, or a folder at its path, gives a lost block; any other
    /// refusal a block that cannot be read, with that refusal as its reason. Only a workspace
    /// that is closed, as the core stops, is a refusal here too.
    pub fn now(&self, file: &Result<FileText, Refusal>) -> Result<BlockNow, DocumentsRefusal> {
        match file {
            Ok(file) => Ok(self.read_in(file)),
            Err(Refusal::Closed) => Err(DocumentsRefusal::Workspace(Refusal::Closed)),
            Err(refusal) if is_not_there(refusal) => Ok(self.without_text(BlockState::Lost, false)),
            Err(refusal) => {
                let state = BlockState::Unreadable {
                    reason: refusal.clone(),
                };
                Ok(self.without_text(state, false))
            }
        }
    }

    /// `Ok` unless this block is behind its file or cannot read it, given what the workspace
    /// answered for the file's text. Then it is refused as `BlockBehind`: where the block's lines
    /// are now is not known, so a new block of the file might overlap it. A shown block is `Ok`,
    /// and so is a lost one, as there is no file to add a block from.
    pub fn caught_up(&self, file: &Result<FileText, Refusal>) -> Result<(), DocumentsRefusal> {
        match self.now(file)?.state {
            BlockState::Shown | BlockState::Lost => Ok(()),
            BlockState::Behind | BlockState::Unreadable { .. } => {
                Err(DocumentsRefusal::BlockBehind { block: self.number })
            }
        }
    }

    /// The whole file, measured again; the stretch, while the file is at its version; else a
    /// block that is behind.
    fn read_in(&self, file: &FileText) -> BlockNow {
        if self.measured.whole_file {
            let lines = (1, last_line(&file.text));
            self.shown(lines, file.text.clone(), file)
        } else if file.version == self.measured.version {
            let text = file.text[self.measured.bytes.clone()].to_string();
            self.shown(self.measured.lines, text, file)
        } else {
            self.without_text(BlockState::Behind, file.unsaved)
        }
    }

    /// This block once the change `change` to its file is announced, and what is to be told of it.
    ///
    /// - A change already told gives nothing.
    /// - A change the block went through ahead of its announcement gives what it did then, once.
    /// - The block goes through any other, with every text put at its edges outside it. A stretch
    ///   can do so only from the version it is measured in; at another version it is left as it is,
    ///   and nothing is told. A whole file follows whatever its version.
    pub fn follow(&self, change: &ChangeMade) -> (Block, Option<BlockChange>) {
        let number = Some(change.number);
        if number <= self.told {
            (self.clone(), None)
        } else if number <= self.measured.last_change {
            self.told_of(change.number)
        } else if self.measured.whole_file || self.measured.version == change.old {
            let (gone_through, _) = self.through(change, &[]);
            gone_through.told_of(change.number)
        } else {
            (self.clone(), None)
        }
    }

    /// This block with `change` followed, and what the change did to it, which waits in the block
    /// until the change is announced. The change must start at the version the block is measured in,
    /// unless the block is the whole file.
    ///
    /// `typed_in` says where each edit of the change was typed, in the order of the edits, as
    /// this block sees it. One that is missing was typed elsewhere, so `&[]` is somebody else's
    /// change. It decides whether text put exactly at the block's first or last byte is
    /// inside the block or outside it, as two blocks may touch there.
    ///
    /// The block of `now` in version A, bytes 986 to 1,044, goes through `(` at 1,037 to bytes 986
    /// to 1,045, with the one edit `51..51 "("`. A whole file is always bytes 0 to the file's
    /// length, and every edit is inside it.
    pub fn through(&self, change: &ChangeMade, typed_in: &[TypedIn]) -> (Block, BlockChange) {
        let (bytes, edits) = if self.measured.whole_file {
            (
                0..change.text.len(),
                change.edits.iter().map(whole).collect(),
            )
        } else {
            self.stretch_through(&change.edits, typed_in)
        };
        let lines = lines_of(&change.text, &bytes);
        let block_change = BlockChange {
            block: self.number,
            number: change.number,
            old: change.old,
            new: change.new,
            author: change.author,
            edits,
            lines,
        };
        let measured = WholeLines {
            bytes,
            lines,
            version: change.new,
            last_change: Some(change.number),
            ..self.measured.clone()
        };
        (self.moved_to(measured, block_change.clone()), block_change)
    }

    /// The stretch's bytes after `edits`, one after another, and the parts of them inside it.
    fn stretch_through(
        &self,
        edits: &[Edit],
        typed_in: &[TypedIn],
    ) -> (Range<usize>, Vec<BlockEdit>) {
        let typed_in = typed_in.iter().chain(iter::repeat(&TypedIn::Elsewhere));
        let start = (self.measured.bytes.clone(), Vec::new());
        edits
            .iter()
            .zip(typed_in)
            .fold(start, |(bytes, mut inside), (edit, typed_in)| {
                let (bytes, part) = through_edit(&bytes, edit, *typed_in);
                inside.extend(part);
                (bytes, inside)
            })
    }

    /// This block at `measured`, with where it was kept, and `change` waiting to be told.
    fn moved_to(&self, measured: WholeLines, change: BlockChange) -> Block {
        let was = Earlier {
            version: self.measured.version,
            bytes: self.measured.bytes.clone(),
        };
        let too_many = (self.earlier.len() + 1).saturating_sub(KEPT_VERSIONS);
        let earlier = self.earlier.iter().cloned().chain([was]).skip(too_many);
        let untold = self.untold.iter().cloned().chain([change]);
        Block {
            measured,
            earlier: earlier.collect(),
            untold: untold.collect(),
            ..self.clone()
        }
    }

    /// This block with the change `number` told, and what that change did to it, if that waited.
    fn told_of(&self, number: ChangeNumber) -> (Block, Option<BlockChange>) {
        let waited = self.untold.iter().find(|change| change.number == number);
        let later = self.untold.iter().filter(|change| change.number > number);
        let block = Block {
            told: Some(number),
            untold: later.cloned().collect(),
            ..self.clone()
        };
        (block, waited.cloned())
    }

    fn shown(&self, lines: (usize, usize), text: String, file: &FileText) -> BlockNow {
        BlockNow {
            number: self.number,
            file: self.file.clone(),
            kind: self.measured.kind.clone(),
            first_line: self.measured.first_line.clone(),
            state: BlockState::Shown,
            lines,
            text,
            version: file.version,
            unsaved: file.unsaved,
        }
    }

    fn without_text(&self, state: BlockState, unsaved: bool) -> BlockNow {
        BlockNow {
            number: self.number,
            file: self.file.clone(),
            kind: self.measured.kind.clone(),
            first_line: self.measured.first_line.clone(),
            state,
            lines: self.measured.lines,
            text: String::new(),
            version: self.measured.version,
            unsaved,
        }
    }

    fn overlaps(&self) -> DocumentsRefusal {
        DocumentsRefusal::BlockOverlaps {
            block: self.number,
            kind: self.measured.kind.clone(),
            first_line: self.measured.first_line.clone(),
        }
    }
}

/// Whether the workspace's refusal says there is no file at the path: nothing at all, or a
/// folder.
fn is_not_there(refusal: &Refusal) -> bool {
    matches!(refusal, Refusal::NoSuchFile { .. }) || refusal.is_a_folder()
}

/// Whether two ranges of bytes have a byte in common. `986..1044` and `1044..1046` do not.
fn share_a_byte(one: &Range<usize>, other: &Range<usize>) -> bool {
    one.start < other.end && other.start < one.end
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

/// The number of the line `text` ends on, counted from 1, a last line end not starting a line of
/// its own: 38 for the 1,046 bytes of version A, which end with one, and 1 for an empty text.
/// It is the workspace's count for the file's own node (see `WholeLines::of_the_file`), which a
/// test holds it to.
fn last_line(text: &str) -> usize {
    let before_the_last_line_end = text.strip_suffix('\n').unwrap_or(text);
    1 + before_the_last_line_end.matches('\n').count()
}
