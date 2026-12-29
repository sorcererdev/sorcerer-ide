//! One open file: its text, its tree, what the disk held, and the steps and changes since it was
//! opened.

use std::ops::{Deref, Range};
use std::sync::Arc;

use crate::kernel::carry::{Map, carry};
use crate::kernel::edit::Change;
use crate::kernel::hex_start::HexStart;
use crate::kernel::kept::{Applied, Kept};
use crate::kernel::text::Text;
use crate::kernel::tree::{Parse, Tree};

use super::author::Author;
use super::changes::{ChangeNumber, Changes, KeptChange, TimeOfTheVersion};
use super::disk_stamp::LastRead;
use super::file_in_nodes::FileInNodes;
use super::held_node::HeldNode;
use super::last_seen::{Edits, LastSeen};
use super::node_line::NodeLine;
use super::node_now::NodeNow;
use super::refusal::Refusal;
use super::steps::{Checked, Step, Steps};

/// A file as the workspace holds it: the text now, its tree, what the workspace last saw on the
/// disk, and the steps and changes since it was opened. A file that is not open is read into
/// one of these too, for the time a query needs it, with no steps and no changes yet.
///
/// Typed edits may wait in it, and then its tree is not the tree of its text. So it keeps the tree
/// and the steps to itself: whoever needs a node asks for the [`SettledFile`]. The text, the lines
/// and the changes are right either way.
#[derive(Clone, Debug)]
pub struct OpenFile {
    /// The text now.
    text: Text,
    /// The tree of `text`, or with typed edits not yet settled the tree of the text before them.
    tree: Tree,
    /// The typed edits since `tree` was made, or `None` when `tree` is the tree of `text`.
    unsettled: Option<Unsettled>,
    /// What was on the disk at the file's path when the workspace last looked. Edits are unsaved
    /// or not as this and `text` say together (see `unsaved`).
    pub disk: LastSeen,
    /// What the last look that read the file at its path found there, or `None` when that is not known
    /// for certain: the file was never read, or something else was done to it since.
    last_read: Option<LastRead>,
    /// The maps from the version the file was opened at to `tree`'s, one per change that gave a
    /// tree.
    steps: Steps,
    /// The latest changes since the file was opened, whoever made them, each with its number.
    pub changes: Changes,
}

/// A file after one change, and the kernel's map across it: `None` when either parse is broken.
pub struct ChangedFile {
    pub file: SettledFile,
    pub map: Option<Arc<Map>>,
    /// The change itself, the latest of `file`'s.
    pub change: Arc<KeptChange>,
}

/// Typed edits that no tree was made for yet, as `edit_text` does not parse.
///
/// With `(` and then `)` typed after `self.time` in version A, `kept` runs from A, whose tree the
/// file still has, straight to version C.
#[derive(Clone, Debug)]
struct Unsettled {
    /// The kept bytes of all the edits, joined: from the version of the file's tree to its text's.
    kept: Kept,
    /// Who typed the last of them.
    by: Author,
}

/// A file after one typed edit: the same tree, and another text.
pub struct TypedFile {
    pub file: OpenFile,
    /// The edit itself, the latest of `file`'s changes.
    pub change: Arc<KeptChange>,
}

/// A version the file had and still knows.
pub struct KnownVersion {
    pub text: Text,
    /// The changes made since the file last had this version, oldest first. There are none when it
    /// is the version now.
    pub since: Vec<Arc<KeptChange>>,
}

impl OpenFile {
    /// The text now. It can only be read: another text comes with a change, by `changed` or `typed`,
    /// so the file always knows whether its tree is the tree of this text.
    pub fn text(&self) -> &Text {
        &self.text
    }

