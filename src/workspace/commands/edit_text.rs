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
use crate::workspace::queries::file_now::look_at_the_disk;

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
    let edits_of_each_file = edits_of_each_file(&request.edits);
    workspace.change(|open| {
        let looked = look_at_each_file(workspace, open, edits_of_each_file);
        let typed = looked
            .now
            .and_then(|files| type_in_each_file(&files, request.author));
        Ok(match typed {
            Ok(typed) => outcome_of(&typed, looked.open, looked.taken_in),
            Err(refusal) => Outcome::refused(looked.open, looked.taken_in, refusal),
        })
    })
}

/// The edits of one file, in the order they were sent.
struct EditsOfAFile<'a> {
    path: &'a FilePath,
    edits: Vec<&'a TextEdit>,
}

/// The edits by file, in the order the files are first named.
fn edits_of_each_file(edits: &[TextEdit]) -> Vec<EditsOfAFile<'_>> {
    let mut each: Vec<EditsOfAFile<'_>> = Vec::new();
    for edit in edits {
        match each
            .iter_mut()
            .find(|of_a_file| *of_a_file.path == edit.file)
        {
            Some(of_a_file) => of_a_file.edits.push(edit),
            None => each.push(EditsOfAFile {
                path: &edit.file,
                edits: vec![edit],
            }),
        }
    }
    each
}

/// A file as it is now, and the edits to make in it.
struct FileToEdit<'a> {
    file: OpenFile,
    asked: EditsOfAFile<'a>,
}

/// What the looks at all the files found, and what they took in.
struct AllLooked<'a> {
    /// Every file as it is now, or why the first that cannot be had cannot.
    now: Result<Vec<FileToEdit<'a>>, Refusal>,
    open: OpenFiles,
    taken_in: Vec<Event>,
}

/// Looks at the files one after the other, up to the first that cannot be had.
fn look_at_each_file<'a>(
    workspace: &Workspace,
    open: &OpenFiles,
    edits_of_each_file: Vec<EditsOfAFile<'a>>,
) -> AllLooked<'a> {
    let mut open = open.clone();
    let mut taken_in = Vec::new();
    let now = edits_of_each_file
        .into_iter()
        .map(|asked| {
            let looked = look_at_the_disk(workspace, &open, asked.path);
            taken_in.extend(looked.events_taken_in());
            open = looked.open;
            looked.now.map(|now| FileToEdit {
                file: now.file,
                asked,
            })
        })
        .collect();
    AllLooked {
        now,
        open,
        taken_in,
    }
}

/// A file with its edits typed into it.
struct FileTyped<'a> {
    path: &'a FilePath,
    file: OpenFile,
    /// The one change the edits made.
    change: Arc<KeptChange>,
    /// The changes the edits were followed through, before their own.
    followed: Vec<Arc<KeptChange>>,
}

/// Every file with its edits typed into it, or why the first that is refused is.
fn type_in_each_file<'a>(
    files: &[FileToEdit<'a>],
    author: Author,
) -> Result<Vec<FileTyped<'a>>, Refusal> {
    files.iter().map(|file| type_in(file, author)).collect()
}

fn type_in<'a>(to_edit: &FileToEdit<'a>, author: Author) -> Result<FileTyped<'a>, Refusal> {
    let path = to_edit.asked.path;
    let landed = land(&to_edit.file, path, &to_edit.asked.edits)?;
    let typed = to_edit.file.typed(landed.change, author);
    Ok(FileTyped {
        path,
        file: typed.file,
        change: typed.change,
        followed: landed.since,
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
        }
    }
}
