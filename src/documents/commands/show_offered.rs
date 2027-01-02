//! The `show_offered` command of the documents feature: shows a person the code that an agent offered.

use crate::documents::commands::add_block::{followed_to, lines_to_add};
use crate::documents::commands::keep_documents::keep_documents;
use crate::documents::internals::domain::adding::{BlocksInside, Placed};
use crate::documents::internals::domain::block::BlockNumber;
use crate::documents::internals::domain::brought::Brought;
use crate::documents::internals::domain::document::{Document, Place};
use crate::documents::internals::domain::document_name::DocumentName;
use crate::documents::internals::domain::held_documents::Changed;
use crate::documents::internals::domain::offers::Offered;
use crate::documents::internals::domain::refusal::DocumentsRefusal;
use crate::documents::main::Documents;
use crate::documents::queries::document_text::blocks_now;
use crate::workspace::Refusal;
use crate::workspace::commands::open_lines::LinesOpened;
use crate::workspace::commands::open_marked::{OpenMarkedRequest, open_marked};
use crate::workspace::queries::still_as_read::{StillAsReadRequest, still_as_read};

/// What the caller asks `show_offered` to do: show each of `offered` in `document`, in that order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ShowOfferedRequest {
    pub document: DocumentName,
    pub offered: Vec<Offered>,
}

/// What the person sees now.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OfferedShown {
    /// The first place that is there, new or not. `None` where none is.
    pub first: Option<PlaceShown>,
    /// How many places could not be shown, as their file or their node is gone.
    pub gone: usize,
}

/// Where a place is that was offered: `now` of version A in block 2, which shows the whole file, is at line 35.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PlaceShown {
    pub block: BlockNumber,
    /// The first line of the place in its file as it is now, from 1. The block can begin above it.
    pub line: usize,
}

/// The `show_offered` command: shows what an agent offered, as the person asks. Each place is a block below the others, with
/// the agent's name and its reason.
///
/// 1. Open each file and find the node by its mark, before the documents' lock is taken, as that may read and parse it.
/// 2. Under that lock add one after the other, as `add_block` adds one. A place that is shown already stays where it is. What
///    is larger than a shown block takes its place, as a file does that the person opens.
/// 3. Put one `BlocksChanged` in line, and note it all as one step of the person. The next `undo` takes the blocks out, and
///    shows those again that made way.
///
/// With `at` shown as block 1, and `now` and `at` offered, `now` is block 2 and the first. Where nothing is new, nothing is
/// told and there is no step.
pub fn show_offered(
    documents: &Documents,
    request: &ShowOfferedRequest,
) -> Result<OfferedShown, DocumentsRefusal> {
    let offered = request.offered.iter();
    let opened: Vec<Result<LinesOpened, Refusal>> = offered
        .map(|offered| {
            // A key that waits has its turn between two files.
            std::thread::yield_now();
            lines_now(documents, offered)
        })
        .collect();
    let shown = documents.held.change(&request.document, |held| {
        with_all_that_is_there(documents, held, request, opened)
    })?;
    keep_documents(documents);
    Ok(shown)
}

/// The lines of the place in its file as that is now. The file is open from then on.
fn lines_now(documents: &Documents, offered: &Offered) -> Result<LinesOpened, Refusal> {
    match &offered.mark {
        Some(mark) => {
            let request = OpenMarkedRequest {
                file: &offered.file,
                mark,
            };
            open_marked(&documents.workspace, &request)
        }
        None => lines_to_add(&documents.workspace, &offered.file, None),
    }
}

fn with_all_that_is_there(
    documents: &Documents,
    held: &Document,
    request: &ShowOfferedRequest,
    opened: Vec<Result<LinesOpened, Refusal>>,
) -> Result<Changed<OfferedShown>, DocumentsRefusal> {
    let start = Showing {
        document: held.clone(),
        below: Place::Bottom,
        places: Vec::new(),
    };
    let places = request.offered.iter().zip(opened);
    let showing = places.fold(start, |showing, (offered, opened)| {
        let with_it = opened
            .and_then(|opened| still_there(documents, offered, opened))
            .map_err(DocumentsRefusal::from)
            .and_then(|opened| showing.with_one(documents, offered, &opened));
        with_it.unwrap_or(showing)
    });
    showing.in_one_step(documents, held, request)
}

