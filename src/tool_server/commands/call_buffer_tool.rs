//! The `call_buffer_tool` command of the tool server feature: calls one of the three tools that list and change what the
//! person's buffer shows. The buffer is the document `main`.

use std::collections::BTreeSet;

use crate::agents::queries::name_of_session::name_of_session;
use crate::agents::queries::was_started_here::was_started_here;
use crate::documents::commands::add_blocks::{
    AddBlocksRequest, AddedOrNot, BlockToAdd, add_blocks, refuse_none_and_too_many,
};
use crate::documents::commands::offer_blocks::{OfferBlocksRequest, OfferedOrNot, offer_blocks};
use crate::documents::commands::remove_blocks::{RemoveBlocksRequest, each_once, remove_blocks};
use crate::documents::queries::document_text::document_text;
use crate::documents::{
    AgentNamed, BlockNow, BlockNumber, DocumentName, DocumentsRefusal, Place, RemovedOrNot, WasCut,
    Why,
};
use crate::tool_server::main::ToolServer;
use crate::tool_server::queries::buffer_text::{BufferAnswer, Shown, ShownRow, WhyNotShown};
use crate::workspace::queries::by_the_rules_of_git::by_the_rules_of_git;
use crate::workspace::{Author, FilePath, Refusal, SessionNumber, ShortForm, ToGit};

/// What the caller asks `call_buffer_tool` to do, as session `session`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CallBufferToolRequest {
    pub session: SessionNumber,
    pub asked: AskedOfTheBuffer,
}

/// What an agent asks of the person's buffer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AskedOfTheBuffer {
    /// The tool `blocks`.
    List,
    /// The tool `add_blocks`.
    Show(Vec<CodeToShow>),
    /// The tool `remove_blocks`.
    TakeOut(Vec<BlockNumber>),
}

/// One definition or whole file as an agent named it. Nothing of it is checked yet, so that one which is wrong is
/// answered for itself and keeps none of the others away.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CodeToShow {
    pub file: String,
    /// The id of the node. `None` is the whole file.
    pub node: Option<String>,
    pub why: String,
}

/// The `call_buffer_tool` command: lists the person's buffer, shows code in it, or takes blocks out. No file is changed,
/// and no window is told by this thread: `wait_for_told` of the documents says so to the one that tells them.
///
/// It never leads out of the document `main`. A block there of a file that is no agent's to read is neither listed, counted
/// nor taken out, and no such file is shown: one of the editor's own, which is the person's, or one that Git ignores, which may
/// hold a secret. So is each file where Git's rules cannot be told.
///
/// Session 3, which said no name, shows `now` with the reason `reads the time`. The new block is the last one, and
/// says that `session 3` brought it.
///
/// An agent that was started in the editor changes nothing there, as the person is at work in it. What it names is offered: it
/// is kept for the question or the task that it works on (see `offer_blocks`). It takes no block out.
pub fn call_buffer_tool(tool_server: &ToolServer, request: &CallBufferToolRequest) -> BufferAnswer {
    let agent = agent_named(tool_server, request.session);
    let answered = match &request.asked {
        AskedOfTheBuffer::List => blocks_for_an_agent(tool_server).map(BufferAnswer::Listed),
        AskedOfTheBuffer::Show(named) => show(tool_server, agent, named),
        AskedOfTheBuffer::TakeOut(blocks) => take_out(tool_server, agent, blocks),
    };
    answered.unwrap_or_else(BufferAnswer::Refused)
}

fn agent_named(tool_server: &ToolServer, session: SessionNumber) -> AgentNamed {
    let name = name_of_session(&tool_server.agents, session);
    AgentNamed {
        session,
        name: name.unwrap_or_else(|| Author::Session(session).to_string()),
    }
}

