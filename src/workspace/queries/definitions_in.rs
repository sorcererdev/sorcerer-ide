//! The `definitions_in` query of the workspace feature: what is defined in one file, to list it below the file.

use crate::kernel::text::Text;
use crate::kernel::tree::Parse;
use crate::workspace::internals::domain::file_path::FilePath;
use crate::workspace::internals::domain::listed_definition::ListedDefinition;
use crate::workspace::internals::domain::open_file::OpenFile;
use crate::workspace::internals::domain::open_files::OpenFiles;
use crate::workspace::internals::domain::refusal::Refusal;
use crate::workspace::main::Workspace;
use crate::workspace::queries::file_mark::file_mark;
use crate::workspace::queries::file_now::{
    file_first_read, in_nodes, refuse_another_spelling, text_of_a_file_not_open,
};

/// What is defined in a file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DefinitionsIn {
    /// The definitions that have their lines to themselves, in the order of the file. There may be none.
    Listed(Vec<ListedDefinition>),
    /// Nobody can say what is defined in it now.
    DoesNotParse,
    /// Its language has no definitions, or it is too long to be parsed.
    HasNone,
}

/// The `definitions_in` query: what is defined in `file`, where a text of more than `longest_parsed` bytes is not parsed.
///
/// Version A of `src/platform/adapters/fixed_clock.rs` has `FixedClock`, the `impl`s, `at` and `now` listed. `package.json`
/// has none, and no byte of it is read. No more is read of a file that is too long.
///
/// An open file is listed as it is held, with its unsaved edits, and is not parsed again when it was parsed already. Any
/// other is read from the disk once and stays closed. Refused as `NoSuchFile` when no file is there, and as `NotUtf8` when
/// it has no text. A path through a link is refused whatever is there, as in every look.
///
/// A query changes nothing and never calls a command, so it can run while a command is running.
pub fn definitions_in(
    workspace: &Workspace,
    file: &FilePath,
    longest_parsed: usize,
) -> Result<DefinitionsIn, Refusal> {
    let open = workspace.open.now()?;
    if open.get(file).is_none() {
        // It comes before all else: a link out of the repository must not tell even whether a file is there.
        refuse_another_spelling(workspace, file)?;
    }
    let mark = file_mark(workspace, file)?;
    let mark = mark.ok_or_else(|| Refusal::NoSuchFile { file: file.clone() })?;
    if !has_a_language_with_definitions(workspace, file) || mark.length() > longest_parsed as u64 {
        return Ok(DefinitionsIn::HasNone);
    }
    let text = match open.get(file) {
        Some(held) => held.text().clone(),
        None => text_of_a_file_not_open(workspace, file)?,
    };
    Ok(definitions_of_the_text(
        workspace,
        &open,
        file,
        text,
        longest_parsed,
    ))
}

fn has_a_language_with_definitions(workspace: &Workspace, file: &FilePath) -> bool {
    let facts = workspace.parser.line_facts(file);
    !facts.definition_kinds.is_empty()
}

/// What is defined in `text`, the text of `file` now. A held file that was parsed already is not parsed again.
pub(in crate::workspace) fn definitions_of_the_text(
    workspace: &Workspace,
    open: &OpenFiles,
    file: &FilePath,
    text: Text,
    longest_parsed: usize,
) -> DefinitionsIn {
    if !has_a_language_with_definitions(workspace, file) || text.len() > longest_parsed {
        return DefinitionsIn::HasNone;
    }
    let now = match open.get(file) {
        Some(held) => OpenFile::clone(held),
        None => file_first_read(workspace, file, text, open.last_change(file)),
    };
    let in_nodes = in_nodes(workspace, file, now);
    let settled = in_nodes.file();
    match settled.tree().parse() {
        Parse::Clean => {
            let facts = workspace.parser.line_facts(file);
            DefinitionsIn::Listed(ListedDefinition::all_of(settled, &facts))
        }
        Parse::Broken => DefinitionsIn::DoesNotParse,
    }
}
