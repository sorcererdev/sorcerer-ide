//! The `file_now` query of the workspace feature: a file as it is now, open or read from the
//! disk, for the feature's commands and other queries. It looks at the disk each time and does not
//! rest on the watcher of the folder, which only says when a look is worth while.

use crate::kernel::diff::diff;
use crate::kernel::kept::Kept;
use crate::kernel::text::Text;
use crate::kernel::tree::{Parse, Tree};
use crate::workspace::internals::domain::author::{Author, Event};
use crate::workspace::internals::domain::changes::{Changes, LastChange};
use crate::workspace::internals::domain::disk_stamp::{BytesFound, DiskStamp, LastRead};
use crate::workspace::internals::domain::file_in_nodes::FileInNodes;
use crate::workspace::internals::domain::file_path::{FilePath, Spelling};
use crate::workspace::internals::domain::last_seen::{Edits, LastSeen};
use crate::workspace::internals::domain::open_file::{ChangedFile, OpenFile, SettledFile};
use crate::workspace::internals::domain::open_files::OpenFiles;
use crate::workspace::internals::domain::refusal::Refusal;
use crate::workspace::internals::ports::files::Found;
use crate::workspace::main::Workspace;

/// A file as it is now: as held, or for whatever names a node a [`FileInNodes`] or a [`SettledFile`].
pub(in crate::workspace) struct FileNow<F = OpenFile> {
    /// The file.
    pub file: F,
    /// The change from the disk that the look took in, when the disk had moved under a file with
    /// nothing unsaved: a `FileChanged` by `Author::Disk`. A command gives it first among its
    /// events.
    pub taken_in: Option<Event>,
    /// How the disk stands to the file now.
    pub disk: DiskNow,
}

/// How the file on the disk stands to the version the workspace last saw there. `save_file`
/// writes only over a disk `AsLastSeen`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::workspace) enum DiskNow {
    /// The disk holds the version last seen, or was taken in, or holds exactly the text held; or
    /// the file is new and nothing is at its path yet.
    AsLastSeen,
    /// The disk holds other bytes under unsaved edits: another text, or bytes that are not UTF-8.
    /// Or the path of a new file is taken, by a file or a folder, or has come to mean another
    /// file, or lies beneath a file.
    Moved,
    /// The file is gone from the disk, under unsaved edits.
    Gone,
}

/// What is on the disk at a path.
pub(in crate::workspace) enum OnDisk {
    Nothing,
    Text(Text),
    NotText,
    Folder,
}

impl OnDisk {
    /// The text of the file at `path`, or why there is none: nothing is there, a folder is, or its bytes are not UTF-8.
    fn text_at(self, path: &FilePath) -> Result<Text, Refusal> {
        match self {
            OnDisk::Text(text) => Ok(text),
            OnDisk::NotText => Err(Refusal::NotUtf8 { file: path.clone() }),
            OnDisk::Folder => Err(Refusal::a_folder(path)),
            OnDisk::Nothing => Err(Refusal::NoSuchFile { file: path.clone() }),
        }
    }
}

/// What a look at a file found, and the open files with what it took in. A command keeps
/// `open`, even when it then refuses; a query takes only `now` and keeps nothing.
pub(in crate::workspace) struct Looked<F = OpenFile> {
    /// The file as it is now, or why it cannot be had.
    pub now: Result<FileNow<F>, Refusal>,
    /// The open files with the disk's change in the file, or with the file closed.
    pub open: OpenFiles,
    /// What to tell of when the look closed the file: it was held with nothing unsaved and
    /// is gone from the disk, or is no longer UTF-8 there. A `FileDeleted` or a `FileUnreadable` by
    /// `Author::Disk`, with the version of the text held;
    /// `now` is then the refusal `NoSuchFile`, that of the folder at its path, or `NotUtf8`.
    pub closed: Option<Event>,
    /// A `FileSettled` when the look recorded the nodes of typed text in the file it keeps in
    /// `open` (see `look_in_nodes`). A command that is done tells of its own change instead.
    pub settled: Option<Event>,
}

/// The file at `path` as it is now, for a query: [`look_at_the_disk`] without what it took in.
pub(in crate::workspace) fn file_now(
    workspace: &Workspace,
    open: &OpenFiles,
    path: &FilePath,
) -> Result<FileNow, Refusal> {
    look_at_the_disk(workspace, open, path).now
}

