//! The `add_blocks` command of the documents feature: shows code to a person as blocks that an agent brings.

use crate::documents::commands::add_block::{followed_to, lines_to_add};
use crate::documents::commands::keep_documents::keep_documents;
use crate::documents::internals::domain::adding::{BlocksInside, Placed};
use crate::documents::internals::domain::block::{BlockNow, BlockNumber};
use crate::documents::internals::domain::brought::{AgentNamed, Brought, Why};
use crate::documents::internals::domain::document::{Document, Place};
use crate::documents::internals::domain::document_name::DocumentName;
use crate::documents::internals::domain::held_documents::Changed;
use crate::documents::internals::domain::refusal::DocumentsRefusal;
use crate::documents::main::Documents;
use crate::workspace::{FilePath, HeldNode, Refusal};

/// How many blocks an agent may name in one call.
pub const MOST_BLOCKS_IN_A_CALL: usize = 20;

/// What the caller asks `add_blocks` to do: show `blocks` in `document`, brought by `agent`. The first new one goes to
/// `place`, and each other right below the one before it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AddBlocksRequest {
    pub document: DocumentName,
    pub agent: AgentNamed,
    pub blocks: Vec<BlockToAdd>,
    pub place: Place,
}

/// One definition or one whole file that an agent shows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BlockToAdd {
    pub file: FilePath,
    /// `None` is the whole file as it is now.
    pub node: Option<HeldNode>,
    pub why: Why,
}

/// What became of one of the blocks that were named.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AddedOrNot {
    /// It is a new block.
    Added(BlockNow),
    /// This block shows the lines already, and it stays as it is, with the reason that it had.
    ShownAlready(BlockNow),
    Refused(DocumentsRefusal),
}

/// The `add_blocks` command: shows code to a person, as an agent asks. It changes no file. It gives one answer for each
/// block that was named, in that order: one that cannot be shown keeps none of the others away.
///
/// 1. Open the file of each and find its lines, with no lock held, as that may read and parse it.
/// 2. Under the documents' lock, add one after the other, each as `add_block` adds one, but that it never has a shown
///    block go away: where one shows a part of the lines they are refused as `BlockOverlaps`.
/// 3. Put one `BlocksChanged` with every new block in line, and note them as one step of the agent (see
///    `Groups::changed_by_an_agent`). The next `undo` takes them out.
///
/// With `at` shown as block 1 an agent that names `now` and a file gives the list `[1, 2, 3]`. Where each is shown already
/// nothing is told, and there is no step to undo.
///
/// The whole call is refused only as `NoSuchDocument`, as `NoBlocksNamed`, or as `TooManyBlocks` for more than 20. No
/// connection of a window asked for this, so whoever serves passes on what is told: see `wait_for_told`.
pub fn add_blocks(
    documents: &Documents,
    request: &AddBlocksRequest,
) -> Result<Vec<AddedOrNot>, DocumentsRefusal> {
    refuse_none_and_too_many(request.blocks.len())?;
    let opened: Vec<Result<(), Refusal>> = request
        .blocks
        .iter()
        .map(|asked| opened(documents, asked))
        .collect();
    let answers = documents.held.change(&request.document, |held| {
        Ok(with_all_that_can_be(documents, held, request, &opened))
    })?;
    keep_documents(documents);
    Ok(answers)
}

/// Refuses a call that names no block, or more than 20. A caller that leaves some out before it calls `add_blocks` asks
/// this first, as the limit is on what was named.
pub fn refuse_none_and_too_many(named: usize) -> Result<(), DocumentsRefusal> {
    match named {
        0 => Err(DocumentsRefusal::NoBlocksNamed),
        1..=MOST_BLOCKS_IN_A_CALL => Ok(()),
        _ => Err(DocumentsRefusal::TooManyBlocks {
            most: MOST_BLOCKS_IN_A_CALL,
        }),
    }
}

/// Has the workspace open the file, so that nothing is read or parsed later under the documents' lock.
fn opened(documents: &Documents, asked: &BlockToAdd) -> Result<(), Refusal> {
    lines_to_add(&documents.workspace, &asked.file, asked.node.as_ref()).map(drop)
}

