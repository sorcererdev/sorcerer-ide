//! The `definitions_of` query of the workspace feature: the definitions of one file, to find them by name.

use crate::workspace::internals::domain::file_path::FilePath;
use crate::workspace::internals::domain::listed_definition::ListedDefinition;
use crate::workspace::internals::domain::refusal::Refusal;
use crate::workspace::main::Workspace;
use crate::workspace::queries::file_settled::held_or_on_the_disk;

/// The `definitions_of` query: the definitions of a file, in its order, that have their lines to themselves. So each of
/// them can be added to a document.
///
/// Version A of `src/platform/adapters/fixed_clock.rs` gives `FixedClock`, the `impl`s, `at` and `now` among others, and
/// `now` is inside `FixedClock`. A file that does not parse, also as it was typed, gives none.
///
/// An open file is read as it is held, with its unsaved edits, and the disk is not looked at. Any other is read from the
/// disk and stays closed. A file of a language that has no definitions, such as JSON, is not even read. Refused as
/// `NoSuchFile` or `NotUtf8` when there is no text.
///
/// A query changes nothing and never calls a command, so it can run while a command is running.
pub fn definitions_of(
    workspace: &Workspace,
    file: &FilePath,
) -> Result<Vec<ListedDefinition>, Refusal> {
    let facts = workspace.parser.line_facts(file);
    if facts.definition_kinds.is_empty() {
        return Ok(Vec::new());
    }
    let in_nodes = held_or_on_the_disk(workspace, file)?;
    Ok(ListedDefinition::all_of(in_nodes.file(), &facts))
}
