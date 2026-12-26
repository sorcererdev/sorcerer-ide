//! The `type_in_blocks` command of the documents feature: applies what is typed in the blocks of a
//! document, all of it or nothing, as part of one undo.

use std::collections::{BTreeMap, BTreeSet};

use crate::documents::internals::domain::block::{BlockNumber, BlockState};
use crate::documents::internals::domain::block_change::BlockChange;
use crate::documents::internals::domain::block_text_edit::{BlockTextEdit, EditInFile};
use crate::documents::internals::domain::document::Document;
use crate::documents::internals::domain::document_name::DocumentName;
use crate::documents::internals::domain::followed::Followed;
use crate::documents::internals::domain::groups::{GroupNumber, InGroup};
use crate::documents::internals::domain::own_changes::{OwnChanges, WhoseText};
use crate::documents::internals::domain::refusal::DocumentsRefusal;
use crate::documents::main::Documents;
use crate::documents::queries::caught_up::caught_up;
use crate::workspace::commands::edit_text::{EditTextRequest, Edited, FileEdited, edit_text};
use crate::workspace::queries::file_text::file_text;
use crate::workspace::{Author, ChangeNumber, FilePath, Refusal};

/// What the caller asks `type_in_blocks` to do: make all of `edits` in the blocks of `document`, or
/// none of them. The edits in blocks of one file name one version of it, and do not overlap.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TypeInBlocksRequest {
    pub document: DocumentName,
    pub edits: Vec<BlockTextEdit>,
    pub group: InGroup,
    pub author: Author,
}

/// What was typed, and what that did to the blocks.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Typed {
    /// The group the edits are in. The next key of the same change names it.
    pub group: GroupNumber,
    /// Each block typed in, once, in the order the request first names them, with the number of the
    /// change this call made to its file. Two blocks of one file have the same number.
    pub made: Vec<(BlockNumber, ChangeNumber)>,
    /// Every change that this call took the blocks through, file by file and oldest first: those of
    /// other authors that were not followed yet, and then its own.
    ///
    /// A caller whose copy of a block is at another version than the first one's `old` has missed
    /// changes that another call followed. It is told of them, and of these again, when they are
    /// announced (see `follow_changes`).
    pub changes: Vec<BlockChange>,
}

/// The `type_in_blocks` command: applies what is typed in the blocks of a document, all of it or
/// nothing, as part of one undo.
///
/// 1. Find the group the edits go into: a new one, or the newest one made.
/// 2. Catch the blocks up with their files, so that each is where its text is now. A block that is
///    not there, or whose text is not known, is refused as `NoSuchBlock` or `BlockNotShown`.
/// 3. Work out where each edit is in its block's file, in the version it was measured in (see
///    `Block::in_the_file`), and make them all in one `edit_text`.
/// 4. Take every block of those files through the change. What was typed is in the block it was typed
///    in, also where two blocks touch.
/// 5. Put the change in the group, and forget the groups that were undone.
///
/// `(` at `51..51` in the block of `now` at version A is the byte 1,037 of the file. It gives version
/// B, and the block is one byte longer. An edit with no text and no bytes is a change too.
///
/// The documents' lock is held from start to end, so no other window's key comes between. An agent's
/// text put exactly at a block's end, which the caller had not seen, is outside the block, and a
/// text typed at that end lands after it, so it is outside too.
pub fn type_in_blocks(
    documents: &Documents,
    request: &TypeInBlocksRequest,
) -> Result<Typed, DocumentsRefusal> {
    documents.held.change(&request.document, |document| {
        typed_in(documents, document, request)
    })
}

/// The document with the edits typed in it, and the reply.
fn typed_in(
    documents: &Documents,
    document: &Document,
    request: &TypeInBlocksRequest,
) -> Result<(Document, Typed), DocumentsRefusal> {
    let group = document.groups().number_for(request.group)?;
    let ready = ready_to_be_typed_in(documents, document, &request.edits)?;
    let edits = ready.document.in_the_files(&request.edits)?;
    let edited = edit_the_files(documents, &edits, request.author)
        .map_err(|refusal| not_typed(documents, &ready.document, &request.edits, refusal))?;
    let own = edited
        .files
        .iter()
        .map(|file| own_change(file, &edits))
        .collect::<Vec<_>>();
    let followed = own.iter().try_fold(ready, |followed, own| {
        caught_up(documents, followed, own).map(|caught_up| caught_up.followed)
    })?;
    let typed = Typed {
        group,
        made: made_in_each_block(&edited, document, &request.edits),
        changes: followed.changes,
    };
    let document = followed
        .document
        .with_groups(|groups| groups.typed(group, followed.typed));
    Ok((document, typed))
}