/// The file at `path` as it is now, after a look at the disk (§5.5).
///
/// A file that is not open is read from the disk and parsed. Reading it opens nothing, so the
/// answer is the same for the next command, which finds the same text and so the same ids. A
/// file that is not there is refused as `NoSuchFile`, one whose bytes are not UTF-8 as
/// `NotUtf8`, and one the disk cannot read with the disk's message.
///
/// When a file that was open went from the path, or its bytes there stopped being UTF-8, with nothing
/// unsaved, it is held as it was and closed to everyone (`OpenFile::is_closed_to_everyone`). A text found
/// there again is then taken in as the next change from that text, by the disk, with no edits when it
/// is the same, and the file is open again. While it is not text again, only another way of being closed
/// is news: bytes that are not UTF-8 where nothing was, or the other way round.
///
/// An open file is compared with the disk:
///
/// - the disk holds the version last seen: the file as held;
/// - the disk moved and nothing is unsaved: the disk's text is taken in as one change by the
///   disk, diffed over the whole file, so every node carried across it is a guess;
/// - the disk holds exactly the text held, as when another tool saved the same bytes: that is the
///   disk version now, so nothing is unsaved (`disk_holds_what_is_held`);
/// - the disk moved under unsaved edits: the file as held, edits and all;
/// - the disk holds bytes that are not UTF-8 under unsaved edits: the same, a move
///   (`held_file_beside`); with nothing unsaved it is closed, and refused as `NotUtf8`, with a
///   `FileUnreadable` by the disk to be told of (`closed`);
/// - the file is gone and nothing is unsaved: it is closed, and refused as `NoSuchFile`, with its
///   deletion by the disk to be told of (`closed`). With a folder at its path it is gone too, and the
///   refusal names the folder;
/// - the file is gone under unsaved edits: the file as held, now last seen as `Gone(Unsaved)`;
/// - the file is new, made here and never saved, and nothing is at its path: the file as held.
///   Anything else at the path is a move, as under any unsaved edits.
///
/// So version A opened and left alone, then rewritten on the disk as version D (`at` renamed),
/// is D, one guessed step after A: an id of `now` read in A must be read again.
///
/// Before all of that, a path that is not the file's own spelling is refused (see
/// [`refuse_another_spelling`]), open or not: so a link swapped in under an open file is found
/// too, before a save writes through it. Only for a new file is another spelling a move and not a
/// refusal: with `src/new.rs` and `src/New.rs` both made here, on a disk that ignores case, saving
/// the first makes the second another name for it. The second is then a file whose path is taken,
/// so `unsaved_files` still answers and lists it, and it can be discarded. The same holds for a
/// new `src/x/new.rs` once `src/x` is a file. Only a disk that cannot answer refuses the look.
pub(in crate::workspace) fn look_at_the_disk(
    workspace: &Workspace,
    open: &OpenFiles,
    path: &FilePath,
) -> Looked {
    look(workspace, open, path, held_file_now)
}

/// [`look_at_the_disk`] for a typed key or an undo: it does not read the file again when nothing
/// changed there.
///
/// The spelling is checked as in every look. Then an open file is asked for its stamp only. When that
/// is the one it had just before the last read, the disk holds the bytes that read found, and the
/// answer comes from the same rows as after a read: ten keys typed into version A read it once. The
/// file is read as in every look when it is not open, when no stamp is remembered or none can be had,
/// and when the disk's text is to be taken in.
///
/// What a stamp cannot tell (see `DiskStamp`) is found by the next look that reads the file, and a save
/// is one.
pub(in crate::workspace) fn look_at_the_disk_for_a_key(
    workspace: &Workspace,
    open: &OpenFiles,
    path: &FilePath,
) -> Looked {
    look(workspace, open, path, held_file_for_a_key)
}

