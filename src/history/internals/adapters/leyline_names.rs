//! The definition names port over Leyline, which finds the definitions of what it keeps by the very same rules.
//!
//! It does no I/O and gives the same for the same text, so the tests use it too: there is no double.

use sorcerer_leyline_record::definitions_in;

use crate::history::internals::domain::named_parts::{NamedPart, TextInParts};
use crate::history::internals::ports::definition_names::DefinitionNames;
use crate::workspace::FilePath;

#[derive(Clone, Copy, Debug, Default)]
pub struct LeylineNames;

impl DefinitionNames for LeylineNames {
    fn in_parts(&self, file: &FilePath, text: String) -> TextInParts {
        let named = definitions_in(file.as_str(), text.as_bytes());
        let parts = named.into_iter().map(|part| NamedPart {
            name: part.name,
            kind: part.kind,
            bytes: part.bytes,
        });
        TextInParts {
            parts: parts.collect(),
            text,
        }
    }
}
