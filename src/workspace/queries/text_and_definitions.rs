//! The `text_and_definitions` query of the workspace feature: the text of one file and its definitions, to find either.

use std::fmt::Write;

use crate::kernel::hash::Version;
use crate::kernel::text::Text;
use crate::kernel::tree::Parse;
use crate::workspace::internals::domain::file_path::FilePath;
use crate::workspace::internals::domain::listed_definition::ListedDefinition;
use crate::workspace::internals::domain::open_file::OpenFile;
use crate::workspace::internals::domain::open_files::OpenFiles;
use crate::workspace::internals::domain::refusal::Refusal;
use crate::workspace::main::Workspace;
use crate::workspace::queries::file_now::{file_first_read, in_nodes, text_of_a_file_not_open};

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
        definitions: definitions_in(workspace, &open, request, text),
    })
}

/// The definitions in `text`, the text of the file now, or `None` where it does not parse. A held file that was parsed
/// already is not parsed again.
fn definitions_in(
    workspace: &Workspace,
    open: &OpenFiles,
    request: &TextAndDefinitionsRequest,
    text: Text,
) -> Option<Vec<ListedDefinition>> {
    let path = &request.file;
    let facts = workspace.parser.line_facts(path);
    if facts.definition_kinds.is_empty() || text.len() > request.longest_parsed {
        return Some(Vec::new());
    }
    let file = match open.get(path) {
        Some(held) => OpenFile::clone(held),
        None => file_first_read(workspace, path, text, open.last_change(path)),
    };
    let in_nodes = in_nodes(workspace, path, file);
    let file = in_nodes.file();
    match file.tree().parse() {
        Parse::Clean => Some(ListedDefinition::all_of(file, &facts)),
        Parse::Broken => None,
    }
}

/// The text with no room to spare. Whoever lists a repository keeps the text of every file, and a string that grows as it
/// is written keeps room for more: 50 MB for 10,000 files of 10 KB.
fn in_as_many_bytes(text: &Text) -> String {
    let mut whole = String::with_capacity(text.len());
    write!(whole, "{text}").expect("a string takes all that is written to it");
    whole
}