/// A look at the disk that finds how it stands to an open file with `held_file`.
fn look(
    workspace: &Workspace,
    open: &OpenFiles,
    path: &FilePath,
    held_file: impl FnOnce(&Workspace, &OpenFiles, &FilePath, &OpenFile) -> Looked,
) -> Looked {
    let spelling = match spelling_on_the_disk(workspace, path) {
        Ok(spelling) => spelling,
        Err(refusal) => return Looked::refused(open.clone(), refusal),
    };
    let held = open.held(path);
    if let Err(refusal) = path.check_spelling(spelling) {
        return match held {
            Some(held) if held.not_there_yet() => Looked::moved(open, held, DiskNow::Moved),
            _ => Looked::refused(open.clone(), refusal),
        };
    }
    match held {
        Some(held) => held_file(workspace, open, path, held),
        None => file_not_held_now(workspace, open, path),
    }
}

/// The rows for a file that is not held.
fn file_not_held_now(workspace: &Workspace, open: &OpenFiles, path: &FilePath) -> Looked {
    let (on_disk, last_read) = match read_after_its_stamp(workspace, path) {
        Ok(read) => read,
        Err(refusal) => return Looked::refused(open.clone(), refusal),
    };
    let looked = match on_disk.text_at(path) {
        Ok(text) => {
            let file = file_first_read(workspace, path, text, open.last_change(path));
            Looked::kept(open.clone(), file, DiskNow::AsLastSeen)
        }
        Err(refusal) => Looked::refused(open.clone(), refusal),
    };
    looked.remembering(path, last_read)
}

/// The text of a file that is not open, for a query that may do with no tree: nothing is parsed. It is refused as in
/// every look, also where another spelling of the path is the file's own.
pub(in crate::workspace) fn text_of_a_file_not_open(
    workspace: &Workspace,
    path: &FilePath,
) -> Result<Text, Refusal> {
    refuse_another_spelling(workspace, path)?;
    text_on_the_disk(workspace, path)?.text_at(path)
}

/// The file at `path` with the `text` the disk holds, of which nothing is held here. `last` is the
/// last change to its path, from a file that was renamed to it.
pub(in crate::workspace) fn file_first_read(
    workspace: &Workspace,
    path: &FilePath,
    text: Text,
    last: LastChange,
) -> OpenFile {
    let tree = tree_of(workspace, path, &text);
    let disk = LastSeen::Version(text.version());
    SettledFile::starting_with(text, tree, disk, Changes::going_on_from(last)).into()
}

/// The rows of §5.5 for a file that is open.
fn held_file_now(
    workspace: &Workspace,
    open: &OpenFiles,
    path: &FilePath,
    held: &OpenFile,
) -> Looked {
    let (on_disk, last_read) = match read_after_its_stamp(workspace, path) {
        Ok(read) => read,
        Err(refusal) => return Looked::refused(open.clone(), refusal),
    };
    let looked = match on_disk {
        OnDisk::Text(text) => {
            let found = BytesFound::Text(text.version());
            held_file_beside(open, path, held, found).unwrap_or_else(|| {
                let changed = file_taking_in(workspace, path, held, &text, Author::Disk);
                Looked::taken_in(open, path, changed)
            })
        }
        OnDisk::NotText => held_file_beside(open, path, held, BytesFound::NotText)
            .unwrap_or_else(|| no_longer_text(open, path, held)),
        OnDisk::Folder if held.not_there_yet() => Looked::moved(open, held, DiskNow::Moved),
        OnDisk::Folder if held.unsaved() => Looked::refused(open.clone(), Refusal::a_folder(path)),
        OnDisk::Folder => gone(open, path, held, Refusal::a_folder(path)),
        OnDisk::Nothing if held.not_there_yet() => Looked::as_held(open, held),
        OnDisk::Nothing if held.unsaved() => {
            let file = held.last_seen_as(LastSeen::Gone(Edits::Unsaved));
            Looked::kept(open.with(path, file.clone()), file, DiskNow::Gone)
        }
        OnDisk::Nothing => {
            let refusal = Refusal::NoSuchFile { file: path.clone() };
            gone(open, path, held, refusal)
        }
    };
    looked.remembering(path, last_read)
}

/// The same rows for a key, without a read of the file when its stamp is the one it had before the last
/// read and the rows ask for no more than what that read found.
fn held_file_for_a_key(
    workspace: &Workspace,
    open: &OpenFiles,
    path: &FilePath,
    held: &OpenFile,
) -> Looked {
    held.last_read()
        .filter(|last| stamp_on_the_disk(workspace, path) == Some(last.stamp))
        .and_then(|last| {
            let looked = held_file_beside(open, path, held, last.found)?;
            Some(looked.remembering(path, Some(last)))
        })
        .unwrap_or_else(|| held_file_now(workspace, open, path, held))
}

