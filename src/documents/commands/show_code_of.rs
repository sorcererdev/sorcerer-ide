//! The `show_code_of` command of the documents feature: shows the code that the agent of a task changed, closed, behind the
//! task and its answer.

use crate::documents::commands::add_block::followed_to;
use crate::documents::commands::add_blocks::{as_the_file_is_now, opened_after_a_key};
use crate::documents::commands::keep_documents::keep_documents;
use crate::documents::internals::domain::adding::{BlocksInside, Placed};
use crate::documents::internals::domain::block::{Block, BlockNumber};
use crate::documents::internals::domain::closing::Shut;
use crate::documents::internals::domain::cursors::CursorsOfWindows;
use crate::documents::internals::domain::document::{Document, Place};
use crate::documents::internals::domain::document_name::DocumentName;
use crate::documents::internals::domain::held_documents::Changed;
use crate::documents::internals::domain::refusal::DocumentsRefusal;
use crate::documents::internals::domain::role::{Role, RoleKind};
use crate::documents::main::Documents;
use crate::documents::queries::document_text::blocks_now;
use crate::workspace::commands::open_lines::LinesOpened;
use crate::workspace::{FilePath, HeldNode, Refusal};

/// What the caller asks `show_code_of` to do: show each of `code` as what the task `of`, a block of `document`, changed, in
/// that order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ShowCodeOfRequest {
    pub document: DocumentName,
    pub of: BlockNumber,
    pub code: Vec<CodeToShow>,
}

/// A definition or a whole file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CodeToShow {
    pub file: FilePath,
    /// `None` is the whole file as it is now.
    pub node: Option<HeldNode>,
}

/// The `show_code_of` command: shows the code that a task changed, each piece as a closed block behind the task and its answer.
///
/// 1. Open each file and find the lines, before the documents' lock is taken, as `add_blocks` does.
/// 2. Under that lock add one after the other. A document shows no line twice:
///    - Where a block that is code of an earlier task has those very lines, it is code of this one from now on, and is closed
///      behind it. It stays where it is while the cursor of a window is in it, or may be.
///    - Code that a person put there stays where it is, and nothing is added for it.
///    - Where a block shows more than those lines, or a part of them, it stays as it is and nothing is added for them.
///
/// It is no step of the history, as no person did it: the next `undo` is about what they typed. One `BlocksChanged` is put in
/// line, or none where nothing came. What cannot be shown, as its file or its node is gone by now, is left out and not
/// said: whoever calls has counted it. Only a document or a block that is not there is refused.
///
/// With `now` and `at` changed by the task of block 4, whose answer is block 5, they are the blocks 6 and 7 behind 5, both of 4.
pub fn show_code_of(
    documents: &Documents,
    request: &ShowCodeOfRequest,
) -> Result<(), DocumentsRefusal> {
    let code = request.code.iter();
    let opened: Vec<Result<LinesOpened, Refusal>> = code
        .map(|code| opened_after_a_key(documents, &code.file, code.node.as_ref()))
        .collect();
    documents
        .held
        .change_beside_the_cursors(&request.document, |held, cursors| {
            let people = People {
                document: &request.document,
                cursors,
                shown: held.order(),
            };
            with_the_code(documents, held, &people, request, opened)
        })?;
    keep_documents(documents);
    Ok(())
}

/// Where the persons who look at the document have their cursors.
struct People<'a> {
    document: &'a DocumentName,
    cursors: &'a CursorsOfWindows,
    shown: Vec<BlockNumber>,
}

impl People<'_> {
    /// Whether no cursor is in `block`, as far as every window has told.
    fn are_not_in(&self, block: BlockNumber) -> bool {
        let let_go = self.cursors.let_go_of(self.document, &self.shown, block);
        let_go.is_ok()
    }
}

/// The document `held` with all of the code that can be shown, and what is told of that.
fn with_the_code(
    documents: &Documents,
    held: &Document,
    people: &People,
    request: &ShowCodeOfRequest,
    opened: Vec<Result<LinesOpened, Refusal>>,
) -> Result<Changed<()>, DocumentsRefusal> {
    held.block(request.of)?;
    let code = request.code.iter().zip(opened);
    let with_code = code.fold(held.clone(), |document, (code, opened)| {
        let with_it = opened
            .ok()
            .and_then(|opened| with_one(documents, &document, people, request.of, code, opened));
        with_it.unwrap_or(document)
    });
    let in_full = with_code.told_anew_since(&held.as_listed());
    if in_full.is_empty() {
        return Ok(Changed {
            document: held.clone(),
            tells: Vec::new(),
            outcome: (),
        });
    }
    let (document, in_full) = blocks_now(documents, with_code, &in_full)?;
    Ok(Changed {
        tells: vec![document.list_changed(&request.document, in_full)],
        document,
        outcome: (),
    })
}

/// The document with this code as what `of` changed, or `None` where it is not shown as that.
fn with_one(
    documents: &Documents,
    document: &Document,
    people: &People,
    of: BlockNumber,
    code: &CodeToShow,
    opened: LinesOpened,
) -> Option<Document> {
    let opened = as_the_file_is_now(documents, &code.file, code.node.as_ref(), opened).ok()?;
    let last = opened.lines.last_change;
    let followed = followed_to(documents, document, &code.file, last).ok()?;
    let placed = followed.with_block(
        code.file.clone(),
        opened.lines.clone(),
        &opened.text,
        Place::Behind(of),
        BlocksInside::AreInTheWay,
    );
    let role = Role {
        kind: RoleKind::Code { of: Some(of) },
    };
    let (document, number) = match placed.ok()? {
        Placed::New(document, number) => (*document, number),
        Placed::ShownAlready(number) => {
            let shows_it = followed.block(number).ok()?;
            let may_go = is_of_an_earlier_one(shows_it, of)
                && has_these_lines(shows_it, &opened)
                && people.are_not_in(number);
            (may_go.then_some(followed)?, number)
        }
    };
    let changed_by_it = document.with_role(number, &role);
    let behind_it = changed_by_it.with_it_last_in(number, of);
    Some(behind_it.with_shut(number, Shut::Closed))
}

/// Whether the block is what another task than `of` changed. Code that a person put there is of none.
fn is_of_an_earlier_one(block: &Block, of: BlockNumber) -> bool {
    let kind = block.role().map(|role| &role.kind);
    matches!(kind, Some(RoleKind::Code { of: Some(earlier) }) if *earlier != of)
}

/// Whether `block` has the lines `opened` and no other.
fn has_these_lines(block: &Block, opened: &LinesOpened) -> bool {
    block.bytes_at(opened.text.version).as_ref() == Some(&opened.lines.bytes)
}
