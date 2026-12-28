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
    ChangeMade, ChangeNumber, FilePath, FileText, LastChange, Refusal, TextEdit, TimeOfTheVersion,
    WholeLines,
};

use super::block_change::{BlockChange, BlockEdit};
use super::block_text_edit::BlockTextEdit;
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
    /// block's lines were measured in, so where they are now is not known. `document_text` takes a
    /// block through the changes that wait to be followed, so this is only for a change that it cannot
    /// go through: one on the disk that no command has taken in yet, or none at all, as when another
    /// file with another text was made through the core, or renamed to the path, where the file went.
    Behind,
    /// The block's file is there but cannot be read, and `reason` is the workspace's refusal:
    /// `NotUtf8` once its bytes are not UTF-8 text, or `Disk` with the system's message. It is
    /// shown again once the file can be read: a whole-file block at once, a stretch only if the
    /// file is back at its version.
    Unreadable { reason: Refusal },
    /// The block's file is not there: it was deleted or moved away, or a folder stands at its
    /// path. When another program puts a file there again, the change that makes from the text that went
    /// shows the block again.
    Lost,
}

/// A block as it is now, as `document_text` gives it.
///
/// The block of `now` in version A of `fixed_clock.rs` is lines 35 to 37, the 58 bytes from 986
/// to 1,044, labelled `function_item` and `fn now(&self) -> SystemTime {`, shown, at version
/// `5613ed51`. Once `at` is renamed above it, it is shown with the same text at the file's new
/// version, and holds change 1.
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
    /// The last change to the file that the block's text holds, read together with the
    /// text: none yet when it holds none. Whoever starts from this text has had the changes up to that
    /// one, and names it in what they type (see `BlockTextEdit`). For a block that is not shown it
    /// is the last change followed.
    pub last_change: LastChange,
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
    /// The last changes that a stretch went through, oldest first, at most [`KEPT_VERSIONS`]. An
    /// edit may be measured in the version before any of them.
    followed: VecDeque<Arc<Step>>,
    /// Where the block was after the last change told of, or counted as told. It may have followed
    /// later ones already, ahead of their announcement.
    told: WholeLines,
    /// The changes followed and not yet told, oldest first. Each is taken out when it is announced
    /// and `follow_changes` is called, and all of them by `catch_up`, so they pile up if nobody ever
    /// calls either.
    untold: VecDeque<Arc<Step>>,
}

/// How many versions before the one now an edit in a stretch may be measured in.
const KEPT_VERSIONS: usize = 256;

/// What one change did to a block, and where it left it.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Step {
    change: BlockChange,
    /// The last change that the block had followed before this one.
    last_change_before: LastChange,
    /// How many bytes the block had before the change.
    length_before: usize,
    /// The block after the change.
    measured: WholeLines,
}

/// Which text of its file an edit was measured in: the one now, or the one that the change of this
/// number started from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TimeNamed {
    Now,
    Before(ChangeNumber),
}

impl Block {
    /// Block `number` of `file`, over the whole lines `measured`.
    pub fn new(number: BlockNumber, file: FilePath, measured: WholeLines) -> Block {
        Block {
            number,
            file,
            followed: VecDeque::new(),
            told: measured.clone(),
            untold: VecDeque::new(),
            measured,
        }
    }