/// The rows for a file that is open with a file on the disk, as far as they can be told from which bytes
/// were `found` there. `None` when nothing is unsaved and the disk holds other bytes: then the text
/// itself is needed, to be taken in, or the file is closed. `None` too for a file closed to everyone,
/// whatever was found: the very text held is news there, as the file is open again.
///
/// Bytes that are not UTF-8 under unsaved edits are a move, like any other change of the disk: the
/// edits are kept and a save is refused.
fn held_file_beside(
    open: &OpenFiles,
    path: &FilePath,
    held: &OpenFile,
    found: BytesFound,
) -> Option<Looked> {
    match found {
        _ if held.is_closed_to_everyone() => None,
        BytesFound::Text(version) if LastSeen::Version(version) == held.disk => {
            Some(Looked::as_held(open, held))
        }
        BytesFound::Text(version) if version == held.text().version() => {
            Some(disk_holds_what_is_held(open, path, held))
        }
        _ if held.unsaved() => Some(Looked::moved(open, held, DiskNow::Moved)),
        _ => None,
    }
}

/// The file is not at its path any more, with nothing unsaved: it is closed to everyone, and the look is
/// refused with `refusal`, which says what is there instead: nothing, or a folder.
fn gone(open: &OpenFiles, path: &FilePath, held: &OpenFile, refusal: Refusal) -> Looked {
    let seen = LastSeen::Gone(Edits::AllSaved);
    let told = deleted_by_the_disk(path, held);
    closed(open, path, held, seen, told, refusal)
}

/// The bytes at the file's path are not UTF-8, with nothing unsaved: it is closed to everyone, and the
/// look is refused as `NotUtf8`.
fn no_longer_text(open: &OpenFiles, path: &FilePath, held: &OpenFile) -> Looked {
    let told = Event::FileUnreadable {
        file: path.clone(),
        version: held.text().version(),
        author: Author::Disk,
    };
    let refusal = Refusal::NotUtf8 { file: path.clone() };
    closed(open, path, held, LastSeen::NotText, told, refusal)
}

/// `held` closed to everyone, last seen as `seen`, with the event that is `told` of it. When it was seen
/// so before, that was told already, and nothing is new.
fn closed(
    open: &OpenFiles,
    path: &FilePath,
    held: &OpenFile,
    seen: LastSeen,
    told: Event,
    refusal: Refusal,
) -> Looked {
    if held.disk == seen {
        return Looked::refused(open.clone(), refusal);
    }
    Looked {
        closed: Some(told),
        ..Looked::refused(open.with(path, held.last_seen_as(seen)), refusal)
    }
}

/// The disk holds exactly the text held, though it was not the version last seen: another tool
/// saved the same bytes. The disk's version is then the held one, so the file is no longer
/// unsaved and nothing is refused.
fn disk_holds_what_is_held(open: &OpenFiles, path: &FilePath, held: &OpenFile) -> Looked {
    let file = held.last_seen_as(LastSeen::Version(held.text().version()));
    Looked::kept(open.with(path, file.clone()), file, DiskNow::AsLastSeen)
}

/// `held` changed to the disk's text, as one step by `by`: the disk, or the author who drops the
/// unsaved edits for what the disk holds. The diff runs over the whole file, since nobody
/// saw which bytes went where. The disk's version is the one last seen now. For a file made where one
/// went, `disk_text` is the text it is made with, and `create_file` says itself what was last seen.
///
/// Typed edits are settled first, so the step is `by`'s alone. When their text does not parse, the
/// steps start again at the disk's text.
pub(in crate::workspace) fn file_taking_in(
    workspace: &Workspace,
    path: &FilePath,
    held: &OpenFile,
    disk_text: &Text,
    by: Author,
) -> ChangedFile {
    // Edits that cannot be settled are left as they are, and end the chain of steps.
    let held = match in_nodes(workspace, path, held.clone()) {
        FileInNodes::Settled(file) => file.into(),
        FileInNodes::TypedBroken { .. } => held.clone(),
    };
    let change = diff(held.text(), disk_text);
    let applied =
        Kept::of_change(held.text(), &change).expect("a diff of the text applies to the text");
    let tree = tree_of(workspace, path, &applied.text);
    let changed = held.changed(change, applied, tree, by);
    let disk = LastSeen::Version(changed.file.text().version());
    ChangedFile {
        file: changed.file.last_seen_as(disk),
        ..changed
    }
}

