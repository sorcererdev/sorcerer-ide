//! The `shrink_block` command of the documents feature: goes back from a whole file to the blocks that it took the
//! place of.

use crate::documents::commands::undo::find_and_keep;
use crate::documents::internals::domain::block::{BlockNow, BlockNumber};
use crate::documents::internals::domain::document::Document;
use crate::documents::internals::domain::document_name::DocumentName;
use crate::documents::internals::domain::held_documents::Changed;
use crate::documents::internals::domain::refusal::DocumentsRefusal;
use crate::documents::main::Documents;
use crate::documents::queries::document_text::with_a_file_read;
use crate::workspace::{FilePath, FileText};

/// The `shrink_block` command: shows the blocks that `block` took the place of again, and has `block` go away. It gives
/// those that came back, in the order of the document, top first.
///
/// `add_block` made block 3, a whole file, in the place of blocks 1 and 2, the functions `at` and `now` of it. This shows 1
/// and 2 again, each at its place in the list and with the text that it has by now. What was typed in the whole file outside
/// of them is seen no more, and the next `save_document` writes it all the same.
///
/// A block comes back by the rule of an undo. One that is lost, or that was left with nothing but blanks, stays away, so no
/// text is shown twice and none that is shown is hidden. Where none can be shown, the request is refused as
/// `NothingToGoBackTo`, and where the file cannot be read, with the reason of the workspace. `block` then stays.
///
/// It is no step of the history, as adding is none. The documents' lock is held from the reading of the file to the new
/// list. One `BlocksChanged` with the blocks that came back in full is put in line under it, and waits there for `tell`,
/// which the caller calls next. Then the nodes of the file are found again, as a block is not divided while it is away, and
/// the documents are kept.
pub fn shrink_block(
    documents: &Documents,
    document: &DocumentName,
    block: BlockNumber,
) -> Result<Vec<BlockNow>, DocumentsRefusal> {
    let shrunk = documents.held.change(document, |held| {
        with_the_smaller_ones(documents, document, held, block)
    })?;
    find_and_keep(documents, &[shrunk.file].into());
    Ok(shrunk.shown)
}

/// The blocks that came back, and their file.
struct Shrunk {
    shown: Vec<BlockNow>,
    file: FilePath,
}

/// The document `held`, whose name is `name`, with the blocks shown that `block` stands for, and what is told of that.
fn with_the_smaller_ones(
    documents: &Documents,
    name: &DocumentName,
    held: &Document,
    block: BlockNumber,
) -> Result<Changed<Shrunk>, DocumentsRefusal> {
    let file = held.block(block)?.file().clone();
    let (followed, text) = with_a_file_read(documents, held.clone(), &file);
    let text = text?;
    let turned = followed.with_those_it_stands_for(block, &text)?;
    let shown = shown_now(&turned.document, &turned.shown_top_first(), &text);
    Ok(Changed {
        tells: vec![turned.document.list_changed(name, shown.clone())],
        document: turned.document.closed_to_agents(),
        outcome: Shrunk { shown, file },
    })
}

/// The blocks `numbers` as they are in `text`, that of their file.
fn shown_now(document: &Document, numbers: &[BlockNumber], text: &FileText) -> Vec<BlockNow> {
    let blocks = numbers
        .iter()
        .filter_map(|number| document.block(*number).ok());
    blocks.map(|block| block.read_in(text)).collect()
}