/// The blocks of `main`, top first, of the files that an agent may read. Git's rules are asked once for each file.
fn blocks_for_an_agent(tool_server: &ToolServer) -> Result<Vec<BlockNow>, DocumentsRefusal> {
    let mut blocks = document_text(&tool_server.documents, &DocumentName::main())?.blocks;
    let files: BTreeSet<FilePath> = blocks.iter().map(|block| block.file.clone()).collect();
    let may_be_read = |file: &FilePath| {
        !file.is_the_editors_own()
            && by_the_rules_of_git(&tool_server.workspace, file) == Ok(ToGit::Kept)
    };
    let for_an_agent: BTreeSet<FilePath> = files.into_iter().filter(may_be_read).collect();
    blocks.retain(|block| for_an_agent.contains(&block.file));
    Ok(blocks)
}

/// Each that can be shown is added in one command, and each that cannot keeps its place in the answer. How many were
/// named is checked before anything else, those that are wrong counted too.
fn show(
    tool_server: &ToolServer,
    agent: AgentNamed,
    named: &[CodeToShow],
) -> Result<BufferAnswer, DocumentsRefusal> {
    refuse_none_and_too_many(named.len())?;
    let checked: Vec<Result<Checked, WhyNotShown>> = named
        .iter()
        .map(|code| checked(tool_server, code))
        .collect();
    let blocks: Vec<BlockToAdd> = checked
        .iter()
        .flatten()
        .map(|it| it.block.clone())
        .collect();
    if was_started_here(&tool_server.agents, agent.session) {
        let answers = offered(tool_server, agent, blocks)?;
        let rows = rows_in_the_order_named(named, checked, answers);
        return Ok(BufferAnswer::Offered(rows));
    }
    let answers = added(tool_server, agent, blocks)?;
    Ok(BufferAnswer::Shown {
        rows: rows_in_the_order_named(named, checked, answers),
        in_the_buffer: blocks_for_an_agent(tool_server)?.len(),
    })
}

/// What the documents answered for one of the places that could be asked for.
enum Answered {
    Added(Box<AddedOrNot>),
    Offered(OfferedOrNot),
}

fn added(
    tool_server: &ToolServer,
    agent: AgentNamed,
    blocks: Vec<BlockToAdd>,
) -> Result<Vec<Answered>, DocumentsRefusal> {
    if blocks.is_empty() {
        return Ok(Vec::new());
    }
    let request = AddBlocksRequest {
        document: DocumentName::main(),
        agent,
        blocks,
        place: Place::Bottom,
    };
    let answers = add_blocks(&tool_server.documents, &request)?;
    let answers = answers.into_iter().map(Box::new);
    Ok(answers.map(Answered::Added).collect())
}

fn offered(
    tool_server: &ToolServer,
    agent: AgentNamed,
    blocks: Vec<BlockToAdd>,
) -> Result<Vec<Answered>, DocumentsRefusal> {
    if blocks.is_empty() {
        return Ok(Vec::new());
    }
    let request = OfferBlocksRequest { agent, blocks };
    let answers = offer_blocks(&tool_server.documents, &request)?;
    Ok(answers.into_iter().map(Answered::Offered).collect())
}

/// One that may be shown, and whether its reason was cut.
struct Checked {
    block: BlockToAdd,
    why_was_cut: WasCut,
}

fn checked(tool_server: &ToolServer, code: &CodeToShow) -> Result<Checked, WhyNotShown> {
    let file = path_for_an_agent(&code.file)?;
    let node = match &code.node {
        Some(id) => Some(
            ShortForm::parse(id)
                .and_then(|form| form.held().ok())
                .ok_or(WhyNotShown::NotANodeId)?,
        ),
        None => None,
    };
    let (why, why_was_cut) = Why::read(&code.why)?;
    // Before the file is opened: the workspace holds each file that it has opened from then on.
    if by_the_rules_of_git(&tool_server.workspace, &file)? == ToGit::Ignored {
        return Err(WhyNotShown::Ignored);
    }
    Ok(Checked {
        block: BlockToAdd { file, node, why },
        why_was_cut,
    })
}

