//! The `buffer_text` query of the tool server feature: what the tools `blocks`, `add_blocks` and `remove_blocks` answer,
//! in words for an agent.

use crate::documents::{
    BlockNow, BlockState, Brought, DocumentsRefusal, RemovedOrNot, WasCut, Why,
};
use crate::tool_server::queries::tool_text::{each_on_a_line, refusal_text, shown};
use crate::workspace::Refusal;

/// The most blocks that `blocks` lists.
const MOST_BLOCKS_LISTED: usize = 200;

/// What became of a call to one of the three tools, before it is put in words.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BufferAnswer {
    /// The blocks of the person's buffer, top first.
    Listed(Vec<BlockNow>),
    /// What became of each that `add_blocks` named, and how many blocks the buffer has then.
    Shown {
        rows: Vec<ShownRow>,
        in_the_buffer: usize,
    },
    /// The same for `remove_blocks`.
    TakenOut {
        rows: Vec<RemovedOrNot>,
        in_the_buffer: usize,
    },
    /// The whole call was refused, as for more than 20 at once.
    Refused(DocumentsRefusal),
}

/// One definition or file that `add_blocks` named, as the agent wrote it, and what became of it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ShownRow {
    pub file: String,
    pub node: Option<String>,
    pub became: Result<Shown, WhyNotShown>,
}

/// The block that shows the code now.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Shown {
    Added {
        block: BlockNow,
        why_was_cut: WasCut,
    },
    /// It was there before.
    Already(BlockNow),
}

/// Why one that `add_blocks` named is not shown.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WhyNotShown {
    /// What was given for its node is not the id of one.
    NotANodeId,
    /// Git ignores the file.
    Ignored,
    Refused(DocumentsRefusal),
}

impl From<DocumentsRefusal> for WhyNotShown {
    fn from(refusal: DocumentsRefusal) -> WhyNotShown {
        WhyNotShown::Refused(refusal)
    }
}

impl From<Refusal> for WhyNotShown {
    fn from(refusal: Refusal) -> WhyNotShown {
        WhyNotShown::Refused(refusal.into())
    }
}

impl BufferAnswer {
    /// Whether the agent is told no: the call was refused, or each that it named was.
    pub fn is_refusal(&self) -> bool {
        match self {
            BufferAnswer::Listed(_) => false,
            BufferAnswer::Shown { rows, .. } => rows.iter().all(|row| row.became.is_err()),
            BufferAnswer::TakenOut { rows, .. } => rows
                .iter()
                .all(|row| matches!(row, RemovedOrNot::Refused(_))),
            BufferAnswer::Refused(_) => true,
        }
    }
}

/// The `buffer_text` query: a row for each block or each that was named, in the order that they were named. Each refusal
/// says what to do next.
///
/// For `now` shown as block 7 and a file that Git ignores:
///
/// ```text
/// block 7  src/platform/adapters/fixed_clock.rs  lines 35-37: added
/// .env: not added: Git ignores it, and an agent shows no such file.
/// The buffer has 5 blocks.
/// ```
pub fn buffer_text(answer: &BufferAnswer) -> String {
    match answer {
        BufferAnswer::Listed(blocks) => listed_text(blocks),
        BufferAnswer::Shown {
            rows,
            in_the_buffer,
        } => with_the_count(rows.iter().map(shown_row_text), *in_the_buffer),
        BufferAnswer::TakenOut {
            rows,
            in_the_buffer,
        } => with_the_count(rows.iter().map(taken_out_text), *in_the_buffer),
        BufferAnswer::Refused(refusal) => with_what_to_do(refusal),
    }
}

fn with_the_count(rows: impl Iterator<Item = String>, in_the_buffer: usize) -> String {
    let count = match in_the_buffer {
        1 => "The buffer has 1 block.".to_string(),
        many => format!("The buffer has {many} blocks."),
    };
    each_on_a_line(rows.chain([count]))
}

// --- blocks ---

fn listed_text(blocks: &[BlockNow]) -> String {
    if blocks.is_empty() {
        return "the buffer is empty.".to_string();
    }
    let rows = blocks.iter().take(MOST_BLOCKS_LISTED).map(listed_row_text);
    let more = blocks.len().saturating_sub(MOST_BLOCKS_LISTED);
    let below = (more > 0).then(|| format!("and {more} more below these"));
    each_on_a_line(rows.chain(below))
}

/// `block 3  src/a.rs  lines 1-9  function_item fn now(  unsaved  task 1  show the clock: reads the time`.
fn listed_row_text(block: &BlockNow) -> String {
    let label = shown(&format!("{} {}", block.kind, block.first_line));
    let state = match block.state {
        BlockState::Shown => None,
        BlockState::Lost => Some("its code is gone"),
        BlockState::Unreadable { .. } => Some("its file is no text now"),
    };
    let brought = block.brought.as_ref().map(brought_text);
    let columns = [
        Some(place_text(block)),
        Some(label),
        state.map(str::to_string),
        block.unsaved.then(|| "unsaved".to_string()),
        brought,
    ];
    columns
        .into_iter()
        .flatten()
        .collect::<Vec<String>>()
        .join("  ")
}

