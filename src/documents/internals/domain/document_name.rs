//! The name of a document, such as `main`.

use std::fmt;

use super::refusal::DocumentsRefusal;

/// The name of a document: 1 to 64 characters, each a small letter from `a` to `z`, a digit, `_`
/// or `-`. `main` and `notes_2-b` are names; `Main!` and the empty name are not.
///
/// ```
/// use sorcerer_ide::documents::DocumentName;
///
/// assert_eq!(DocumentName::new("main").unwrap().as_str(), "main");
/// assert!(DocumentName::new("Main!").is_err());
/// ```
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct DocumentName(String);

impl DocumentName {
    /// The longest name, in characters.
    pub const LONGEST: usize = 64;

    /// `name` as the name of a document, or `BadName` when it is empty, is over 64 characters
    /// long, or has a character other than `a` to `z`, `0` to `9`, `_` and `-`.
    pub fn new(name: &str) -> Result<DocumentName, DocumentsRefusal> {
        let fits = (1..=Self::LONGEST).contains(&name.len()) && name.chars().all(may_be_in_a_name);
        if fits {
            Ok(DocumentName(name.to_string()))
        } else {
            Err(DocumentsRefusal::BadName {
                name: name.to_string(),
            })
        }
    }

    /// The name of the one document there is for now: `main`.
    pub fn main() -> DocumentName {
        DocumentName("main".to_string())
    }

    /// The name as it was given: `main`.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// Whether `character` may stand in a name. Only ASCII may, so a name's length in bytes is its
/// length in characters.
fn may_be_in_a_name(character: char) -> bool {
    matches!(character, 'a'..='z' | '0'..='9' | '_' | '-')
}

impl fmt::Display for DocumentName {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.0)
    }
}