/// The event of a file found gone from the disk and closed: a `FileDeleted` by the disk, with the
/// version of the text `held`.
pub(in crate::workspace) fn deleted_by_the_disk(path: &FilePath, held: &OpenFile) -> Event {
    Event::FileDeleted {
        file: path.clone(),
        version: held.text().version(),
        text: held.text().clone(),
        author: Author::Disk,
    }
}

impl<F> Looked<F> {
    /// What the look took in from the disk, to be announced: the deletion of the file it closed, or
    /// the change in the file, or nothing. A command announces it before its own event, and also
    /// when it is then refused, since it keeps `open` either way. Last comes `settled`, the nodes it
    /// recorded of typed text.
    pub fn events_taken_in(&self) -> Vec<Event> {
        let changed = self.now.as_ref().ok().and_then(|now| now.taken_in.clone());
        let closed = self.closed.clone().into_iter();
        closed.chain(changed).chain(self.settled.clone()).collect()
    }
}

impl Looked {
    /// This look with `last_read`, what it read of the file at `path`, remembered in the file it gives,
    /// and in the open file that a command keeps. That is no change of the file: it has no number and
    /// nobody is told. A look that is refused remembers nothing, and what was remembered before stays: it
    /// goes with a stamp the file no longer has, or is as true as it was.
    fn remembering(self, path: &FilePath, last_read: Option<LastRead>) -> Looked {
        match self.now {
            Ok(now) if now.file.last_read() != last_read => {
                let file = now.file.with_last_read(last_read);
                let is_open = self.open.get(path).is_some();
                Looked {
                    open: if is_open {
                        self.open.with(path, file.clone())
                    } else {
                        self.open
                    },
                    now: Ok(FileNow { file, ..now }),
                    closed: self.closed,
                    settled: self.settled,
                }
            }
            now => Looked { now, ..self },
        }
    }

    fn as_held(open: &OpenFiles, held: &OpenFile) -> Looked {
        Looked::kept(open.clone(), held.clone(), DiskNow::AsLastSeen)
    }

    fn moved(open: &OpenFiles, held: &OpenFile, disk: DiskNow) -> Looked {
        Looked::kept(open.clone(), held.clone(), disk)
    }

    fn kept(open: OpenFiles, file: OpenFile, disk: DiskNow) -> Looked {
        let now = FileNow {
            file,
            taken_in: None,
            disk,
        };
        Looked {
            now: Ok(now),
            open,
            closed: None,
            settled: None,
        }
    }

    fn taken_in(open: &OpenFiles, path: &FilePath, changed: ChangedFile) -> Looked {
        let open = open.with(path, changed.file.clone());
        let now = FileNow {
            file: changed.file.into(),
            taken_in: Some(changed.change.made.event(path)),
            disk: DiskNow::AsLastSeen,
        };
        Looked {
            now: Ok(now),
            open,
            closed: None,
            settled: None,
        }
    }

    fn refused(open: OpenFiles, refusal: Refusal) -> Looked {
        Looked {
            now: Err(refusal),
            open,
            closed: None,
            settled: None,
        }
    }
}

/// Goes on only when a look at `path` found no file, so that one can be put there: `Ok` for a path
/// that is free, `AlreadyThere` for a file on the disk (as text or not) or only open here. A look
/// refused for another reason, such as a path through a link, is refused for that reason.
pub(in crate::workspace) fn refuse_a_file_already_there(
    looked: Result<FileNow, Refusal>,
    path: &FilePath,
) -> Result<(), Refusal> {
    match looked {
        Err(Refusal::NoSuchFile { .. }) => Ok(()),
        Ok(_) | Err(Refusal::NotUtf8 { .. }) => Err(Refusal::AlreadyThere { file: path.clone() }),
        Err(refusal) => Err(refusal),
    }
}

