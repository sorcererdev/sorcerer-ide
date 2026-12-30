//! The `text_and_definitions` query of the workspace feature: the text of one file and its definitions, to find either.

use std::fmt::Write;

use crate::kernel::hash::Version;
use crate::kernel::text::Text;
use crate::workspace::internals::domain::file_path::FilePath;
use crate::workspace::internals::domain::listed_definition::ListedDefinition;
use crate::workspace::internals::domain::open_files::OpenFiles;
use crate::workspace::internals::domain::refusal::Refusal;
use crate::workspace::main::Workspace;
use crate::workspace::queries::definitions_in::{DefinitionsIn, definitions_of_the_text};
use crate::workspace::queries::file_now::text_of_a_file_not_open;

/// Which file to read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TextAndDefinitionsRequest {
    pub file: FilePath,
    /// The most bytes of a text that is parsed for its definitions. A longer one gives its text alone.
    pub longest_parsed: usize,
}

/// The text of a file and what is defined in it, all from one read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TextAndDefinitions {
    pub text: String,
    /// The version of `text`, which the nodes of `definitions` name too.
    pub version: Version,
    /// `None` where the text does not parse.
    pub definitions: Option<Vec<ListedDefinition>>,
}

/// The `text_and_definitions` query: the text of a file, and its definitions, in its order, that have their lines to
/// themselves. So each of them can be added to a document.
///
/// Version A of `src/platform/adapters/fixed_clock.rs` gives its 1,046 bytes, and `FixedClock`, the `impl`s, `at` and
/// `now` among others, where `now` is inside `FixedClock`. A file that does not parse, also as it was typed, gives its
/// text and `None`: nobody can say then what is defined in it. A language that has no definitions, such as JSON, and a
/// text that is too long are not even parsed, and have none.
///
/// An open file is read as it is held, with its unsaved edits, and the disk is not looked at. Any other is read from the
/// disk once and stays closed. Refused as `NoSuchFile` or `NotUtf8` when there is no text.
///
/// A query changes nothing and never calls a command, so it can run while a command is running.
pub fn text_and_definitions(
    workspace: &Workspace,
    request: &TextAndDefinitionsRequest,
) -> Result<TextAndDefinitions, Refusal> {
    let open = workspace.open.now()?;
    let text = match open.get(&request.file) {
        Some(held) => held.text().clone(),
        None => text_of_a_file_not_open(workspace, &request.file)?,
    };
    Ok(TextAndDefinitions {
        text: in_as_many_bytes(&text),
        version: text.version(),
        definitions: definitions_to_find(workspace, &open, request, text),
    })
}

/// The definitions in `text`, the text of the file now, as a search wants them: an empty list where there can be none,
/// and `None` where the text does not parse.
fn definitions_to_find(
    workspace: &Workspace,
    open: &OpenFiles,
    request: &TextAndDefinitionsRequest,
    text: Text,
) -> Option<Vec<ListedDefinition>> {
    let longest = request.longest_parsed;
    match definitions_of_the_text(workspace, open, &request.file, text, longest) {
        DefinitionsIn::Listed(definitions) => Some(definitions),
        DefinitionsIn::HasNone => Some(Vec::new()),
        DefinitionsIn::DoesNotParse => None,
    }
}

/// The text with no room to spare. Whoever lists a repository keeps the text of every file, and a string that grows as it
/// is written keeps room for more: 50 MB for 10,000 files of 10 KB.
fn in_as_many_bytes(text: &Text) -> String {
    let mut whole = String::with_capacity(text.len());
    write!(whole, "{text}").expect("a string takes all that is written to it");
    whole
}