/// The document with the files of the blocks typed in caught up with, where each of those blocks has a
/// text to type in. Whether the file can still be read is found out by the edit itself.
fn ready_to_be_typed_in(
    documents: &Documents,
    document: &Document,
    edits: &[BlockTextEdit],
) -> Result<Followed, DocumentsRefusal> {
    let start = Followed::starting_with(document.clone());
    blocks_by_file(document, edits)?
        .into_iter()
        .try_fold(start, |followed, (file, blocks)| {
            with_these_shown(documents, followed, file, &blocks)
        })
}

/// `followed` caught up with `file`, where each of `blocks`, at least one, is known to be.
fn with_these_shown(
    documents: &Documents,
    followed: Followed,
    file: FilePath,
    blocks: &[BlockNumber],
) -> Result<Followed, DocumentsRefusal> {
    let caught_up = caught_up(documents, followed, &OwnChanges::none(file))
        .map_err(|refusal| not_shown(blocks[0], refusal))?;
    let left_behind = blocks
        .iter()
        .find(|block| !caught_up.knows_where_it_is(**block));
    match left_behind {
        Some(block) => Err(DocumentsRefusal::BlockNotShown { block: *block }),
        None => Ok(caught_up.followed),
    }
}

/// The blocks that `edits` are in, by file.
fn blocks_by_file(
    document: &Document,
    edits: &[BlockTextEdit],
) -> Result<BTreeMap<FilePath, Vec<BlockNumber>>, DocumentsRefusal> {
    let mut by_file: BTreeMap<FilePath, Vec<BlockNumber>> = BTreeMap::new();
    for edit in edits {
        let file = document.block(edit.block)?.file();
        by_file.entry(file.clone()).or_default().push(edit.block);
    }
    Ok(by_file)
}

/// The refusal for `block`, whose file cannot be had. Only a workspace that is closed, as the core
/// stops, is said as it is.
fn not_shown(block: BlockNumber, refusal: Refusal) -> DocumentsRefusal {
    match refusal {
        Refusal::Closed => DocumentsRefusal::Workspace(refusal),
        _ => DocumentsRefusal::BlockNotShown { block },
    }
}

fn edit_the_files(
    documents: &Documents,
    edits: &[EditInFile],
    author: Author,
) -> Result<Edited, Refusal> {
    let request = EditTextRequest {
        edits: edits.iter().map(|edit| edit.edit.clone()).collect(),
        author,
    };
    edit_text(&documents.workspace, &request)
}

/// Why nothing was typed: `BlockNotShown` for the first of the blocks that is lost or cannot be read,
/// and otherwise the workspace's own `refusal`.
fn not_typed(
    documents: &Documents,
    document: &Document,
    edits: &[BlockTextEdit],
    refusal: Refusal,
) -> DocumentsRefusal {
    let not_there = |block: &BlockNumber| {
        let now = document.block(*block).and_then(|block| {
            let text = file_text(&documents.workspace, block.file());
            block.now(&text)
        });
        now.is_ok_and(|now| matches!(now.state, BlockState::Lost | BlockState::Unreadable { .. }))
    };
    let mut blocks = edits.iter().map(|edit| edit.block);
    match blocks.find(not_there) {
        Some(block) => DocumentsRefusal::BlockNotShown { block },
        None => DocumentsRefusal::Workspace(refusal),
    }
}

/// The change this call made to a file, with the block that each edit of it was typed in. `edits` are
/// those sent, of every file.
fn own_change(edited: &FileEdited, edits: &[EditInFile]) -> OwnChanges {
    let sent: Vec<BlockNumber> = edits
        .iter()
        .filter(|edit| edit.edit.file == edited.file)
        .map(|edit| edit.block)
        .collect();
    let blocks = edited.order.iter().map(|sent_as| sent[*sent_as]).collect();
    OwnChanges {
        file: edited.file.clone(),
        by_number: BTreeMap::from([(edited.number, WhoseText::TypedIn(blocks))]),
    }
}

fn made_in_each_block(
    edited: &Edited,
    document: &Document,
    edits: &[BlockTextEdit],
) -> Vec<(BlockNumber, ChangeNumber)> {
    let mut named = BTreeSet::new();
    let blocks = edits.iter().map(|edit| edit.block);
    blocks
        .filter(|block| named.insert(*block))
        .filter_map(|block| {
            let file = document.block(block).ok()?.file();
            let edited = edited.files.iter().find(|edited| edited.file == *file)?;
            Some((block, edited.number))
        })
        .collect()
}