/// Refuses `path` when the disk spells the file another way, so that one file on the disk is only
/// ever one open file: on a disk that ignores case, `src/A.rs` is refused with `src/a.rs`, and a
/// link `src/b.rs` to `a.rs` is refused with `src/a.rs` too. A link out of the root or into
/// `.git` is refused as that path typed would be. Nothing at the path is not refused here.
pub(in crate::workspace) fn refuse_another_spelling(
    workspace: &Workspace,
    path: &FilePath,
) -> Result<(), Refusal> {
    path.check_spelling(spelling_on_the_disk(workspace, path)?)
}

/// How the disk spells `path`; a disk that cannot say is refused with its message.
fn spelling_on_the_disk(workspace: &Workspace, path: &FilePath) -> Result<Spelling, Refusal> {
    workspace
        .files
        .spelling(path)
        .map_err(|message| Refusal::Disk {
            file: path.clone(),
            message,
        })
}

/// What the disk holds at `path`; a read the disk cannot do is refused with the disk's message.
pub(in crate::workspace) fn text_on_the_disk(
    workspace: &Workspace,
    path: &FilePath,
) -> Result<OnDisk, Refusal> {
    let found = workspace
        .files
        .read(path)
        .map_err(|message| Refusal::Disk {
            file: path.clone(),
            message,
        })?;
    Ok(match found {
        Found::Nothing => OnDisk::Nothing,
        Found::Folder => OnDisk::Folder,
        Found::File(bytes) => match String::from_utf8(bytes) {
            Ok(text) => OnDisk::Text(Text::new(&text)),
            Err(_) => OnDisk::NotText,
        },
    })
}

/// What the disk holds at `path`, and what to remember of it: `None` when there is no file, or the disk
/// gives no stamp. The stamp is taken before the read, so that a write between the two shows at the next
/// look: the file then has another stamp than the one remembered.
fn read_after_its_stamp(
    workspace: &Workspace,
    path: &FilePath,
) -> Result<(OnDisk, Option<LastRead>), Refusal> {
    let stamp = stamp_on_the_disk(workspace, path);
    let on_disk = text_on_the_disk(workspace, path)?;
    let found = match &on_disk {
        OnDisk::Text(text) => Some(BytesFound::Text(text.version())),
        OnDisk::NotText => Some(BytesFound::NotText),
        OnDisk::Nothing | OnDisk::Folder => None,
    };
    let last_read = stamp
        .zip(found)
        .map(|(stamp, found)| LastRead { stamp, found });
    Ok((on_disk, last_read))
}

/// The stamp of the file at `path`, or `None` when no file is there or the disk cannot say. That is no
/// refusal: the file is then read, and the read says what is wrong.
fn stamp_on_the_disk(workspace: &Workspace, path: &FilePath) -> Option<DiskStamp> {
    workspace.files.stamp(path).ok().flatten()
}

/// `held`, the file at `path`, with the tree of its text, for whatever needs its nodes.
/// Every query and every command but `settle` itself, which records what it parsed, settles
/// typed edits here (see `OpenFile::settled_at`), or learns here that they broke a text that parsed
/// before them: it then gets the file as one node, with who typed last, and the edits wait on in the
/// open file. One that did not parse before them stays one node. With nothing to settle, nothing is
/// parsed.
///
/// With `(` typed into version A it is one node, lines 1 to 38. With `)` typed too it is version C,
/// one step after A, with 118 nodes.
pub(in crate::workspace) fn in_nodes(
    workspace: &Workspace,
    path: &FilePath,
    held: OpenFile,
) -> FileInNodes {
    if held.is_settled() {
        return FileInNodes::Settled(SettledFile::of(held));
    }
    held.settled_at(tree_of(workspace, path, held.text()))
}

/// The tree of `text`, the text of the file at `path`, as the workspace names its nodes. A text
/// that did not parse has one nameable node, the file: the nodes inside a broken parse are the
/// parser's guesses, so none is given an id.
pub(in crate::workspace) fn tree_of(workspace: &Workspace, path: &FilePath, text: &Text) -> Tree {
    let parsed = workspace.parser.parse(path, text);
    let spans: Vec<(&str, _)> = match parsed.parse {
        Parse::Clean => parsed
            .spans
            .iter()
            .map(|(kind, range)| (kind.as_str(), range.clone()))
            .collect(),
        Parse::Broken => Vec::new(),
    };
    Tree::build(text, &spans, parsed.parse)
        .expect("a parser gives spans that nest inside the text; any other is a parser bug")
}