    /// The block's number in its document.
    pub fn number(&self) -> BlockNumber {
        self.number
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
    /// refused as `BlockBehind`: where its lines are now is not known. So is one with changes to
    /// follow that led back to the same version, as its lines may be elsewhere in the same text.
    pub fn apart_from(&self, new: &Block) -> Result<(), DocumentsRefusal> {
        if self.file != new.file {
            return Ok(());
        }
        if self.measured.whole_file || new.measured.whole_file {
            return Err(self.overlaps());
        }
        let one_time = self.measured.version == new.measured.version
            && self.measured.last_change == new.measured.last_change;
        if !one_time {
            return Err(DocumentsRefusal::BlockBehind { block: self.number });
        }
        if share_a_byte(&self.measured.bytes, &new.measured.bytes) {
            return Err(self.overlaps());
        }
        Ok(())
    }

    /// Whether this block is above `new` in the file they share. `new` has just been measured, and
    /// the two are known to be apart. `now`, bytes 986 to 1,044, is above the `}` that starts at
    /// 1,044, and so is `now` once it is emptied and bytes 1,044 to 1,044.
    pub fn is_above(&self, new: &Block) -> bool {
        self.file == new.file && self.measured.bytes.end <= new.measured.bytes.start
    }

    /// The last change to its file that the block has followed.
    pub fn last_change(&self) -> LastChange {
        self.measured.last_change
    }

    /// Whether the block's place is known in `version` of its file, the latest one: that of a whole
    /// file always is.
    pub fn is_at(&self, version: Version) -> bool {
        self.measured.whole_file || self.measured.version == version
    }

    /// The block's bytes in `version`, if it is there now.
    pub fn bytes_at(&self, version: Version) -> Option<Range<usize>> {
        self.is_at(version).then(|| self.measured.bytes.clone())
    }

    /// `edit`, which was typed in this block, as an edit of the block's file.
    ///
    /// - In a whole file a byte of the block is that byte of the file, in any version. So the edit
    ///   goes on as it is, and whoever makes it judges its version, its number and its range.
    /// - In a stretch the range is counted in the block's text of the version the edit names. It is
    ///   taken through what each change since did inside the block, and given in the version now. So
    ///   it stays in the block: text that an agent put exactly where the block ends is outside the
    ///   block, and a key typed at that end lands before it. A range that a change touched is refused
    ///   as `TextChanged`, and so is a version that is neither the one now nor one of the 256 before
    ///   it. A range that reaches past the block's text is refused as `OutsideTheBlock`.
    ///
    /// `51..51` in the block of `now` at `5613ed51`, where it is bytes 986 to 1,044, is the point 1,037
    /// of the file.
    pub fn in_the_file(&self, edit: &BlockTextEdit) -> Result<TextEdit, DocumentsRefusal> {
        let (version, time, range) = if self.measured.whole_file {
            let time = TimeOfTheVersion::Holding(edit.last_change);
            (edit.version.clone(), time, edit.range.clone())
        } else {
            let in_the_block = self.range_now(edit)?;
            let start = self.measured.bytes.start;
            let range = start + in_the_block.start..start + in_the_block.end;
            // The range is measured in the text the file has now, so that is the time meant.
            (
                naming(self.measured.version),
                TimeOfTheVersion::Latest,
                range,
            )
        };
        Ok(TextEdit {
            file: self.file.clone(),
            version,
            time,
            range,
            text: edit.text.clone(),
        })
    }

    /// The range of `edit`, counted from the block's first byte, in the block's text now.
    fn range_now(&self, edit: &BlockTextEdit) -> Result<Range<usize>, DocumentsRefusal> {
        let file = || self.file.clone();
        let text_changed = || Refusal::TextChanged { file: file() };
        let range = &edit.range;
        if range.start > range.end {
            return Err(Refusal::NoSuchRange { file: file() }.into());
        }
        let since = self.steps_since(edit).ok_or_else(text_changed)?;
        let length = since
            .first()
            .map_or(self.measured.bytes.len(), |step| step.length_before);
        if range.end > length {
            return Err(DocumentsRefusal::OutsideTheBlock { block: self.number });
        }
        let mut edits = since.iter().flat_map(|step| &step.change.edits);
        let now = edits.try_fold(range.clone(), |range, edit| edit.moves(&range));
        Ok(now.ok_or_else(text_changed)?)
    }

    /// The changes that this stretch went through since the text that `edit` is measured in, oldest
    /// first, or `None` when it no longer knows that text. A text typed and taken out again gives
    /// one version twice, and the last change that the edit names says which of the two it is. A version
    /// and a last change that no one text had together are not known either.
    fn steps_since(&self, edit: &BlockTextEdit) -> Option<Vec<&Step>> {
        let is_the_text = |version: Version, last_change: LastChange| {
            edit.last_change == last_change && edit.version.fits(&version.hash())
        };
        if is_the_text(self.measured.version, self.measured.last_change) {
            return Some(Vec::new());
        }
        let first = self
            .followed
            .iter()
            .position(|step| is_the_text(step.change.old, step.last_change_before))?;
        Some(self.followed.range(first..).map(Arc::as_ref).collect())
    }

    /// The time that `edit` names, if this stretch still knows it. A whole file knows none:
    /// the workspace does.
    pub fn time_named(&self, edit: &BlockTextEdit) -> Option<TimeNamed> {
        if self.measured.whole_file {
            return None;
        }
        let since = self.steps_since(edit)?;
        let first = since.first().map(|step| step.change.number);
        Some(first.map_or(TimeNamed::Now, TimeNamed::Before))
    }

    /// What the change `first` and those after it did to this stretch, oldest first, as far as it
    /// remembers.
    pub fn changes_from(&self, first: ChangeNumber) -> impl Iterator<Item = &BlockChange> {
        let followed = self.followed.iter().map(|step| &step.change);
        followed.filter(move |change| change.number >= first)
    }

    /// What `change` did to a block of the whole file, which remembers no changes. `None` for a
    /// stretch.
    pub fn whole_file_through(&self, change: &ChangeMade) -> Option<BlockChange> {
        let whole_file = self.measured.whole_file;
        let step = whole_file.then(|| self.step_from(&self.measured, change, &[]));
        step.flatten().map(|step| step.change)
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
            self.shown(lines, file.text.clone(), file.last_change, file)
        } else if file.version == self.measured.version {
            // Changes may wait that led back to this version: these bytes are from before them.
            let text = file.text[self.measured.bytes.clone()].to_string();
            self.shown(self.measured.lines, text, self.measured.last_change, file)
        } else {
            self.without_text(BlockState::Behind, file.unsaved)
        }
    }

