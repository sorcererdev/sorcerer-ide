//! The `take_back` command of the workspace feature: takes typed edits back, each where its bytes
//! are now. Undo and redo are both this command.

use crate::workspace::internals::domain::author::{Author, Event};
use crate::workspace::internals::domain::changes::{ChangeMade, ChangeNumber, LastChanges};
use crate::workspace::internals::domain::file_path::FilePath;
use crate::workspace::internals::domain::open_files::OpenFiles;
use crate::workspace::internals::domain::outcome::Outcome;
use crate::workspace::internals::domain::refusal::Refusal;
use crate::workspace::internals::domain::taking_back::{EditTakenBack, TakingBack};
use crate::workspace::main::Workspace;
use crate::workspace::queries::files_asked::{FileAsked, files_asked};

/// One typed edit of a file, by the number of the change it made: what `edit_text` gave as
/// `FileEdited::number`, or `take_back` as `Reversal::by`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TypedEdit {
    pub file: FilePath,
    pub number: ChangeNumber,
}

/// What the caller asks `take_back` to do: take back all of `edits`, in any order, or none of them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TakeBackRequest {
    pub edits: Vec<TypedEdit>,
    /// Who takes them back, whoever typed them.
    pub author: Author,
}

/// What taking edits back did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TakenBack {
    /// One for each edit asked for, in the order they were taken back: the files in the order the
    /// request first names them, and the edits of a file newest first.
    pub made: Vec<Reversal>,
    /// The changes made, in the same order, each with its file. For a caller that says what it has
    /// seen, those of a file that it has not come before them (see `take_back_telling_since`).
    pub changes: Vec<(FilePath, ChangeMade)>,
    /// The changes taken in from the disk, if there were any, then one `FileChanged` for each of
    /// `made`.
    pub events: Vec<Event>,
}

/// An edit that was taken back, and the typed edit that did it. Taking `by` back is the redo.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Reversal {
    pub taken_back: TypedEdit,
    pub by: TypedEdit,
}

/// The `take_back` command: takes typed edits back, each where its bytes are now: all of them, or
/// none.
///
/// 1. Take each file as it is now, after a look at the disk. What a look took in is kept even when
///    the request is then refused. A file that is not there is refused as `NoSuchFile`, and one
///    that is not open keeps no edits.
/// 2. Take the edits of each file back, newest first, each in the file as the one before left it
///    (see `TakingBack::all_of`). An edit the file does not keep is refused as `EditNotKept`, and one
///    with another change in its way, or taken back already, as `ChangedSince`.
/// 3. Keep all the files, and tell of each change.
///
/// Each taking back is a typed edit of its own, with a number: it is not parsed, `settle` settles
/// it, and it can be taken back in its turn. With `(` and `)` typed into version A as 1 and 2,
/// taking both back makes changes 3 and 4 and gives version A, `5613ed51`, again; taking 3 and 4
/// back makes 5 and 6 and gives version C, `f7dc094e`.
pub fn take_back(workspace: &Workspace, request: &TakeBackRequest) -> Result<TakenBack, Refusal> {
    take_back_telling_since(workspace, request, &LastChanges::new())
}

/// `take_back` for a caller that follows the files and has seen their changes up to `seen`. For a file
/// named there, `TakenBack::changes` has those it has not seen too, before the ones made here, and one
/// that the look at the disk takes in is among them.
///
/// They are from the moment the edits were taken back, so the caller need not ask for them
/// afterwards, when the file may be gone.
pub fn take_back_telling_since(
    workspace: &Workspace,
    request: &TakeBackRequest,
    seen: &LastChanges,
) -> Result<TakenBack, Refusal> {
    workspace.change(|open| {
        let looked = files_asked(workspace, open, &request.edits, |edit| &edit.file);
        let taken_back = looked
            .now
            .and_then(|files| take_back_in_each_file(&files, seen, request.author));
        Ok(match taken_back {
            Ok(files) => outcome_of(&files, looked.open, looked.taken_in),
            Err(refusal) => Outcome::refused(looked.open, looked.taken_in, refusal),
        })
    })
}

/// A file with the edits asked of it taken back.
struct FileTakenBack<'a> {
    path: &'a FilePath,
    /// The changes before those made here that the caller says it has not seen.
    not_seen: Vec<ChangeMade>,
    after: TakingBack,
}

/// Every file with its edits taken back, or why the first that is refused is.
fn take_back_in_each_file<'a>(
    files: &[FileAsked<'a, TypedEdit>],
    seen: &LastChanges,
    author: Author,
) -> Result<Vec<FileTakenBack<'a>>, Refusal> {
    files
        .iter()
        .map(|file| take_back_in(file, seen, author))
        .collect()
}

fn take_back_in<'a>(
    file: &FileAsked<'a, TypedEdit>,
    seen: &LastChanges,
    author: Author,
) -> Result<FileTakenBack<'a>, Refusal> {
    let path = file.asked.path;
    let numbers: Vec<ChangeNumber> = file.asked.parts.iter().map(|edit| edit.number).collect();
    let after = TakingBack::all_of(&numbers, &file.file, path, author)?;
    Ok(FileTakenBack {
        path,
        not_seen: not_seen(file, seen),
        after,
    })
}

/// The changes the file keeps after the last one that `seen` has, or none for a file not named there.
fn not_seen(file: &FileAsked<'_, TypedEdit>, seen: &LastChanges) -> Vec<ChangeMade> {
    let last = seen.get(file.asked.path);
    let changes = last.map(|last| file.file.changes.after(*last));
    let changes = changes.into_iter().flatten();
    changes.map(|change| change.made.clone()).collect()
}

/// The open files with every file in its place, the events and the reply.
fn outcome_of(
    files: &[FileTakenBack<'_>],
    open: OpenFiles,
    taken_in: Vec<Event>,
) -> Outcome<TakenBack> {
    let open = files.iter().fold(open, |open, file| {
        open.with(file.path, file.after.file.clone())
    });
    let told = files.iter().flat_map(FileTakenBack::events);
    let events: Vec<Event> = taken_in.into_iter().chain(told).collect();
    let reply = TakenBack {
        made: files.iter().flat_map(FileTakenBack::reversals).collect(),
        changes: files.iter().flat_map(FileTakenBack::changes).collect(),
        events: events.clone(),
    };
    Outcome::done(open, events, reply)
}

impl FileTakenBack<'_> {
    fn events(&self) -> impl Iterator<Item = Event> + '_ {
        self.made().map(|change| change.event(self.path))
    }

    /// Those the caller has not seen, and those made.
    fn changes(&self) -> impl Iterator<Item = (FilePath, ChangeMade)> + '_ {
        let changes = self.not_seen.iter().chain(self.made());
        changes.map(|change| (self.path.clone(), change.clone()))
    }

    fn made(&self) -> impl Iterator<Item = &ChangeMade> {
        self.after.made.iter().map(|edit| &edit.by.made)
    }

    fn reversals(&self) -> impl Iterator<Item = Reversal> + '_ {
        self.after.made.iter().map(|edit| self.reversal(edit))
    }

    fn reversal(&self, edit: &EditTakenBack) -> Reversal {
        let typed = |number| TypedEdit {
            file: self.path.clone(),
            number,
        };
        Reversal {
            taken_back: typed(edit.number),
            by: typed(edit.by.made.number),
        }
    }
}
