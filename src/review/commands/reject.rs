//! The `reject` command of the review feature: puts back what hunks stand for.

use std::collections::{BTreeMap, BTreeSet};

use crate::documents::commands::type_in_files::{TypeInFilesRequest, TypedInFiles, type_in_files};
use crate::documents::{DocumentName, DocumentsRefusal};
use crate::kernel::hex_start::HexStart;
use crate::review::commands::accept::still_as_seen;
use crate::review::internals::domain::held_review::{Reviewed, TurnedBackBy};
use crate::review::internals::domain::hunk::HunkNumber;
use crate::review::internals::domain::refusal::ReviewRefusal;
use crate::review::internals::domain::row::{Decided, RowSeen};
use crate::review::main::Review;
use crate::workspace::commands::bring_file_back::bring_file_back;
use crate::workspace::commands::create_file::CreateFileRequest;
use crate::workspace::commands::delete_file::{DeleteFileRequest, delete_file};
use crate::workspace::commands::rename_file::{RenameFileRequest, rename_file};
use crate::workspace::queries::nodes::{NodesRequest, nodes};
use crate::workspace::{
    Author, FilePath, HeldNode, LastChanges, Refusal, TextEdit, TimeOfTheVersion,
};

/// How often the edits are worked out, when somebody changes a file each time.
const TIMES: usize = 3;

/// What the caller asks `reject` to do: put back what the hunks of `rows` stand for, as one step of the history of
/// `document`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RejectRequest {
    pub document: DocumentName,
    pub rows: Vec<RowSeen>,
}

/// What became of the rows. Each is in one of the three.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Rejected {
    pub decided: Decided,
    /// The rows of whole files that could not be turned back, as when the old path of a renamed file is taken. They stay.
    pub refused: Vec<RowRefused>,
    /// What was typed to put the old lines back, or `None` when that was asked for no row.
    pub typed: Option<TypedInFiles>,
}

/// A row that could not be turned back, and why.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RowRefused {
    pub row: RowSeen,
    pub refusal: Refusal,
}

/// The hunks to reject, by their file.
type Chosen = BTreeMap<FilePath, BTreeSet<HunkNumber>>;

/// The `reject` command: puts the old lines of the hunks of `rows` in place of their new ones, in all their files, as one
/// edit of the person. One undo takes all of it back, and the hunks are there again.
///
/// A file that an agent made is deleted, one that it deleted is made again with the text it had, not saved, and one that
/// it renamed gets its path back. These act at once and are no step of the history: no undo takes them back. Their rows
/// go once the events of that were followed.
///
/// A row that is not what the person has read any more is left as it is and named in `changed`, as in `accept`.
///
/// The review's lock is held until the hunks are out, so nobody follows the edit before it is known as a reject. When
/// somebody changes one of the files in between, nothing is typed, and it all begins again with that change: 3 times at
/// most, and then it is refused as `NotNow`. The lock is free when a whole file is turned back, as that parses it.
pub fn reject(review: &Review, request: &RejectRequest) -> Result<Rejected, ReviewRefusal> {
    let TurnedBack {
        decided,
        typed,
        whole_files,
    } = lines_turned_back(review, request)?;
    let start = Rejected {
        decided,
        refused: Vec::new(),
        typed,
    };
    let turned = whole_files.into_iter().map(|(row, by)| {
        let turned = turn_a_file_back(review, &by);
        (row, turned)
    });
    Ok(turned.fold(start, |rejected, (row, turned)| match turned {
        Ok(()) => rejected,
        Err(refusal) => rejected.without(row, refusal),
    }))
}

impl Rejected {
    /// This once `row`, which counted as done, was refused. One whose text is another by now has changed.
    fn without(mut self, row: RowSeen, refusal: Refusal) -> Rejected {
        self.decided.done.retain(|done| *done != row);
        match refusal {
            Refusal::TextChanged { .. } => self.decided.changed.push(row),
            refusal => self.refused.push(RowRefused { row, refusal }),
        }
        self
    }
}

