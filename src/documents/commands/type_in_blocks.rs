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
use crate::documents::internals::domain::held_documents::{Changed, Refused};
use crate::documents::internals::domain::own_changes::{OwnChanges, WhoseText};
use crate::documents::internals::domain::refusal::DocumentsRefusal;
use crate::documents::main::Documents;
use crate::documents::queries::caught_up::caught_up;
use crate::workspace::commands::edit_text::{
    EditTextRequest, Edited, FileEdited, edit_text_unless_changed,
};
use crate::workspace::queries::changes_after::{ChangesAfterRequest, changes_after};
use crate::workspace::queries::file_text::file_text;
use crate::workspace::{Author, ChangeNumber, FilePath, LastChanges, Refusal};

/// What the caller asks `type_in_blocks` to do: make all of `edits` in the blocks of `document`, or
/// none of them. The edits in blocks of one file name one version of it, and one time of that version,
/// and do not overlap.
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
    /// For every block of each file typed in, each change after the version the request named, whoever
    /// made it, file by file and oldest first. This call's own has the number in `made`.
    ///
    /// They bring a caller from the texts it had to those there are now, also through changes that
    /// were followed or told before. They start right after the last change that the request names, also
    /// when the file had the named version more than once, and no number is missing before the first.
    /// A caller skips a number it has had, as `follow_changes` may have told it of one of them
    /// meanwhile. A change after a finding that the caller has not heard of has another `finding`
    /// than its block, and the caller reads the document again.
    pub changes: Vec<BlockChange>,
}

/// The `type_in_blocks` command: applies what is typed in the blocks of a document, all of it or
/// nothing, as part of one undo.
///
/// 1. Find the group the edits go into: a new one, or the newest one made.
/// 2. Catch the blocks up with their files, so that each is where its text is now. A block that is
///    not there, or whose text is not known, is refused as `NoSuchBlock` or `BlockNotShown`.
/// 3. Work out where each edit is in its block's text now, and so in the file (see
///    `Document::in_the_files`), and make them all in one request to the workspace. Had a file one more
///    change meanwhile, go back to 2.
/// 4. Take every block of those files through the change.
/// 5. Put the change in the group, and forget the groups that were undone.
///
/// What is typed in a block is in that block afterwards, also where two blocks touch, and wherever
/// others put text in the meantime. An agent's line put exactly at the block's end is outside the
/// block, and a key typed at that end lands before it. An edit measured before a finding lands at the
/// bytes it named, in the block that holds them now. A text put over bytes that are in two blocks now
/// goes in the upper one, and the lower one only loses its part: that is one change and one undo.
///
/// `(` at `51..51` in the block of `now` at version A is the byte 1,037 of the file. It gives version
/// B, and the block is one byte longer. An edit with no text and no bytes is a change too.
///
/// Once the edits are made in the files nothing is refused, whatever another author does then. The
/// documents' lock is held from start to end, so no other window's key comes between. A request with
/// no edits types nothing and leaves the groups as they are: the number it gives for a new group goes
/// to the next one made.
pub fn type_in_blocks(
    documents: &Documents,
    request: &TypeInBlocksRequest,
) -> Result<Typed, DocumentsRefusal> {
    let make = |document: &Document| {
        made_where_the_blocks_are(documents, document, request).map_err(|refusal| Refused {
            document: Box::new(document.clone()),
            refusal,
        })
    };
    documents
        .held
        .change_with_files(&request.document, make, typed)
}

/// The document with the edits typed in it, and the reply.
fn typed(made: Made) -> Changed<Typed> {
    let group = made.group;
    let made_in_each_block = made_in_each_block(&made);
    let followed = made.followed();
    let document = followed
        .document
        .with_groups(|groups| groups.typed(group, followed.typed));
    Changed {
        document,
        tells: Vec::new(),
        outcome: Typed {
            group,
            made: made_in_each_block,
            changes: followed.changes,
        },
    }
}

/// A document caught up with the files that are typed in.
struct Ready {
    document: Document,
    /// The last change to each of those files that its blocks went through.
    last_changes: LastChanges,
}

/// The edits once they are made in the files, and in the document not yet.
struct Made {
    group: GroupNumber,
    /// The edits as the request has them.
    asked: Vec<BlockTextEdit>,
    /// The document just before them.
    before: Document,
    edits: Vec<EditInFile>,
    edited: Edited,
}

