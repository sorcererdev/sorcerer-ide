//! The `offer_blocks` command of the documents feature: keeps code that an agent offers to the person, and shows none.

use crate::documents::commands::add_blocks::{BlockToAdd, refuse_none_and_too_many};
use crate::documents::internals::domain::brought::AgentNamed;
use crate::documents::internals::domain::offers::{IsOffered, MOST_OFFERED, Offered};
use crate::documents::internals::domain::refusal::DocumentsRefusal;
use crate::documents::main::Documents;
use crate::workspace::queries::file_text::file_text;
use crate::workspace::queries::whole_lines::{WholeLinesRequest, whole_lines};
use crate::workspace::{FilePath, HeldNode, NodeMark, Refusal};

/// What the caller asks `offer_blocks` to do: keep `blocks` as what `agent` offers.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OfferBlocksRequest {
    pub agent: AgentNamed,
    pub blocks: Vec<BlockToAdd>,
}

/// What became of one of the places that were named.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OfferedOrNot {
    Offered(Offered),
    /// The agent had offered it before.
    OfferedAlready(Offered),
    Refused(DocumentsRefusal),
}

/// The `offer_blocks` command: keeps what an agent offers, until `take_offered` takes it. No document is changed, nobody is
/// told, and no file is held for it. It gives one answer for each place that was named, in that order.
///
/// Each place is kept once, and 20 of one agent at most: one more is refused as `TooManyOffered`. The whole call is refused
/// as that of `add_blocks` is.
///
/// Session 1 offers `now` of version A. It is lines 35 to 37, and the mark of `now`, by which it is found again.
pub fn offer_blocks(
    documents: &Documents,
    request: &OfferBlocksRequest,
) -> Result<Vec<OfferedOrNot>, DocumentsRefusal> {
    refuse_none_and_too_many(request.blocks.len())?;
    let named = request.blocks.iter();
    let answers = named.map(|asked| match read(documents, &request.agent, asked) {
        Ok(offered) => kept(documents, &request.agent, offered),
        Err(refusal) => OfferedOrNot::Refused(refusal.into()),
    });
    Ok(answers.collect())
}

fn kept(documents: &Documents, agent: &AgentNamed, offered: Offered) -> OfferedOrNot {
    match documents.offers.add(agent.session, &offered) {
        IsOffered::New => OfferedOrNot::Offered(offered),
        IsOffered::Already => OfferedOrNot::OfferedAlready(offered),
        IsOffered::OneTooMany => {
            OfferedOrNot::Refused(DocumentsRefusal::TooManyOffered { most: MOST_OFFERED })
        }
    }
}

fn read(documents: &Documents, agent: &AgentNamed, asked: &BlockToAdd) -> Result<Offered, Refusal> {
    let (mark, lines) = match &asked.node {
        Some(node) => lines_of(documents, &asked.file, node)?,
        None => (None, lines_of_all(documents, &asked.file)?),
    };
    Ok(Offered {
        file: asked.file.clone(),
        mark,
        lines,
        by: agent.name.clone(),
        why: asked.why.clone(),
    })
}

/// The lines of `node`, with its mark. The file's own node has none: it is the whole file.
fn lines_of(
    documents: &Documents,
    file: &FilePath,
    node: &HeldNode,
) -> Result<(Option<NodeMark>, (usize, usize)), Refusal> {
    let request = WholeLinesRequest {
        file: file.clone(),
        node: node.clone(),
    };
    let found = whole_lines(&documents.workspace, &request)?;
    Ok(((!found.whole_file).then_some(found.mark), found.lines))
}

fn lines_of_all(documents: &Documents, file: &FilePath) -> Result<(usize, usize), Refusal> {
    let text = file_text(&documents.workspace, file)?.text;
    Ok((1, text.lines().count().max(1)))
}
