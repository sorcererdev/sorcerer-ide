//! The `reject` command of the review feature: puts back what hunks stand for.

use std::collections::{BTreeMap, BTreeSet};

use crate::documents::commands::type_in_files::{TypeInFilesRequest, TypedInFiles, type_in_files};
use crate::documents::{DocumentName, DocumentsRefusal};
use crate::kernel::hex_start::HexStart;
use crate::review::commands::accept::still_as_seen;
use crate::review::internals::domain::held_review::Reviewed;
use crate::review::internals::domain::hunk::HunkNumber;
use crate::review::internals::domain::refusal::ReviewRefusal;
use crate::review::internals::domain::row::{Decided, RowSeen};
use crate::review::main::Review;
use crate::workspace::{Author, FilePath, LastChanges, Refusal, TextEdit, TimeOfTheVersion};

/// How often the edits are worked out, when somebody changes a file each time.
const TIMES: usize = 3;

/// What the caller asks `reject` to do: put back what the hunks of `rows` stand for, as one step of the history of
/// `document`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RejectRequest {
    pub document: DocumentName,
    pub rows: Vec<RowSeen>,
}

/// What became of the rows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Rejected {
    pub decided: Decided,
    /// What was typed to put the old lines back, or `None` when every row had changed.
    pub typed: Option<TypedInFiles>,
}

/// The hunks to reject, by their file.
type Chosen = BTreeMap<FilePath, BTreeSet<HunkNumber>>;

/// The `reject` command: puts the old lines of the hunks of `rows` in place of their new ones, in all their files, as one
/// edit of the person. One undo takes all of it back, and the hunks are there again.
///
/// A row that is not what the person has read any more is left as it is and named in `changed`, as in `accept`.
///
/// The review's lock is held until the hunks are out, so nobody follows the edit before it is known as a reject. When
/// somebody changes one of the files in between, nothing is typed, and it all begins again with that change: 3 times at
/// most, and then it is refused as `NotNow`.
pub fn reject(review: &Review, request: &RejectRequest) -> Result<Rejected, ReviewRefusal> {
    let mut reviewed = review.held.locked();
    for _ in 0..TIMES {
        let decided = still_as_seen(review, &mut reviewed, &request.rows);
        let chosen = hunks_by_file(&decided.done);
        if chosen.is_empty() {
            return Ok(Rejected {
                decided,
                typed: None,
            });
        }
        match typed_back(review, &reviewed, &request.document, &chosen) {
            Ok(typed) => {
                take_out(&mut reviewed, &chosen, &typed);
                return Ok(Rejected {
                    decided,
                    typed: Some(typed),
                });
            }
            Err(DocumentsRefusal::Workspace(Refusal::TextChanged { .. })) => {}
            Err(refusal) => return Err(ReviewRefusal::Documents(refusal)),
        }
    }
    Err(ReviewRefusal::NotNow)
}

fn hunks_by_file(rows: &[RowSeen]) -> Chosen {
    rows.iter().fold(Chosen::new(), |mut chosen, row| {
        let of_the_file = chosen.entry(row.file.clone()).or_default();
        of_the_file.extend(&row.hunks);
        chosen
    })
}

/// Types the old lines of the hunks `chosen`, unless one of their files has changed since the hunks were caught up.
fn typed_back(
    review: &Review,
    reviewed: &Reviewed,
    document: &DocumentName,
    chosen: &Chosen,
) -> Result<TypedInFiles, DocumentsRefusal> {
    let files = chosen.keys();
    let seen: LastChanges = files
        .map(|file| (file.clone(), reviewed.followed(file)))
        .collect();
    let edits = chosen
        .iter()
        .flat_map(|(file, hunks)| edits_in(reviewed, file, hunks));
    let request = TypeInFilesRequest {
        document: document.clone(),
        edits: edits.collect(),
        seen,
        author: Author::Person,
    };
    type_in_files(&review.documents, &request)
}

fn edits_in(reviewed: &Reviewed, file: &FilePath, chosen: &BTreeSet<HunkNumber>) -> Vec<TextEdit> {
    let Some(hunks) = reviewed.hunks_of(file) else {
        return Vec::new();
    };
    let version = HexStart::parse(&hunks.version().to_string());
    let version = version.expect("a version is written as 32 hex digits");
    let edits = hunks.edits_that_reject(chosen).into_iter();
    edits
        .map(|(range, text)| TextEdit {
            file: file.clone(),
            version: version.clone(),
            time: TimeOfTheVersion::Holding(hunks.followed()),
            range,
            text,
        })
        .collect()
}

fn take_out(reviewed: &mut Reviewed, chosen: &Chosen, typed: &TypedInFiles) {
    for edited in &typed.files {
        let change = edited
            .since
            .last()
            .expect("the last change is the one of the edit");
        reviewed.reject(&edited.file, &chosen[&edited.file], change);
    }
}
