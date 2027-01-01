//! The `open_blocks` command of the notes feature: has the document of the notes ready, as a list of blocks.

use std::iter;

use crate::documents::commands::add_block::AddBlockRequest;
use crate::documents::commands::lay_out_blocks::{LaidOut, LayOutBlocksRequest, lay_out_blocks};
use crate::documents::commands::make_block::{MadeBy, MakeBlockRequest, make_block};
use crate::documents::commands::open_document::open_document;
use crate::documents::queries::every_block::{BlockListed, ShownOrAway, every_block};
use crate::documents::queries::had_a_block::had_a_block;
use crate::documents::{DocumentsRefusal, Place, Role, RoleKind};
use crate::notes::internals::domain::block_files::{
    BlockFile, folder_of_the_blocks, places_of_the_old_notes,
};
use crate::notes::internals::domain::list::NotesList;
use crate::notes::internals::domain::old_notes::blocks_of_old_notes;
use crate::notes::internals::domain::places::{ignore_file, notes_document, notes_file};
use crate::notes::internals::domain::refusal::NotesRefusal;
use crate::notes::main::Notes;
use crate::workspace::commands::create_file::{CreateFileRequest, create_file};
use crate::workspace::commands::rename_file::{RenameFileRequest, rename_file};
use crate::workspace::commands::save_file::{SaveFileRequest, save_file};
use crate::workspace::queries::file_text::file_text;
use crate::workspace::queries::folder::folder;
use crate::workspace::{Author, EntryIs, FilePath, Refusal};

/// The text of the `.gitignore` beside the notes: Git ignores all that is in the folder, this file too.
const ALL_OF_THE_FOLDER: &str = "*\n";

/// A plain note that is below nothing.
const A_NOTE: Role = Role {
    kind: RoleKind::Note,
    depth: 0,
};

/// The `open_blocks` command: the document `notes` shows the person's notes when this returns, one block for each, and at
/// least one. A window asks for it before it reads that document.
///
/// 1. Make the `.gitignore` of the folder where it is missing, so that no note is ever on the disk without it.
/// 2. Make blocks of `notes.md`, which an older core wrote, and keep that file as `notes-before-blocks.md`. They go above the
///    blocks that are there. The file gets its new name last. So a core that ended before that does it all again, and a text
///    can be there twice but is never missing.
/// 3. Take care of the files that no list names, such as that of a block that was taken out, where no undo can show it any
///    more. They go to `removed/`, and none is deleted. Where no list was kept, as in a folder without Git, they come back
///    as notes.
/// 4. Make an empty note where no block is shown.
///
/// It is no step of the history. Notes that are open already stay as they are.
pub fn open_blocks(notes: &Notes) -> Result<(), NotesRefusal> {
    let _alone = notes.one_at_a_time();
    open_them(notes)
}

/// The same for a command that has the lock.
fn open_them(notes: &Notes) -> Result<(), NotesRefusal> {
    made_where_missing(notes, ignore_file()?, ALL_OF_THE_FOLDER)?;
    let list = list_that_was_kept(notes)?;
    open_document(&notes.documents, &notes_document()?)?;
    make_blocks_of_old_notes(notes)?;
    match list {
        List::WasKept => set_aside_what_no_list_names(notes)?,
        List::IsNew => bring_back_what_no_list_names(notes)?,
    }
    make_a_note_where_there_is_none(notes)
}

/// Whether the person has notes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum AreThere {
    Yes,
    No,
}

/// Opens the notes of a person who has some, where no window has done that yet. It makes none, and has nothing to do for
/// those that are open.
pub(super) fn open_those_that_are_there(notes: &Notes) -> Result<AreThere, NotesRefusal> {
    let are_old = file_text(&notes.workspace, &notes_file()?).is_ok();
    let is_new = list_that_was_kept(notes)? == List::IsNew;
    if is_new && !are_old && files_that_no_list_names(notes)?.is_empty() {
        return Ok(AreThere::No);
    }
    if is_new || are_old {
        open_them(notes)?;
    }
    Ok(AreThere::Yes)
}

/// The list of the notes as it is now.
pub(super) fn list_now(notes: &Notes) -> Result<NotesList, NotesRefusal> {
    Ok(NotesList::of(blocks_listed(notes)?))
}

