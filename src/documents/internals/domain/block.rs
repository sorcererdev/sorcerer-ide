//! A block: the whole lines of one node of a file, as a document keeps them, and the block as it
//! is now, with its text.

use std::fmt;
use std::ops::Range;

use crate::kernel::hash::Version;
use crate::workspace::{FilePath, FileText, Refusal, WholeLines};

use super::refusal::DocumentsRefusal;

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
    /// file cannot yet follow a change (that comes with typed edits), so once its file changes it
    /// stays behind.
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
/// `5613ed51`. Once `at` is renamed above it, it is behind: no text, and still `5613ed51`.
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
/// block; part 3, where blocks follow changes, keeps this exception unless the maintainer drops
/// it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Block {
    number: BlockNumber,
    file: FilePath,
    measured: WholeLines,
}

impl Block {
    /// Block `number` of `file`, over the whole lines `measured`.
    pub fn new(number: BlockNumber, file: FilePath, measured: WholeLines) -> Block {
        Block {
            number,
            file,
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

/// The number of the line `text` ends on, counted from 1, a last line end not starting a line of
/// its own: 38 for the 1,046 bytes of version A, which end with one, and 1 for an empty text.
/// It is the workspace's count for the file's own node (see `WholeLines::of_the_file`), which a
/// test holds it to.
fn last_line(text: &str) -> usize {
    let before_the_last_line_end = text.strip_suffix('\n').unwrap_or(text);
    1 + before_the_last_line_end.matches('\n').count()
}
