//! The `edit_text` command of the workspace feature: applies typed edits exactly, each measured in
//! a version its author held, without a parse.

use std::sync::Arc;

use crate::kernel::hash::Version;
use crate::workspace::internals::domain::author::{Author, Event};
use crate::workspace::internals::domain::changes::{ChangeMade, ChangeNumber, KeptChange};
use crate::workspace::internals::domain::file_path::FilePath;
use crate::workspace::internals::domain::open_file::OpenFile;
use crate::workspace::internals::domain::open_files::OpenFiles;
use crate::workspace::internals::domain::outcome::Outcome;
use crate::workspace::internals::domain::refusal::Refusal;
use crate::workspace::internals::domain::text_edit::{TextEdit, land};
use crate::workspace::main::Workspace;
use crate::workspace::queries::files_asked::{FileAsked, files_asked};

/// What the caller asks `edit_text` to do: make all of `edits`, or none of them. The edits of one
/// file name one version of it and do not overlap.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EditTextRequest {
    pub edits: Vec<TextEdit>,
    pub author: Author,
}

/// What typed edits did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Edited {
    /// Each file edited, once, in the order the request first names them.
    pub files: Vec<FileEdited>,
    /// The changes taken in from the disk, if there were any, then one `FileChanged` for each file.
    pub events: Vec<Event>,
}

/// What typed edits did to one file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileEdited {
    pub file: FilePath,
    /// The number of the one change this call made to the file.
    pub number: ChangeNumber,
    /// The file's version now.
    pub version: Version,
    /// Every change after the version the edits were measured in, oldest first, this call's last.
    /// They bring the author from the text it had to the text there is now.
    pub since: Vec<ChangeMade>,
    /// Which of the edits asked of this file each edit of this call's change is, counted from 0 in
    /// the order they were sent. The change has them in the order of their places: for an edit at
    /// 20 sent before one at 10, it is `[1, 0]`.
    pub order: Vec<usize>,
}

/// The `edit_text` command: applies typed edits exactly, each measured in a version its author
/// held, without a parse.
///
/// 1. Take each file as it is now, after a look at the disk; the first edit opens it. What a look
///    took in is kept even when the edits are then refused.
/// 2. Find where the edits of each file land in its text now (see `land`), refusing them as
///    `TextChanged`, `NoSuchRange` or `EditsOverlap`.
/// 3. Make them one change to each file, with one number. The text need not parse: the file keeps
///    the tree it had.
/// 4. Keep all the files, and tell of each change.
///
/// `(` at `1037..1037` of version A gives version B, `769010e9`, of 1,047 bytes, which does not
/// parse, and `)` at `1038..1038` of B gives version C, `f7dc094e`. Had `)` been sent at
/// `1037..1037` of A instead, it would be followed through the first change and land after the `(`
/// all the same.
///
/// Only opening a file, or taking in a change from the disk, parses a text.
pub fn edit_text(workspace: &Workspace, request: &EditTextRequest) -> Result<Edited, Refusal> {
    workspace.change(|open| {
        let looked = files_asked(workspace, open, &request.edits, |edit| &edit.file);
        let typed = looked
            .now
            .and_then(|files| type_in_each_file(&files, request.author));
        Ok(match typed {
            Ok(typed) => outcome_of(&typed, looked.open, looked.taken_in),
            Err(refusal) => Outcome::refused(looked.open, looked.taken_in, refusal),
        })
    })
}

/// A file with its edits typed into it.
struct FileTyped<'a> {
    path: &'a FilePath,
    file: OpenFile,
    /// The one change the edits made.
    change: Arc<KeptChange>,
    /// The changes the edits were followed through, before their own.
    followed: Vec<Arc<KeptChange>>,
    /// Which edit sent each edit of `change` is.
    order: Vec<usize>,
}

/// Every file with its edits typed into it, or why the first that is refused is.
fn type_in_each_file<'a>(
    files: &[FileAsked<'a, TextEdit>],
    author: Author,
) -> Result<Vec<FileTyped<'a>>, Refusal> {
    files.iter().map(|file| type_in(file, author)).collect()
}

fn type_in<'a>(
    to_edit: &FileAsked<'a, TextEdit>,
    author: Author,
) -> Result<FileTyped<'a>, Refusal> {
    let path = to_edit.asked.path;
    let landed = land(&to_edit.file, path, &to_edit.asked.parts)?;
    let typed = to_edit.file.typed(landed.change, author);
    Ok(FileTyped {
        path,
        file: typed.file,
        change: typed.change,
        followed: landed.since,
        order: landed.order,
    })
}

/// The open files with every file typed into in its place, the events and the reply.
fn outcome_of(typed: &[FileTyped<'_>], open: OpenFiles, taken_in: Vec<Event>) -> Outcome<Edited> {
    let open = typed.iter().fold(open, |open, typed| {
        open.with(typed.path, typed.file.clone())
    });
    let changed = typed
        .iter()
        .map(|typed| typed.change.made.event(typed.path));
    let events: Vec<Event> = taken_in.into_iter().chain(changed).collect();
    let reply = Edited {
        files: typed.iter().map(FileTyped::edited).collect(),
        events: events.clone(),
    };
    Outcome::done(open, events, reply)
}

impl FileTyped<'_> {
    fn edited(&self) -> FileEdited {
        let since = self.followed.iter().chain([&self.change]);
        FileEdited {
            file: self.path.clone(),
            number: self.change.made.number,
            version: self.change.made.new,
            since: since.map(|change| change.made.clone()).collect(),
            order: self.order.clone(),
        }
    }
}