    /// Whether the text held is one that the disk does not have and a person may still want: edited and not
    /// saved, deleted from the disk while edited, or made here and never saved. Version A opened and left
    /// alone has nothing unsaved; with `now` commented it has, until it is saved or `now` is put back.
    ///
    /// Once the file went under edits it stays unsaved, also when an undo brings back the text that was
    /// saved: the core holds the only one. A file that is closed to everyone has nothing unsaved.
    pub fn unsaved(&self) -> bool {
        match self.disk {
            LastSeen::Version(version) => version != self.text.version(),
            LastSeen::NotThereYet | LastSeen::Gone(Edits::Unsaved) => true,
            LastSeen::Gone(Edits::AllSaved) | LastSeen::NotText => false,
        }
    }

    /// Whether nobody can read or change the file: it went from its path, or its bytes there are not
    /// UTF-8, and nothing was unsaved. It is still held, as the text that the next change at its path
    /// starts from. Such a file is said to be set aside.
    pub fn is_closed_to_everyone(&self) -> bool {
        matches!(
            self.disk,
            LastSeen::Gone(Edits::AllSaved) | LastSeen::NotText
        )
    }

    /// Whether the file was made here and has never been written to the disk, so that a save must
    /// find nothing at its path. `src/new.rs` just created is not there yet; once saved it is
    /// like any other file, even if it is then deleted from the disk.
    pub fn not_there_yet(&self) -> bool {
        self.disk == LastSeen::NotThereYet
    }

    /// The whole text held, as the bytes a save writes.
    pub fn whole_text(&self) -> String {
        self.text
            .slice(0..self.text.len())
            .expect("the whole text lies inside itself")
    }

    /// This file with `disk` as what the workspace last saw on the disk. Typed edits that wait still
    /// do: a save asks for no parse.
    ///
    /// What the last look read is forgotten. After a save, the bytes at the path may already be another
    /// program's, written over ours before anybody could ask for a stamp: so nobody asks, and the next
    /// look reads the file.
    pub fn last_seen_as(&self, disk: LastSeen) -> OpenFile {
        OpenFile {
            disk,
            last_read: None,
            ..self.clone()
        }
    }

    /// What the last look that read the file found on the disk, for a look that need not read it again
    /// while its stamp is the same. It says nothing of what is unsaved: under unsaved edits the disk may
    /// hold another version than the one in `disk`.
    pub fn last_read(&self) -> Option<LastRead> {
        self.last_read
    }

    /// This file with `last_read` as what a look has just read of it.
    pub fn with_last_read(self, last_read: Option<LastRead>) -> OpenFile {
        OpenFile { last_read, ..self }
    }

    /// This file with `changes` in place of its own, as a rename gives it. What the last look read is
    /// forgotten, as it was read at the old path.
    pub fn with_changes(&self, changes: Changes) -> OpenFile {
        OpenFile {
            changes,
            last_read: None,
            ..self.clone()
        }
    }

    /// This file changed by the edits of `change`, which gave `applied`, whose tree is `tree`, by
    /// `by`: with one step more, and one change more, which has the file's next number. The disk is
    /// left as it was: a change through the editor is not saved.
    ///
    /// The kernel carries the nodes across the kept bytes when both trees parsed cleanly. With typed
    /// edits not settled, this file's tree is not the tree of the text that changed, so nothing is
    /// carried and the steps start again at `tree`.
    pub fn changed(&self, change: Change, applied: Applied, tree: Tree, by: Author) -> ChangedFile {
        let map = match self.unsettled {
            None => map_across(&self.tree, &tree, &applied.kept),
            Some(_) => None,
        };
        let steps = steps_after(&self.steps, map.as_ref(), &tree, by);
        let change = Arc::new(self.changes.next(&self.text, change, applied, by));
        let file = SettledFile::of(OpenFile {
            text: change.made.text.clone(),
            tree,
            unsettled: None,
            disk: self.disk,
            last_read: self.last_read,
            steps,
            changes: self.changes.clone().then(Arc::clone(&change)),
        });
        ChangedFile { file, map, change }
    }