/// The rows once the lines of those that have some are turned back.
struct TurnedBack {
    decided: Decided,
    typed: Option<TypedInFiles>,
    /// The rows of whole files among those done, which are still to be turned back, each by this.
    whole_files: Vec<(RowSeen, TurnedBackBy)>,
}

fn lines_turned_back(
    review: &Review,
    request: &RejectRequest,
) -> Result<TurnedBack, ReviewRefusal> {
    let mut reviewed = review.held.locked();
    for _ in 0..TIMES {
        let decided = still_as_seen(review, &mut reviewed, &request.rows);
        let (whole_files, of_lines) = whole_files_apart(&reviewed, &decided.done);
        let chosen = hunks_by_file(&of_lines);
        if chosen.is_empty() {
            return Ok(TurnedBack {
                decided,
                typed: None,
                whole_files,
            });
        }
        match typed_back(review, &reviewed, &request.document, &chosen) {
            Ok(typed) => {
                take_out(&mut reviewed, &chosen, &typed);
                return Ok(TurnedBack {
                    decided,
                    typed: Some(typed),
                    whole_files,
                });
            }
            Err(DocumentsRefusal::Workspace(Refusal::TextChanged { .. })) => {}
            Err(refusal) => return Err(ReviewRefusal::Documents(refusal)),
        }
    }
    Err(ReviewRefusal::NotNow)
}

/// Those of `rows` that are of a whole file, with what turns each back, and the others.
fn whole_files_apart(
    reviewed: &Reviewed,
    rows: &[RowSeen],
) -> (Vec<(RowSeen, TurnedBackBy)>, Vec<RowSeen>) {
    let with_what_does_it = |row: &RowSeen| Some((row.clone(), reviewed.turned_back_by(row)?));
    let whole = rows.iter().filter_map(with_what_does_it).collect();
    let of_lines = rows
        .iter()
        .filter(|row| reviewed.turned_back_by(row).is_none());
    (whole, of_lines.cloned().collect())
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
    let version = whole_start(&hunks.text().version().to_string());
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

fn turn_a_file_back(review: &Review, by: &TurnedBackBy) -> Result<(), Refusal> {
    match by {
        TurnedBackBy::Deleting { file, text } => {
            let node = the_file_itself(review, file)?;
            if node.version != whole_start(&text.version().to_string()) {
                return Err(Refusal::TextChanged { file: file.clone() });
            }
            let request = DeleteFileRequest {
                file: file.clone(),
                node,
                author: Author::Person,
            };
            delete_file(&review.workspace, &request).map(drop)
        }
        TurnedBackBy::Making { file, text } => {
            let request = CreateFileRequest {
                file: file.clone(),
                text: text.to_string(),
                author: Author::Person,
            };
            bring_file_back(&review.workspace, &request).map(drop)
        }
        TurnedBackBy::Renaming { file, to } => {
            let request = RenameFileRequest {
                file: file.clone(),
                to: to.clone(),
                author: Author::Person,
            };
            rename_file(&review.workspace, &request).map(drop)
        }
    }
}

/// The node of the whole of `file`, with all digits of its version. A delete by it is refused once the file changed.
fn the_file_itself(review: &Review, file: &FilePath) -> Result<HeldNode, Refusal> {
    let request = NodesRequest {
        file: file.clone(),
        kind: Some("file".to_string()),
        lines: None,
    };
    let found = nodes(&review.workspace, &request)?;
    let id = found.lines.first().expect("every file has its own node").id;
    Ok(HeldNode {
        position: id.position,
        version: whole_start(&id.version.to_string()),
        hash: whole_start(&id.hash.to_string()),
    })
}

/// The start of a hash that has all its digits.
fn whole_start(digits: &str) -> HexStart {
    HexStart::parse(digits).expect("a hash is written as 32 hex digits")
}