/// The document with each block that can be shown, what is told of that, and the answers. One whose file could not be
/// `opened` is not tried again.
fn with_all_that_can_be(
    documents: &Documents,
    held: &Document,
    request: &AddBlocksRequest,
    opened: &[Result<(), Refusal>],
) -> Changed<Vec<AddedOrNot>> {
    let start = Adding {
        document: held.clone(),
        place: request.place,
        answers: Vec::new(),
    };
    let named = request.blocks.iter().zip(opened);
    let added = named.fold(start, |adding, (asked, opened)| match opened {
        Ok(()) => adding.and(documents, &request.agent, asked),
        Err(refusal) => adding.but_not(refusal.clone().into()),
    });
    added.in_one_step(request)
}

/// A document on the way through the blocks that were named.
struct Adding {
    document: Document,
    /// Where the next new block goes.
    place: Place,
    answers: Vec<AddedOrNot>,
}

impl Adding {
    fn and(self, documents: &Documents, agent: &AgentNamed, asked: &BlockToAdd) -> Adding {
        match with_one(documents, &self.document, agent, asked, self.place) {
            Ok((document, answer)) => {
                let place = match &answer {
                    AddedOrNot::Added(new) => Place::Below(new.number),
                    AddedOrNot::ShownAlready(_) | AddedOrNot::Refused(_) => self.place,
                };
                Adding {
                    document,
                    place,
                    answers: self.answers,
                }
                .answered(answer)
            }
            Err(refusal) => self.but_not(refusal),
        }
    }

    fn but_not(self, refusal: DocumentsRefusal) -> Adding {
        self.answered(AddedOrNot::Refused(refusal))
    }

    fn answered(mut self, answer: AddedOrNot) -> Adding {
        self.answers.push(answer);
        self
    }

    /// All of it as one list that is told, and as one step. Neither where nothing is new.
    fn in_one_step(self, request: &AddBlocksRequest) -> Changed<Vec<AddedOrNot>> {
        let new: Vec<BlockNow> = self.answers.iter().filter_map(new_block).cloned().collect();
        if new.is_empty() {
            return Changed {
                document: self.document,
                tells: Vec::new(),
                outcome: self.answers,
            };
        }
        let AgentNamed { session, name } = &request.agent;
        let numbers: Vec<BlockNumber> = new.iter().map(|block| block.number).collect();
        Changed {
            tells: vec![
                self.document
                    .list_changed_by(Some(name), &request.document, new),
            ],
            document: self
                .document
                .with_groups(|groups| groups.changed_by_an_agent(*session, numbers, Vec::new())),
            outcome: self.answers,
        }
    }
}

fn new_block(answer: &AddedOrNot) -> Option<&BlockNow> {
    match answer {
        AddedOrNot::Added(new) => Some(new),
        AddedOrNot::ShownAlready(_) | AddedOrNot::Refused(_) => None,
    }
}

/// `document` with the lines that `asked` names, and the block that shows them.
fn with_one(
    documents: &Documents,
    document: &Document,
    agent: &AgentNamed,
    asked: &BlockToAdd,
    place: Place,
) -> Result<(Document, AddedOrNot), DocumentsRefusal> {
    let file = &asked.file;
    let opened = lines_to_add(&documents.workspace, file, asked.node.as_ref())?;
    let followed = followed_to(documents, document, file, opened.lines.last_change)?;
    let placed = followed.with_block(
        file.clone(),
        opened.lines,
        &opened.text,
        place,
        BlocksInside::AreInTheWay,
    )?;
    match placed {
        Placed::New(document, number) => {
            let document = document.with_brought(number, &Brought::by(agent, asked.why.clone()));
            let new = document.block(number)?.read_in(&opened.text);
            Ok((document, AddedOrNot::Added(new)))
        }
        Placed::ShownAlready(number) => {
            let shows_it = followed.block(number)?.read_in(&opened.text);
            Ok((followed, AddedOrNot::ShownAlready(shows_it)))
        }
    }
}