    /// This file with the exact edits of `change` typed into it by `by`. The text is another, and
    /// the file has one change more, which has its next number. Nothing is parsed: the tree and the
    /// steps are left as they were, and the edits are joined to those not yet settled.
    ///
    /// `(` typed into version A gives the text of version B, which does not parse, with the tree
    /// of A. Panics if an edit is not inside the text, on character boundaries.
    pub fn typed(&self, change: Change, by: Author) -> TypedFile {
        self.clone().after_typing(change, None, by)
    }

    /// This file with the typed edit `number` taken back by `by`. `reverse` is the reverse of that
    /// edit, moved to where its bytes are in the text now. It is a typed edit like any other (see
    /// `typed`), and says which one it took back.
    pub fn taken_back(self, number: ChangeNumber, reverse: Change, by: Author) -> TypedFile {
        self.after_typing(reverse, Some(number), by)
    }

    fn after_typing(
        self,
        change: Change,
        takes_back: Option<ChangeNumber>,
        by: Author,
    ) -> TypedFile {
        let applied =
            Kept::of_change(&self.text, &change).expect("typed edits land inside the text now");
        let change = self.changes.next(&self.text, change, applied, by);
        let change = Arc::new(change.typed(takes_back));
        let file = OpenFile {
            text: change.made.text.clone(),
            unsettled: Some(self.unsettled_after(&change)),
            changes: self.changes.then(Arc::clone(&change)),
            ..self
        };
        TypedFile { file, change }
    }

    /// The typed edits not yet settled, with `typed` after them.
    fn unsettled_after(&self, typed: &KeptChange) -> Unsettled {
        let kept = match &self.unsettled {
            None => typed.kept.clone(),
            Some(before) => before
                .kept
                .then(&typed.kept)
                .expect("the edits before lead to the text this one was typed into"),
        };
        Unsettled {
            kept,
            by: typed.made.author,
        }
    }

    /// This file with `tree`, the tree of its text, and its typed edits settled: one step more, from
    /// the tree before them straight to `tree`, over their joined kept bytes, by the author who typed
    /// last. The text and its changes stay as they are. A file with nothing to settle is as it was.
    ///
    /// When this file's tree is clean and `tree` is not, nothing is settled: nothing leads across a
    /// broken text, so the edits wait here, and the answer is the file as one node, with who typed
    /// last. A file that did not parse before them has no ids to lose, and its steps start again at
    /// `tree`.
    ///
    /// With `(` and `)` typed into version A, the step is from A to C, and version B between them
    /// is not known to the steps. Panics if typed edits wait and `tree` is the tree of another text
    /// than this file's text now.
    pub fn settled_at(&self, tree: Tree) -> FileInNodes {
        let Some(typed) = &self.unsettled else {
            return FileInNodes::Settled(SettledFile::of(self.clone()));
        };
        if self.tree.parse() == Parse::Clean && tree.parse() == Parse::Broken {
            return FileInNodes::TypedBroken {
                whole: self.as_one_node(tree),
                by: typed.by,
            };
        }
        let map = map_across(&self.tree, &tree, &typed.kept);
        FileInNodes::Settled(SettledFile::of(OpenFile {
            steps: steps_after(&self.steps, map.as_ref(), &tree, typed.by),
            tree,
            unsettled: None,
            ..self.clone()
        }))
    }

    /// This file at its text now, with `tree`, the one node of a broken parse of it. The steps start
    /// there, so only an id read in this text leads anywhere. A change made to it has the file's next
    /// number, as any other.
    fn as_one_node(&self, tree: Tree) -> SettledFile {
        SettledFile::of(OpenFile {
            steps: Steps::starting_at(&tree),
            tree,
            unsettled: None,
            ..self.clone()
        })
    }

    /// Whether no typed edit waits to be settled.
    pub fn is_settled(&self) -> bool {
        self.unsettled.is_none()
    }