/// The lines `opened`, or those that the place has by now where its file was changed since.
fn still_there(
    documents: &Documents,
    offered: &Offered,
    opened: LinesOpened,
) -> Result<LinesOpened, Refusal> {
    let as_read = StillAsReadRequest {
        file: &offered.file,
        read: &opened.text,
    };
    if still_as_read(&documents.workspace, &as_read)? {
        Ok(opened)
    } else {
        lines_now(documents, offered)
    }
}

/// A document on the way through the places.
struct Showing {
    document: Document,
    /// Where the next new block goes.
    below: Place,
    /// Each place that is there, with the block that showed it when its turn came.
    places: Vec<PlaceShown>,
}

impl Showing {
    fn with_one(
        &self,
        documents: &Documents,
        offered: &Offered,
        opened: &LinesOpened,
    ) -> Result<Showing, DocumentsRefusal> {
        let file = &offered.file;
        let last = opened.lines.last_change;
        let followed = followed_to(documents, &self.document, file, last)?;
        let placed = followed.with_block(
            file.clone(),
            opened.lines.clone(),
            &opened.text,
            self.below,
            BlocksInside::GoAway,
        )?;
        let (document, block, below) = match placed {
            Placed::New(document, number) => {
                let document = document.with_brought(number, &brought(offered));
                (document, number, Place::Below(number))
            }
            Placed::ShownAlready(number) => (followed, number, self.below),
        };
        let line = opened.lines.lines.0;
        let places = self.places.iter().copied();
        Ok(Showing {
            document,
            below,
            places: places.chain([PlaceShown { block, line }]).collect(),
        })
    }

    /// All of it as one list that is told and as one step. Neither where nothing is new.
    fn in_one_step(
        self,
        documents: &Documents,
        before: &Document,
        request: &ShowOfferedRequest,
    ) -> Result<Changed<OfferedShown>, DocumentsRefusal> {
        let shown_before = before.order();
        let shown_now = self.document.order();
        let is_there = |number: &BlockNumber| shown_now.contains(number);
        let outcome = OfferedShown {
            first: self.first_of(&shown_now),
            gone: request.offered.len() - self.places.len(),
        };
        let blocks = self.places.iter().map(|place| place.block);
        let new = blocks.filter(|number| !shown_before.contains(number));
        let mut new: Vec<BlockNumber> = new.filter(is_there).collect();
        new.dedup();
        if new.is_empty() {
            return Ok(Changed {
                document: self.document,
                tells: Vec::new(),
                outcome,
            });
        }
        let went = shown_before.iter().filter(|number| !is_there(number));
        let went = went.copied().collect();
        let (document, in_full) = blocks_now(documents, self.document, &new)?;
        Ok(Changed {
            tells: vec![document.list_changed(&request.document, in_full)],
            document: document.with_groups(|groups| groups.showed_offered(new, went)),
            outcome,
        })
    }

    /// The block that shows the first place. One that a larger place took the place of is shown by that one.
    fn first_of(&self, shown: &[BlockNumber]) -> Option<PlaceShown> {
        let first = *self.places.first()?;
        if shown.contains(&first.block) {
            return Some(first);
        }
        let stands_for_it = |number: &&BlockNumber| {
            let block = self.document.block(**number);
            block.is_ok_and(|block| block.stands_for().contains(&first.block))
        };
        let block = *shown.iter().find(stands_for_it)?;
        Some(PlaceShown { block, ..first })
    }
}

/// The agent's program is over, so it is known by its name alone.
fn brought(offered: &Offered) -> Brought {
    Brought {
        session: None,
        name: offered.by.clone(),
        why: offered.why.clone(),
    }
}
