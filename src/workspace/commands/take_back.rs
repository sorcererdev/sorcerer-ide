//! The `take_back` command of the workspace feature: takes typed edits back, each where its bytes
//! are now. Undo and redo are both this command.

use std::cmp::Reverse;

use crate::workspace::internals::domain::author::{Author, Event};
use crate::workspace::internals::domain::changes::{ChangeMade, ChangeNumber};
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
    /// The changes made, in the same order, each with its file.
    pub changes: Vec<(FilePath, ChangeMade)>,
    /// The changes taken in from the disk, if there were any, then one `FileChanged` for each of
    /// `changes`.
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
///    (see `TakingBack::and`). An edit the file does not keep is refused as `EditNotKept`, and one
///    with another change in its way, or taken back already, as `ChangedSince`.
/// 3. Keep all the files, and tell of each change.
///
/// Each taking back is a typed edit of its own, with a number: it is not parsed, `settle` settles
/// it, and it can be taken back in its turn. With `(` and `)` typed into version A as 1 and 2,
/// taking both back makes changes 3 and 4 and gives version A, `5613ed51`, again; taking 3 and 4
/// back makes 5 and 6 and gives version C, `f7dc094e`.
pub fn take_back(workspace: &Workspace, request: &TakeBackRequest) -> Result<TakenBack, Refusal> {
    workspace.change(|open| {
        let looked = files_asked(workspace, open, &request.edits, |edit| &edit.file);
        let taken_back = looked
            .now
            .and_then(|files| take_back_in_each_file(&files, request.author));
        Ok(match taken_back {
            Ok(files) => outcome_of(&files, looked.open, looked.taken_in),
            Err(refusal) => Outcome::refused(looked.open, looked.taken_in, refusal),
        })
    })
}

/// A file with the edits asked of it taken back.
struct FileTakenBack<'a> {
    path: &'a FilePath,
    after: TakingBack,
}

/// Every file with its edits taken back, or why the first that is refused is.
fn take_back_in_each_file<'a>(
    files: &[FileAsked<'a, TypedEdit>],
    author: Author,
) -> Result<Vec<FileTakenBack<'a>>, Refusal> {
    files
        .iter()
        .map(|file| take_back_in(file, author))
        .collect()
}

fn take_back_in<'a>(
    file: &FileAsked<'a, TypedEdit>,
    author: Author,
) -> Result<FileTakenBack<'a>, Refusal> {
    let path = file.asked.path;
    let after = newest_first(&file.asked.parts)
        .into_iter()
        .try_fold(TakingBack::starting_with(&file.file), |so_far, number| {
            so_far.and(number, path, author)
        })?;
    Ok(FileTakenBack { path, after })
}

/// The numbers of the edits, the highest first. One named twice is there twice, and is refused when
/// its second turn comes.
fn newest_first(edits: &[&TypedEdit]) -> Vec<ChangeNumber> {
    let mut numbers: Vec<ChangeNumber> = edits.iter().map(|edit| edit.number).collect();
    numbers.sort_by_key(|number| Reverse(*number));
    numbers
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
    let changes: Vec<(FilePath, ChangeMade)> =
        files.iter().flat_map(FileTakenBack::changes).collect();
    let told = changes.iter().map(|(file, change)| change.event(file));
    let events: Vec<Event> = taken_in.into_iter().chain(told).collect();
    let reply = TakenBack {
        made: files.iter().flat_map(FileTakenBack::reversals).collect(),
        changes,
        events: events.clone(),
    };
    Outcome::done(open, events, reply)
}

impl FileTakenBack<'_> {
    fn changes(&self) -> impl Iterator<Item = (FilePath, ChangeMade)> + '_ {
        let made = self.after.made.iter();
        made.map(|edit| (self.path.clone(), edit.by.made.clone()))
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