    /// The version of the file that `start` fits, among the version now and those before
    /// each change it keeps. `None` when it knows no such version.
    ///
    /// `x` typed into version A and taken out again gives A once more, so the latest `5613ed51` is the
    /// version now, with no changes since. The one that holds no change yet has both changes since. A
    /// last change and a version that no one text had together give `None`.
    pub fn known_version(&self, start: &HexStart, time: TimeOfTheVersion) -> Option<KnownVersion> {
        let is_the_time_now = match time {
            TimeOfTheVersion::Latest => true,
            TimeOfTheVersion::Holding(last) => last == self.changes.last_change(),
        };
        if is_the_time_now && start.fits(&self.text.version().hash()) {
            return Some(KnownVersion {
                text: self.text.clone(),
                since: Vec::new(),
            });
        }
        let since = self.changes.since_the_latest(start, time);
        let text = since.first()?.made.before.clone();
        Some(KnownVersion { text, since })
    }

    /// The bytes of `line`, counted from 1, with its line end. In version A, line 35 starts at
    /// byte 986 with the indent of `now`. Panics if the text has no such line.
    pub fn line_range(&self, line: usize) -> Range<usize> {
        let start = self
            .text
            .start_of_line(line)
            .expect("the line of a node of this file is a line of its text");
        let end = self.text.start_of_line(line + 1);
        start..end.unwrap_or(self.text.len())
    }

    /// The text of `range`, which a node or a line of this file gave. Panics if it is not inside
    /// the text, on character boundaries.
    pub fn slice(&self, range: Range<usize>) -> String {
        self.text
            .slice(range)
            .expect("the bytes of a node or a line lie inside the text, on character boundaries")
    }

    /// The column of `offset`, where a node or a text of this file starts, counted from 1 in
    /// characters. In `é: 1` the `1` is at column 4, though three characters before it are four bytes.
    pub fn column_of(&self, offset: usize) -> usize {
        let line = self.line_range(self.line_of(offset));
        self.slice(line.start..offset).chars().count() + 1
    }

    fn line_of(&self, offset: usize) -> usize {
        self.text
            .line_column(offset)
            .expect("a node starts inside its text, on a character boundary")
            .line
    }
}

/// An open file whose tree is the tree of its text: no typed edit waits. Only such a file gives
/// nodes, ids and steps, so nobody can read the new text with the ranges of the old.
///
/// It is made by [`OpenFile::settled_at`], [`SettledFile::of`], [`OpenFile::changed`] and
/// by [`SettledFile::starting_with`], and nothing changes it afterwards. All that an [`OpenFile`]
/// gives, its text and lines, it gives too. To be kept open it becomes one again. Only the one node of a
/// file typed broken is not to be kept: see [`FileInNodes`].
#[derive(Clone, Debug)]
pub struct SettledFile(OpenFile);

impl Deref for SettledFile {
    type Target = OpenFile;

    fn deref(&self) -> &OpenFile {
        &self.0
    }
}

impl From<SettledFile> for OpenFile {
    fn from(settled: SettledFile) -> OpenFile {
        settled.0
    }
}

impl SettledFile {
    /// `file`, which must be settled. Every settled file is made here. Panics if typed edits wait in
    /// it (ask `OpenFile::is_settled`), or if its tree is of another text.
    pub fn of(file: OpenFile) -> SettledFile {
        assert!(
            file.unsettled.is_none() && file.tree.version() == file.text.version(),
            "a settled file has the tree of its text"
        );
        SettledFile(file)
    }

    /// A file as it is when its nodes are not known from before: just made, just read from the disk,
    /// or given a name of another language. `tree` is the tree of `text`, and only ids
    /// read in it are good. `changes` are the renamed file's own, or none yet, going on from the
    /// path's last number.
    pub fn starting_with(text: Text, tree: Tree, disk: LastSeen, changes: Changes) -> SettledFile {
        SettledFile::of(OpenFile {
            steps: Steps::starting_at(&tree),
            text,
            tree,
            unsettled: None,
            disk,
            last_read: None,
            changes,
        })
    }

    /// The tree of the text.
    pub fn tree(&self) -> &Tree {
        &self.0.tree
    }

    /// This file with `disk` as what the workspace last saw on the disk. It stays settled.
    pub fn last_seen_as(&self, disk: LastSeen) -> SettledFile {
        SettledFile::of(self.0.last_seen_as(disk))
    }