fn path_for_an_agent(given: &str) -> Result<FilePath, Refusal> {
    let path = FilePath::new(given)?;
    if path.is_the_editors_own() {
        return Err(Refusal::EditorsOwn { path });
    }
    Ok(path)
}

/// A row for each that was named. `answers` has one for each of those that were `checked` well, in the same order.
fn rows_in_the_order_named(
    named: &[CodeToShow],
    checked: Vec<Result<Checked, WhyNotShown>>,
    answers: Vec<Answered>,
) -> Vec<ShownRow> {
    let mut answers = answers.into_iter();
    let became = |checked: Result<Checked, WhyNotShown>| {
        let why_was_cut = checked?.why_was_cut;
        match answers.next() {
            Some(answered) => answered.became(why_was_cut),
            None => Err(DocumentsRefusal::NoBlocksNamed.into()),
        }
    };
    let outcomes: Vec<Result<Shown, WhyNotShown>> = checked.into_iter().map(became).collect();
    named
        .iter()
        .zip(outcomes)
        .map(|(code, became)| ShownRow {
            file: code.file.clone(),
            node: code.node.clone(),
            became,
        })
        .collect()
}

impl Answered {
    fn became(self, why_was_cut: WasCut) -> Result<Shown, WhyNotShown> {
        match self {
            Answered::Added(answer) => match *answer {
                AddedOrNot::Added(block) => Ok(Shown::Added { block, why_was_cut }),
                AddedOrNot::ShownAlready(block) => Ok(Shown::Already(block)),
                AddedOrNot::Refused(refusal) => Err(refusal.into()),
            },
            Answered::Offered(answer) => match answer {
                OfferedOrNot::Offered(place) => Ok(Shown::Offered { place, why_was_cut }),
                OfferedOrNot::OfferedAlready(place) => Ok(Shown::OfferedAlready(place)),
                OfferedOrNot::Refused(refusal) => Err(refusal.into()),
            },
        }
    }
}

/// Takes out those that an agent is told of. Any other is refused as one that is not there, so that nothing says that the
/// person has a block of, say, `.env`.
fn take_out(
    tool_server: &ToolServer,
    agent: AgentNamed,
    named: &[BlockNumber],
) -> Result<BufferAnswer, DocumentsRefusal> {
    if was_started_here(&tool_server.agents, agent.session) {
        return Err(DocumentsRefusal::OnlyThePerson);
    }
    refuse_none_and_too_many(named.len())?;
    let told_of: BTreeSet<BlockNumber> = blocks_for_an_agent(tool_server)?
        .iter()
        .map(|block| block.number)
        .collect();
    let named = each_once(named);
    let blocks: Vec<BlockNumber> = named
        .iter()
        .copied()
        .filter(|block| told_of.contains(block))
        .collect();
    let taken_out = if blocks.is_empty() {
        Vec::new()
    } else {
        let request = RemoveBlocksRequest {
            document: DocumentName::main(),
            agent,
            blocks,
        };
        remove_blocks(&tool_server.documents, &request)?
    };
    Ok(BufferAnswer::TakenOut {
        rows: answers_in_the_order_named(&named, &told_of, taken_out),
        in_the_buffer: blocks_for_an_agent(tool_server)?.len(),
    })
}

/// An answer for each of `named`. `taken_out` has those for the blocks that are `told_of`, in the same order.
fn answers_in_the_order_named(
    named: &[BlockNumber],
    told_of: &BTreeSet<BlockNumber>,
    taken_out: Vec<RemovedOrNot>,
) -> Vec<RemovedOrNot> {
    let mut taken_out = taken_out.into_iter();
    let answer = |block: &BlockNumber| {
        let of_the_command = told_of.contains(block).then(|| taken_out.next()).flatten();
        let block = *block;
        of_the_command.unwrap_or(RemovedOrNot::Refused(DocumentsRefusal::NoSuchBlock {
            block,
        }))
    };
    named.iter().map(answer).collect()
}