fn brought_text(brought: &Brought) -> String {
    format!("{}: {}", shown(&brought.name), brought.why.as_str())
}

/// `block 3  src/a.rs  lines 1-9`.
fn place_text(block: &BlockNow) -> String {
    let (first, last) = block.lines;
    let file = shown(block.file.as_str());
    format!("block {}  {file}  lines {first}-{last}", block.number)
}

// --- add_blocks ---

fn shown_row_text(row: &ShownRow) -> String {
    match &row.became {
        Ok(Shown::Added {
            block,
            why_was_cut: WasCut::No,
        }) => format!("{}: added", place_text(block)),
        Ok(Shown::Added {
            block,
            why_was_cut: WasCut::Yes,
        }) => format!(
            "{}: added. Its `why` was cut to the first line and {} characters",
            place_text(block),
            Why::LONGEST
        ),
        Ok(Shown::Already(block)) => {
            format!("{}: shown already, nothing was added", place_text(block))
        }
        Err(why_not) => format!("{}: not added: {}", named_text(row), why_not_text(why_not)),
    }
}

/// `src/a.rs, node 14@5613ed51.76887934`, or the path alone.
fn named_text(row: &ShownRow) -> String {
    let file = shown(&row.file);
    match &row.node {
        Some(node) => format!("{file}, node {}", shown(node)),
        None => file,
    }
}

fn why_not_text(why_not: &WhyNotShown) -> String {
    match why_not {
        WhyNotShown::NotANodeId => {
            "that is not a node id. Copy one from `nodes` or `find`, or leave `node` out for the \
                                    whole file."
                .to_string()
        }
        WhyNotShown::Ignored => "Git ignores it, and an agent shows no such file.".to_string(),
        WhyNotShown::Refused(refusal) => with_what_to_do(refusal),
    }
}

// --- remove_blocks ---

/// `block 3  src/a.rs: taken out`, or why it was not.
fn taken_out_text(row: &RemovedOrNot) -> String {
    match row {
        RemovedOrNot::Removed {
            block,
            file,
            unsaved,
        } => {
            let kept = if *unsaved {
                ". The file has unsaved edits, and they are kept"
            } else {
                ""
            };
            format!("block {block}  {}: taken out{kept}", shown(file.as_str()))
        }
        RemovedOrNot::Refused(refusal) => format!("not taken out: {}", with_what_to_do(refusal)),
    }
}

// --- refusals ---

/// The refusal in the words that an agent needs: what happened, and what to do next where something can be done.
fn with_what_to_do(refusal: &DocumentsRefusal) -> String {
    match refusal {
        DocumentsRefusal::Workspace(
            Refusal::NodeChanged { .. }
            | Refusal::ReadAgain(_)
            | Refusal::NodeGone
            | Refusal::NoSuchNode,
        ) => {
            "the node changed since it was read. Read it again with `nodes` or `find`.".to_string()
        }
        DocumentsRefusal::Workspace(refusal) => refusal_text(refusal),
        DocumentsRefusal::BlockOverlaps {
            block,
            kind,
            first_line,
        } => format!(
            "block {block}, {kind} `{}`, shows a part of these lines already, and it stays. Name the other definitions \
             in them one by one instead.",
            shown(first_line)
        ),
        DocumentsRefusal::NoWhy => {
            "it has no `why`. Say in a few words why the person should read it.".to_string()
        }
        DocumentsRefusal::TooManyBlocks { most } => {
            format!("name 1 to {most} in one call. Nothing was done.")
        }
        DocumentsRefusal::NoBlocksNamed => "`blocks` is empty: name at least one.".to_string(),
        DocumentsRefusal::NoSuchBlock { .. } => {
            format!("{} List the buffer with `blocks`.", refusal.text())
        }
        DocumentsRefusal::PersonIsIn { .. } | DocumentsRefusal::CursorNotKnown { .. } => {
            format!("{} It stays: go on without that.", refusal.text())
        }
        DocumentsRefusal::BadName { .. }
        | DocumentsRefusal::NoSuchDocument { .. }
        | DocumentsRefusal::BlockNotShown { .. }
        | DocumentsRefusal::OutsideTheBlock { .. }
        | DocumentsRefusal::NotReadYet { .. }
        | DocumentsRefusal::DefinitionChanged
        | DocumentsRefusal::GroupClosed { .. }
        | DocumentsRefusal::NothingToUndo
        | DocumentsRefusal::NothingToRedo
        | DocumentsRefusal::NothingToGoBackTo { .. }
        | DocumentsRefusal::NowhereToMove { .. }
        | DocumentsRefusal::NothingUnderIt { .. }
        | DocumentsRefusal::KeptAsItIs { .. }
        | DocumentsRefusal::NotShownThere { .. } => refusal.text(),
    }
}
