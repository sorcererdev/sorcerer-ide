//! Why the review feature refused a request.

use crate::documents::DocumentsRefusal;

/// Why nothing was rejected.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ReviewRefusal {
    /// A file was changed each of the 3 times that the edits were worked out. Asking again helps.
    NotNow,
    /// The edits were refused, as the workspace is closed, or there is no such document or no such file.
    Documents(DocumentsRefusal),
}

impl ReviewRefusal {
    /// The refusal in plain words, as a person reads it.
    pub fn text(&self) -> String {
        match self {
            ReviewRefusal::NotNow => {
                "the code is being changed at this moment: try again.".to_string()
            }
            ReviewRefusal::Documents(refusal) => refusal.text(),
        }
    }
}