    /// Where the node `held` names is now, for a change that overwrites or removes it: the node
    /// must be the one its author read, text and all (see `Steps::check`). A node whose text is
    /// another is refused as `NodeChanged`, with the node as it is now, and one that is gone or
    /// was followed by a guess with that reason.
    ///
    /// In §2, the third test, read as node 188 in version A, is node 234 of version B with the
    /// same hash: `Ok(234)`. The file's own node, read as 0 in version A, has changed.
    pub fn unchanged_node(&self, held: &HeldNode) -> Result<u32, Refusal> {
        match self.0.steps.check(held, self.tree()) {
            Checked::Same(position) => Ok(position),
            Checked::Changed(position) => Err(Refusal::NodeChanged {
                now: self.node_now(position),
            }),
            Checked::Refused(refusal) => Err(refusal),
        }
    }

    /// Where the node `held` names is now, whatever its text, for a read of it or a place beside it
    /// (see `Steps::followed_for_certain`).
    pub fn followed_for_certain(&self, held: &HeldNode) -> Result<u32, Refusal> {
        self.0.steps.followed_for_certain(held, self.tree())
    }

    /// The node at `position` as it is now: its id, text and lines. `now` in version A is
    /// position 106, on lines 35 to 37. Panics if there is no such node.
    pub fn node_now(&self, position: u32) -> NodeNow {
        NodeNow {
            id: self.tree().id(position),
            text: self.node_text(position),
            lines: self.lines(position),
        }
    }

    /// The node at `position` as one line of a list. `now` in version A is position 106, a
    /// `function_item` on lines 35 to 37, first line `fn now(&self) -> SystemTime {`. Panics if
    /// there is no such node.
    pub fn node_line(&self, position: u32) -> NodeLine {
        NodeLine {
            id: self.tree().id(position),
            kind: self.tree().kind(position).to_string(),
            lines: self.lines(position),
            first_line: first_line_of(&self.node_text(position)),
        }
    }

    /// The text of the node at `position`, exactly as the file holds it.
    pub fn node_text(&self, position: u32) -> String {
        let range = self.tree().nodes()[position as usize].range.clone();
        self.slice(range)
    }

    /// The lines of the first and last characters of the node at `position`, counted from 1. A
    /// node that ends with its line end is not counted on the next line, and an empty node is on
    /// the line it starts on. The last character is found by its start, as `€` is three bytes and
    /// its last byte is not a place in the text.
    pub fn lines(&self, position: u32) -> (usize, usize) {
        let start = self.tree().nodes()[position as usize].range.start;
        let node_text = self.node_text(position);
        let last_character = node_text.char_indices().last().map_or(0, |(at, _)| at);
        (self.line_of(start), self.line_of(start + last_character))
    }
}

/// The node's text up to its first `\n`, without the `\r` before it in a file with `\r\n` line
/// ends.
fn first_line_of(node_text: &str) -> String {
    let first = node_text.split('\n').next().unwrap_or_default();
    first.strip_suffix('\r').unwrap_or(first).to_string()
}

/// The kernel's map from the old tree to the new, or `None` when either parse is broken: the
/// nodes of a broken parse are guesses, so nothing is carried across it.
fn map_across(old: &Tree, new: &Tree, kept: &Kept) -> Option<Arc<Map>> {
    let both_clean = old.parse() == Parse::Clean && new.parse() == Parse::Clean;
    both_clean.then(|| {
        let map = carry(old, new, kept).expect("two clean trees carry across their kept bytes");
        Arc::new(map)
    })
}

/// The steps with this change after them. A broken version ends the chain: without a map, ids
/// from before it cannot be followed, so the steps start again at the new tree.
fn steps_after(steps: &Steps, map: Option<&Arc<Map>>, new: &Tree, by: Author) -> Steps {
    match map {
        Some(map) => steps.then(Step::new(Arc::clone(map), new, by)),
        None => Steps::starting_at(new),
    }
}
