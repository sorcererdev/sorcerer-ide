//! The `show_code_under` command of the documents feature: shows code under a block, such as what the agent of a task
//! changed, and folds it away there.

use crate::documents::commands::add_block::followed_to;
use crate::documents::commands::add_blocks::{as_the_file_is_now, opened_after_a_key};
use crate::documents::commands::keep_documents::keep_documents;
use crate::documents::internals::domain::adding::{BlocksInside, Placed};
use crate::documents::internals::domain::block::{Block, BlockNumber};
use crate::documents::internals::domain::cursors::CursorsOfWindows;
use crate::documents::internals::domain::document::{Document, Place};
use crate::documents::internals::domain::document_name::DocumentName;
use crate::documents::internals::domain::folding::Fold;
use crate::documents::internals::domain::held_documents::Changed;
use crate::documents::internals::domain::refusal::DocumentsRefusal;
use crate::documents::internals::domain::role::{AskingState, Role, RoleKind};
use crate::documents::main::Documents;
use crate::documents::queries::document_text::blocks_now;
use crate::workspace::commands::open_lines::LinesOpened;
use crate::workspace::{FilePath, HeldNode, Refusal};

/// What the caller asks `show_code_under` to do: show each of `code` under the block `under` of `document`, in that order,
/// below all that is under it already.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ShowCodeUnderRequest {
    pub document: DocumentName,
    pub under: BlockNumber,
    pub code: Vec<CodeToShow>,
}

/// A definition or a whole file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CodeToShow {
    pub file: FilePath,
    /// `None` is the whole file as it is now.
    pub node: Option<HeldNode>,
}

/// The `show_code_under` command: shows code right under a block, each as a block whose role is code, and folds that away.
///
/// 1. Open each file and find the lines, before the documents' lock is taken, as `add_blocks` does.
/// 2. Under that lock add one after the other. A document shows no line twice:
///    - Where a block of code has those very lines, as an earlier task changed them too, it goes there with all that is under
///      it. It stays where it is while the cursor of a window is in one of those, or may be.
///      It stays too where a person put it: anywhere but right under an answer, or under a task that is not open.
///    - Where a block shows more than those lines, or a part of them, it stays as it is and nothing is added for them.
/// 3. Fold `under`, where something came there. It stays as it was where anything but code was under it before, as no text
///    of a person goes out of sight, and while the cursor of a window is in what was there.
///
/// It is no step of the history, as no person did it: the next `undo` is about what they typed. One `BlocksChanged` is put in
/// line, or none where nothing came there. What cannot be shown, as its file or its node is gone by now, is left out and not
/// said: whoever calls has counted it. Only a document or a block that is not there is refused.
///
/// With `now` and `at` changed by the task of block 4, whose answer is block 5, they are the blocks 6 and 7 under 5, and the
/// list has 5 folded and neither of the two.
pub fn show_code_under(
    documents: &Documents,
    request: &ShowCodeUnderRequest,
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
                shown: held.numbers_shown(),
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
    /// Whether no cursor is in any of `blocks`, as far as every window has told.
    fn are_in_none_of(&self, blocks: &[BlockNumber]) -> bool {
        let is_free = |block: &BlockNumber| {
            let let_go = self.cursors.let_go_of(self.document, &self.shown, *block);
            let_go.is_ok()
        };
        blocks.iter().all(is_free)
    }
}

/// The document `held` with all of the code that can be shown, and what is told of that.
fn with_the_code(
    documents: &Documents,
    held: &Document,
    people: &People,
    request: &ShowCodeUnderRequest,
    opened: Vec<Result<LinesOpened, Refusal>>,
) -> Result<Changed<()>, DocumentsRefusal> {
    let under = request.under;
    held.block(under)?;
    let code = request.code.iter().zip(opened);
    let with_code = code.fold(held.clone(), |document, (code, opened)| {
        let with_it = opened
            .ok()
            .and_then(|opened| with_one(documents, &document, people, under, code, opened));
        with_it.unwrap_or(document)
    });
    let before = held.run_of(under);
    if with_code.run_of(under) == before {
        return Ok(Changed {
            document: held.clone(),
            tells: Vec::new(),
            outcome: (),
        });
    }
    let was_under_it = &before[1..];
    let was_all_code = was_under_it
        .iter()
        .all(|number| held.block(*number).is_ok_and(is_code));
    let folded = if was_all_code && people.are_in_none_of(was_under_it) {
        with_code.with_fold(under, Fold::Folded)
    } else {
        with_code
    };
    let in_full = folded.told_anew_since(&held.as_listed());
    let (document, in_full) = blocks_now(documents, folded, &in_full)?;
    Ok(Changed {
        tells: vec![document.list_changed(&request.document, in_full)],
        document,
        outcome: (),
    })
}

/// The document with this code under `under`, or `None` where it cannot be shown there.
fn with_one(
    documents: &Documents,
    document: &Document,
    people: &People,
    under: BlockNumber,
    code: &CodeToShow,
    opened: LinesOpened,
) -> Option<Document> {
    let opened = as_the_file_is_now(documents, &code.file, code.node.as_ref(), opened).ok()?;
    let last = opened.lines.last_change;
    let followed = followed_to(documents, document, &code.file, last).ok()?;
    let place = Place::LastUnder(under);
    let placed = followed.with_block(
        code.file.clone(),
        opened.lines.clone(),
        &opened.text,
        place,
        BlocksInside::AreInTheWay,
    );
    match placed.ok()? {
        Placed::New(document, number) => {
            let role = Role {
                kind: RoleKind::Code,
                depth: followed.depth_at(place)?,
            };
            Some(document.with_role(number, &role))
        }
        Placed::ShownAlready(number) => {
            let shows_it = followed.block(number).ok()?;
            let may_go = is_this_code(shows_it, &opened)
                && is_from_a_task(followed.above(number))
                && people.are_in_none_of(&followed.run_of(number));
            may_go
                .then(|| followed.with_it_last_under(number, under))
                .flatten()
        }
    }
}

/// Whether `block` is code and has the lines `opened` and no other.
fn is_this_code(block: &Block, opened: &LinesOpened) -> bool {
    is_code(block) && block.bytes_at(opened.text.version).as_ref() == Some(&opened.lines.bytes)
}

/// Whether the code is there because a task changed it: right under an answer, or under a task that was given and said
/// nothing. Anywhere else a person put it.
fn is_from_a_task(under: Option<&Block>) -> bool {
    let kind = under.and_then(Block::role).map(|role| &role.kind);
    match kind {
        Some(RoleKind::Answer) => true,
        Some(RoleKind::Task(asking)) => asking.state != AskingState::Open,
        _ => false,
    }
}

fn is_code(block: &Block) -> bool {
    block.role().is_some_and(|role| role.kind == RoleKind::Code)
}