/// Makes the file of a new block with `text`, by `author`, and saves it at once. Its number is one above the highest that the
/// document has, or the next one where a file is there.
pub(super) fn make_file(
    notes: &Notes,
    text: &str,
    author: Author,
) -> Result<FilePath, NotesRefusal> {
    // The person may have deleted the folder since it was opened.
    made_where_missing(notes, ignore_file()?, ALL_OF_THE_FOLDER)?;
    let files = blocks_listed(notes)?;
    let numbers = files.iter().filter_map(|block| BlockFile::of(&block.file));
    let highest = numbers.max().unwrap_or(BlockFile::BEFORE_ALL);
    Ok(make_file_after(notes, highest, text, author)?.path()?)
}

fn make_file_after(
    notes: &Notes,
    last: BlockFile,
    text: &str,
    author: Author,
) -> Result<BlockFile, Refusal> {
    let free = iter::successors(Some(last.next()), |block| Some(block.next()));
    for block in free {
        if make(notes, block.path()?, text, author)? == Made::Now {
            return Ok(block);
        }
    }
    unreachable!("the numbers have no end")
}

fn blocks_listed(notes: &Notes) -> Result<Vec<BlockListed>, NotesRefusal> {
    Ok(every_block(&notes.documents, &notes_document()?)?)
}

/// Whether the store had a list of the notes, or this core had one already. A list with no block is one too: the person took
/// all of them out.
#[derive(Clone, Copy, PartialEq, Eq)]
enum List {
    WasKept,
    IsNew,
}

fn list_that_was_kept(notes: &Notes) -> Result<List, NotesRefusal> {
    match had_a_block(&notes.documents, &notes_document()?) {
        Ok(true) => Ok(List::WasKept),
        Ok(false) | Err(DocumentsRefusal::NoSuchDocument { .. }) => Ok(List::IsNew),
        Err(refusal) => Err(refusal.into()),
    }
}

fn make_blocks_of_old_notes(notes: &Notes) -> Result<(), NotesRefusal> {
    let file = notes_file()?;
    save(notes, &file, Author::Person).or_else(where_there_is_no_file)?;
    let old = match file_text(&notes.workspace, &file) {
        Ok(read) => read.text,
        Err(refusal) => return Ok(where_there_is_no_file(refusal)?),
    };
    let mut blocks = files_of_old_notes(notes, &old)?;
    blocks.extend(blocks_shown(notes)?);
    lay_out(notes, blocks)?;
    Ok(move_to_the_first_free(
        notes,
        &file,
        places_of_the_old_notes(),
    )?)
}

fn where_there_is_no_file(refusal: Refusal) -> Result<(), Refusal> {
    match refusal {
        Refusal::NoSuchFile { .. } => Ok(()),
        refusal => Err(refusal),
    }
}

/// A file for each block that the old notes become. Each one is on the disk before any list names it.
fn files_of_old_notes(notes: &Notes, old: &str) -> Result<Vec<LaidOut>, NotesRefusal> {
    let mut last = BlockFile::BEFORE_ALL;
    let mut files = Vec::new();
    for block in blocks_of_old_notes(old) {
        last = make_file_after(notes, last, &block.text, Author::Person)?;
        files.push(LaidOut {
            file: last.path()?,
            role: block.role,
        });
    }
    Ok(files)
}

/// The blocks that the document shows, but for that of the old notes.
fn blocks_shown(notes: &Notes) -> Result<Vec<LaidOut>, NotesRefusal> {
    let shown = blocks_listed(notes)?.into_iter().filter_map(|block| {
        let is_a_block = block.is == ShownOrAway::Shown && BlockFile::of(&block.file).is_some();
        let role = block.role.filter(|_| is_a_block)?;
        let file = block.file;
        Some(LaidOut { file, role })
    });
    Ok(shown.collect())
}

fn lay_out(notes: &Notes, blocks: Vec<LaidOut>) -> Result<(), NotesRefusal> {
    let document = notes_document()?;
    let request = LayOutBlocksRequest { document, blocks };
    Ok(lay_out_blocks(&notes.documents, &request)?)
}

