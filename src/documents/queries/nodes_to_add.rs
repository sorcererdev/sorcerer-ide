//! The `nodes_to_add` query of the documents feature: the nodes of a file that a person may add to a
//! document.

use crate::documents::internals::domain::block::BlockNumber;
use crate::documents::internals::domain::document::Document;
use crate::documents::internals::domain::document_name::DocumentName;
use crate::documents::internals::domain::refusal::DocumentsRefusal;
use crate::documents::main::Documents;
use crate::documents::queries::caught_up::caught_up;
use crate::workspace::queries::nodes_of_whole_lines::{NodesOfWholeLines, nodes_of_whole_lines};
use crate::workspace::{FilePath, LastChange, NodeLine, Refusal};

/// A node that a person may add to a document.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NodeToAdd {
    /// The node as `nodes` lists it, but that its `lines` are the whole lines that a block of it would
    /// show, the comments that lead it included.
    pub node: NodeLine,
    /// The block of the document that is in the way of this node, or `None` when it can be added. With
    /// more than one, the first from the top of the document.
    pub in_block: Option<BlockNumber>,
}

/// The `nodes_to_add` query: the file itself, and then every node of `file` that fills whole lines, to
/// any depth, in the order of the file, each marked with the block of `document` that shares a byte with
/// its lines. A lost block shares none, but for one of the whole file: that one is in the way of every node,
/// lost or not. The file's own row is marked with any block of the file, as the
/// whole file overlaps each. A file that does not parse gives its own row alone.
///
/// With `now` of version A as block 1, the file, the `impl` around `now` and `now` are marked with 1,
/// and `at` is not.
///
/// The workspace is asked for the nodes with the documents' lock free, as that may parse. The blocks are
/// then caught up with the file, without keeping that. When the file has changed again by then, the
/// lines of the nodes and of the blocks are of two texts, and it is refused as `TextChanged`: ask again.
pub fn nodes_to_add(
    documents: &Documents,
    document: &DocumentName,
    file: &FilePath,
) -> Result<Vec<NodeToAdd>, DocumentsRefusal> {
    let found = nodes_of_whole_lines(&documents.workspace, file)?;
    documents
        .held
        .read(document, |held| marked(documents, held, file, found))
}

/// The nodes `found` in `file`, each with the block of `document` that is in its way.
fn marked(
    documents: &Documents,
    document: &Document,
    file: &FilePath,
    found: NodesOfWholeLines,
) -> Result<Vec<NodeToAdd>, DocumentsRefusal> {
    let document = at_the_time_of(documents, document, file, found.last_change)?;
    let marked = found.nodes.into_iter().map(|(node, measured)| NodeToAdd {
        in_block: document.block_in_the_way_of(file, &measured),
        node: NodeLine {
            lines: measured.lines,
            ..node
        },
    });
    Ok(marked.collect())
}

/// A copy of `document` with its blocks of `file` where they are in the text that holds the changes up to
/// `last_change`. With no block of the file the workspace is not asked.
fn at_the_time_of(
    documents: &Documents,
    document: &Document,
    file: &FilePath,
    last_change: LastChange,
) -> Result<Document, DocumentsRefusal> {
    if !document.has_a_block_of(file) {
        return Ok(document.clone());
    }
    let now = caught_up(documents, document.clone(), file)?;
    if now.last_change != last_change {
        return Err(Refusal::TextChanged { file: file.clone() }.into());
    }
    Ok(now.document)
}