    /// This block once the change `change` to its file is announced, and what is to be told of it.
    ///
    /// - A change already told gives nothing.
    /// - A change the block went through ahead of its announcement gives what it did then, once.
    /// - One that it went past without going through moves nothing, and is told as it is for the
    ///   place the block was last told to be. It is seldom so: with more than the 10,000 changes
    ///   waiting than its file keeps, a whole file typed in goes through those kept alone: change 1 is
    ///   then told from the text before it, and the others after that.
    /// - The block goes through any other, with every text put at its edges outside it. A stretch
    ///   can do so only from the version it is measured in; at another version it is left as it is,
    ///   and nothing is told. A whole file follows whatever its version.
    pub fn follow(self, change: &ChangeMade) -> (Block, Option<BlockChange>) {
        if self.told.last_change.holds(change.number) {
            return (self, None);
        }
        let (block, _) = self.through(change, &[]);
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
    /// The block stays as it is, with `None`, when it has passed the change already, and when it
    /// is a stretch at another version than the change starts from: where its bytes are is then
    /// not known. A block may go past changes whose events still wait: `follow` tells of those too.
    ///
    /// `typed_in` says where each edit of the change was typed, in the order of the edits, as
    /// this block sees it. One that is missing was typed elsewhere, so `&[]` is somebody else's
    /// change. It decides whether text put exactly at the block's first or last byte is
    /// inside the block or outside it, as two blocks may touch there.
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
        match self.step_from(&self.measured, change, typed_in) {
            Some(step) => {
                let block_change = step.change.clone();
                (self.moved_by(step), Some(block_change))
            }
            None => (self, None),
        }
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
        Some(Step {
            change: BlockChange {
                block: self.number,
                number: change.number,
                old: change.old,
                new: change.new,
                author: change.author,
                edits,
                lines,
            },
            last_change_before: place.last_change,
            length_before: place.bytes.len(),
            measured: WholeLines {
                bytes,
                lines,
                version: change.new,
                last_change: LastChange::Numbered(change.number),
                ..place.clone()
            },
        })
    }

    /// This block after `step`, which waits to be told.
    fn moved_by(mut self, step: Step) -> Block {
        let step = Arc::new(step);
        self.measured = step.measured.clone();
        self.remember(&step);
        self.untold.push_back(step);
        self
    }

    /// Puts `step` among the changes followed, and forgets the oldest past [`KEPT_VERSIONS`]. A whole
    /// file remembers none, as its bytes are the file's in any version.
    fn remember(&mut self, step: &Arc<Step>) {
        if self.measured.whole_file {
            return;
        }
        self.followed.push_back(Arc::clone(step));
        if self.followed.len() > KEPT_VERSIONS {
            self.followed.pop_front();
        }
    }

    /// This block with `step` told, and what is to be told of it.
    fn telling(mut self, step: &Step) -> (Block, Option<BlockChange>) {
        self.untold
            .retain(|waiting| waiting.change.number > step.change.number);
        self.told = step.measured.clone();
        (self, Some(step.change.clone()))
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
            unsaved: file.unsaved,
        }
    }

    fn without_text(&self, state: BlockState, unsaved: bool) -> BlockNow {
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
            unsaved,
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

/// Whether the workspace's refusal says there is no file at the path: nothing at all, or a
/// folder.
fn is_not_there(refusal: &Refusal) -> bool {
    matches!(refusal, Refusal::NoSuchFile { .. }) || refusal.is_a_folder()
}

/// Whether two ranges of bytes have a byte in common. `986..1044` and `1044..1046` do not.
fn share_a_byte(one: &Range<usize>, other: &Range<usize>) -> bool {
    one.start < other.end && other.start < one.end
}

/// All 32 digits of `version`, as an edit names it.
fn naming(version: Version) -> HexStart {
    HexStart::parse(&version.to_string()).expect("a version is written as 32 hex digits")
}

/// The bytes of `stretch` after `edits`, one after another, and the parts of them inside it.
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
            let (bytes, part) = through_edit(&bytes, edit, *typed_in);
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

/// The number of the line `text` ends on, counted from 1, a last line end not starting a line of
/// its own: 38 for the 1,046 bytes of version A, which end with one, and 1 for an empty text.
/// It is the workspace's count for the file's own node (see `WholeLines::of_the_file`), which a
/// test holds it to.
fn last_line(text: &str) -> usize {
    let before_the_last_line_end = text.strip_suffix('\n').unwrap_or(text);
    1 + before_the_last_line_end.matches('\n').count()
}