/// Makes the edits in the files, each where its block is. An agent may change a file after the blocks
/// were caught up with it, and only the workspace's lock keeps it out. So the workspace is asked to
/// refuse the edits then, and they are worked out again.
///
/// It ends: each time round somebody else has made one more change, or a look at the disk found one.
fn made_where_the_blocks_are(
    documents: &Documents,
    document: &Document,
    request: &TypeInBlocksRequest,
) -> Result<Made, DocumentsRefusal> {
    let group = document.groups().number_for(request.group)?;
    loop {
        let ready = ready_to_be_typed_in(documents, document, &request.edits)?;
        let edits = ready.document.in_the_files(&request.edits)?;
        match edit_the_files(documents, &edits, &ready.last_changes, request.author) {
            Ok(edited) => {
                return Ok(Made {
                    group,
                    asked: request.edits.clone(),
                    before: ready.document,
                    edits,
                    edited,
                });
            }
            Err(refusal) if ready.is_behind(documents, &refusal) => {}
            Err(refusal) => {
                let refusal = not_typed(documents, &ready.document, &request.edits, refusal);
                return Err(refusal);
            }
        }
    }
}

/// The document with the files of the blocks typed in caught up with, where each of those blocks has a
/// text to type in. Whether the file can still be read is found out by the edit itself.
fn ready_to_be_typed_in(
    documents: &Documents,
    document: &Document,
    edits: &[BlockTextEdit],
) -> Result<Ready, DocumentsRefusal> {
    let start = Ready {
        document: document.clone(),
        last_changes: LastChanges::new(),
    };
    blocks_by_file(document, edits)?
        .into_iter()
        .try_fold(start, |ready, (file, blocks)| {
            ready.with_these_shown(documents, file, &blocks)
        })
}

/// The blocks that `edits` are in, by file.
fn blocks_by_file(
    document: &Document,
    edits: &[BlockTextEdit],
) -> Result<BTreeMap<FilePath, Vec<BlockNumber>>, DocumentsRefusal> {
    let mut by_file: BTreeMap<FilePath, Vec<BlockNumber>> = BTreeMap::new();
    for edit in edits {
        document.may_be_typed_in(edit.block)?;
        let file = document.block_or_one_that_went(edit.block)?.file();
        by_file.entry(file.clone()).or_default().push(edit.block);
    }
    Ok(by_file)
}

impl Ready {
    /// This caught up with `file` too, where each of `blocks`, at least one, is known to be.
    fn with_these_shown(
        mut self,
        documents: &Documents,
        file: FilePath,
        blocks: &[BlockNumber],
    ) -> Result<Ready, DocumentsRefusal> {
        let caught_up = caught_up(documents, self.document, &file)
            .map_err(|refusal| not_shown(blocks[0], refusal))?;
        let left_behind = blocks
            .iter()
            .find(|block| !caught_up.knows_where_it_is(**block));
        if let Some(block) = left_behind {
            return Err(DocumentsRefusal::BlockNotShown { block: *block });
        }
        self.last_changes.insert(file, caught_up.last_change);
        Ok(Ready {
            document: caught_up.document,
            last_changes: self.last_changes,
        })
    }

    /// Whether `refusal` came of a change to a file that this has not seen.
    fn is_behind(&self, documents: &Documents, refusal: &Refusal) -> bool {
        let Refusal::TextChanged { file } = refusal else {
            return false;
        };
        let Some(seen) = self.last_changes.get(file) else {
            return false;
        };
        let request = ChangesAfterRequest {
            file: file.clone(),
            after: *seen,
        };
        let after = changes_after(&documents.workspace, &request);
        after.is_ok_and(|after| after.last_change != *seen)
    }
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
    seen: &LastChanges,
    author: Author,
) -> Result<Edited, Refusal> {
    let request = EditTextRequest {
        edits: edits.iter().map(|edit| edit.edit.clone()).collect(),
        author,
    };
    edit_text_unless_changed(&documents.workspace, &request, seen)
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

impl Made {
    /// The document with its blocks taken through the edits, and for each file every change after the
    /// version that the request names, the edits' own included.
    ///
    /// No other change comes between: the workspace made the edits only because the blocks had been
    /// through every change to those files. A block passes over those of `since` it has been through.
    fn followed(self) -> Followed {
        let start = Followed::starting_with(self.before);
        self.edited.files.iter().fold(start, |followed, file| {
            let before = followed
                .document
                .changes_since(&file.file, &self.asked, &file.since);
            let own = own_change(file, &self.edits);
            followed.telling(before).through(&file.since, &own)
        })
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

fn made_in_each_block(made: &Made) -> Vec<(BlockNumber, ChangeNumber)> {
    let mut named = BTreeSet::new();
    let blocks = made.asked.iter().map(|edit| edit.block);
    blocks
        .filter(|block| named.insert(*block))
        .filter_map(|block| {
            let file = made.before.block_or_one_that_went(block).ok()?.file();
            let mut files = made.edited.files.iter();
            let edited = files.find(|edited| edited.file == *file)?;
            Some((block, edited.number))
        })
        .collect()
}