/// One that cannot be moved stays where it is, and the next opening tries again.
fn set_aside_what_no_list_names(notes: &Notes) -> Result<(), NotesRefusal> {
    for block in files_that_no_list_names(notes)? {
        let file = block.path()?;
        // What was typed into it before it was taken out may be on no disk yet.
        drop(save(notes, &file, Author::Person));
        drop(move_to_the_first_free(
            notes,
            &file,
            block.places_when_removed(),
        ));
    }
    Ok(())
}

/// One that is no text stays where it is and is no block.
fn bring_back_what_no_list_names(notes: &Notes) -> Result<(), NotesRefusal> {
    if !blocks_shown(notes)?.is_empty() {
        // The old notes are blocks by now, and these files were made of them before.
        return set_aside_what_no_list_names(notes);
    }
    let mut blocks = Vec::new();
    for block in files_that_no_list_names(notes)? {
        let file = block.path()?;
        if file_text(&notes.workspace, &file).is_ok() {
            let role = A_NOTE;
            blocks.push(LaidOut { file, role });
        }
    }
    if blocks.is_empty() {
        return Ok(());
    }
    lay_out(notes, blocks)
}

/// From the lowest number to the highest, from the first 1,000 entries of the folder.
fn files_that_no_list_names(notes: &Notes) -> Result<Vec<BlockFile>, NotesRefusal> {
    // Notes that nobody opened have no list, so it names none.
    let listed = blocks_listed(notes).unwrap_or_default();
    let named = |block: &BlockFile| {
        let mut files = listed.iter().filter_map(|it| BlockFile::of(&it.file));
        files.any(|file| file == *block)
    };
    let Some(there) = folder(&notes.workspace, &folder_of_the_blocks()?)? else {
        return Ok(Vec::new());
    };
    let files = there
        .entries
        .iter()
        .filter(|entry| entry.is == EntryIs::File);
    let mut blocks: Vec<BlockFile> = files
        .filter_map(|entry| BlockFile::named(&entry.name))
        .filter(|block| !named(block))
        .collect();
    blocks.sort_unstable();
    Ok(blocks)
}

fn make_a_note_where_there_is_none(notes: &Notes) -> Result<(), NotesRefusal> {
    if !blocks_shown(notes)?.is_empty() {
        return Ok(());
    }
    let add = AddBlockRequest {
        document: notes_document()?,
        file: make_file(notes, "", Author::Person)?,
        node: None,
        at: None,
        place: Place::Bottom,
    };
    let request = MakeBlockRequest {
        add,
        role: A_NOTE,
        made_by: MadeBy::Itself,
    };
    make_block(&notes.documents, &request)?;
    Ok(())
}

/// Makes `file` with `text` and saves it, unless something is there.
fn made_where_missing(notes: &Notes, file: FilePath, text: &str) -> Result<(), Refusal> {
    make(notes, file, text, Author::Person).map(|_| ())
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Made {
    Now,
    /// Something is there, and stays as it is.
    WasThere,
}

fn make(notes: &Notes, file: FilePath, text: &str, author: Author) -> Result<Made, Refusal> {
    let request = CreateFileRequest {
        file: file.clone(),
        text: text.to_string(),
        author,
    };
    match create_file(&notes.workspace, &request) {
        Ok(_) => save(notes, &file, author).map(|()| Made::Now),
        Err(Refusal::AlreadyThere { .. }) => Ok(Made::WasThere),
        Err(refusal) => Err(refusal),
    }
}

pub(super) fn save(notes: &Notes, file: &FilePath, author: Author) -> Result<(), Refusal> {
    let file = Some(file.clone());
    save_file(&notes.workspace, &SaveFileRequest { file, author }).map(|_| ())
}

/// Gives `file` the first of the `places` where nothing is.
fn move_to_the_first_free(
    notes: &Notes,
    file: &FilePath,
    places: impl Iterator<Item = Result<FilePath, Refusal>>,
) -> Result<(), Refusal> {
    for to in places {
        let request = RenameFileRequest {
            file: file.clone(),
            to: to?,
            author: Author::Person,
        };
        match rename_file(&notes.workspace, &request) {
            Ok(_) => return Ok(()),
            Err(Refusal::AlreadyThere { .. }) => {}
            Err(refusal) => return Err(refusal),
        }
    }
    unreachable!("the places have no end")
}
