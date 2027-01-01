//! The `remove_blocks` command of the documents feature: takes blocks out of a document as an agent asks.

use std::collections::BTreeSet;

use crate::documents::commands::add_blocks::refuse_none_and_too_many;
use crate::documents::commands::keep_documents::keep_documents;
use crate::documents::commands::remove_block::without_one;
use crate::documents::internals::domain::block::BlockNumber;
use crate::documents::internals::domain::brought::AgentNamed;
use crate::documents::internals::domain::cursors::CursorsOfWindows;
use crate::documents::internals::domain::document::Document;
use crate::documents::internals::domain::document_name::DocumentName;
use crate::documents::internals::domain::held_documents::Changed;
use crate::documents::internals::domain::refusal::DocumentsRefusal;
use crate::documents::main::Documents;
use crate::workspace::FilePath;
use crate::workspace::queries::held_unsaved::held_unsaved;

/// What the caller asks `remove_blocks` to do: take `blocks` out of `document`, as `agent` asks.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RemoveBlocksRequest {
    pub document: DocumentName,
    pub agent: AgentNamed,
    pub blocks: Vec<BlockNumber>,
}

/// What became of one of the blocks that were named.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RemovedOrNot {
    Removed {
        block: BlockNumber,
        file: FilePath,
        /// Whether its file has edits that are not saved. They stay, and the next save of the document writes them.
        unsaved: bool,
    },
    Refused(DocumentsRefusal),
}

/// The `remove_blocks` command: takes blocks out of `document`, whoever added them, as an agent asks. Each is away then
/// as `remove_block` has it, and no file is changed. It gives one answer for each number, in the order that they were
/// named. A number that is named twice counts once, and one that is not shown is refused for itself as `NoSuchBlock`.
///
/// It is one change of the list, so one `BlocksChanged` is put in line, and a part of the agent's step (see
/// `Groups::changed_by_an_agent`): the next `undo` shows the blocks again, each at its place. One that this agent brought
/// in the same step is gone for good. Whoever serves passes on what is told: see `wait_for_told`.
///
/// The whole call is refused as `add_blocks` is.
///
/// A block that the cursor of a window is in stays, refused for itself as `PersonIsIn`: see `note_cursor`. While a window
/// that shows the document has not told where its cursor is, each block is refused as `CursorNotKnown`: as far as is
/// known, the cursor may be there. Only a person takes such a block out.
///
/// The word of a cursor can be behind: it may have come into block 2 a moment ago, and the core does not know it yet.
/// Block 2 goes then. The window keeps it on the screen while the cursor is in it, so that no key goes into other code.
pub fn remove_blocks(
    documents: &Documents,
    request: &RemoveBlocksRequest,
) -> Result<Vec<RemovedOrNot>, DocumentsRefusal> {
    refuse_none_and_too_many(request.blocks.len())?;
    let answers = documents
        .held
        .change_beside_the_cursors(&request.document, |held, cursors| {
            Ok(without_those_shown(documents, held, cursors, request))
        })?;
    keep_documents(documents);
    Ok(answers)
}

/// The document without each of the blocks that is shown, what is told of that, and the answers.
fn without_those_shown(
    documents: &Documents,
    held: &Document,
    cursors: &CursorsOfWindows,
    request: &RemoveBlocksRequest,
) -> Changed<Vec<RemovedOrNot>> {
    let start = Changed {
        document: held.clone(),
        tells: Vec::new(),
        outcome: Vec::new(),
    };
    let shown = held.numbers_shown();
    let without = each_once(&request.blocks)
        .into_iter()
        .fold(start, |so_far, block| {
            let may_go = cursors.let_go_of(&request.document, &shown, block);
            so_far.without(documents, block, may_go)
        });
    let gone: Vec<BlockNumber> = without.outcome.iter().filter_map(removed).collect();
    if gone.is_empty() {
        return without;
    }
    let AgentNamed { session, name } = &request.agent;
    let document = without.document;
    Changed {
        tells: vec![document.list_changed_by(Some(name), &request.document, Vec::new())],
        document: document
            .with_groups(|groups| groups.changed_by_an_agent(*session, Vec::new(), gone)),
        outcome: without.outcome,
    }
}

impl Changed<Vec<RemovedOrNot>> {
    /// Takes `block` out too, unless it is not shown, or `may_go` refuses it because of a person's cursor.
    fn without(
        mut self,
        documents: &Documents,
        block: BlockNumber,
        may_go: Result<(), DocumentsRefusal>,
    ) -> Self {
        let shown_in = self.document.block(block).map(|it| it.file().clone());
        let taken_out = shown_in.and_then(|file| {
            may_go?;
            let without = without_one(documents, self.document.clone(), block)?;
            Ok((without, file))
        });
        match taken_out {
            Ok((document, file)) => {
                let unsaved = held_unsaved(&documents.workspace, &file).unwrap_or(false);
                self.document = document;
                self.outcome.push(RemovedOrNot::Removed {
                    block,
                    file,
                    unsaved,
                });
            }
            Err(refusal) => self.outcome.push(RemovedOrNot::Refused(refusal)),
        }
        self
    }
}

/// The numbers that were named, in order, each the first time only: 3 and 7 for 3, 7 and 3. `remove_blocks` gives one answer
/// for each of these.
pub fn each_once(named: &[BlockNumber]) -> Vec<BlockNumber> {
    let mut seen = BTreeSet::new();
    let first_time = named.iter().filter(|block| seen.insert(**block));
    first_time.copied().collect()
}

fn removed(answer: &RemovedOrNot) -> Option<BlockNumber> {
    match answer {
        RemovedOrNot::Removed { block, .. } => Some(*block),
        RemovedOrNot::Refused(_) => None,
    }
}
