//! A file's text as the window asks for it: the bytes, their version, the last change they hold, and
//! whether they are saved.

use crate::kernel::hash::Version;

use super::changes::ChangeNumber;
use super::open_file::OpenFile;

/// The whole text of a file as the workspace holds it now. Version A of
/// `src/platform/adapters/fixed_clock.rs` is 1,046 bytes with the version `5613ed51`, and
/// `unsaved` is false; after `at` is renamed through the editor, the text and its version are
/// the new ones and `unsaved` is true.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FileText {
    /// The text, exactly as the file holds it.
    pub text: String,
    /// The version of `text`: the one a node's id and `WholeLines` are measured in.
    pub version: Version,
    /// The number of the last change that `text` holds, or `None` when the file was never changed. A
    /// change of the disk that this look found has the number it gets once a command takes it in.
    pub last_change: Option<ChangeNumber>,
    /// Whether the text is not what the disk held when the workspace last looked.
    pub unsaved: bool,
}

impl FileText {
    /// The text of `file` now.
    pub fn of(file: &OpenFile) -> FileText {
        FileText {
            text: file.whole_text(),
            version: file.text().version(),
            last_change: file.changes.last_number(),
            unsaved: file.unsaved(),
        }
    }
}
