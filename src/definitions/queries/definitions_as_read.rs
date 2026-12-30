//! The `definitions_as_read` query of the definitions feature: what is defined in a file that did not change since the
//! list was read.

use crate::definitions::main::Definitions;
use crate::workspace::queries::definitions_in::DefinitionsIn;
use crate::workspace::queries::file_mark::file_mark;
use crate::workspace::{FilePath, ListedDefinition};

/// The `definitions_as_read` query: what is defined in `file`, from the list as it was read last, so that a file of 2 MB
/// that did not change is not parsed again. It is what `definitions_in` of `workspace` would give.
///
/// `None` where the list cannot say: the file has another mark than when it was read, as after a key typed in it, or it was
/// not read yet, or Git ignores it. It is `None` too where no definition was found, as the list does not keep whether
/// the file was too long to be parsed. Whoever asks parses the file then.
///
/// It asks for the file's mark and reads no byte of it. A query changes nothing and never calls a command, so it can run
/// while a command is running.
pub fn definitions_as_read(definitions: &Definitions, file: &FilePath) -> Option<DefinitionsIn> {
    let repository = definitions.list.now().ok()?;
    let mark = file_mark(&definitions.workspace, file).ok()??;
    let read = repository.read_with(file, &mark)?;
    if !read.did_parse() {
        return Some(DefinitionsIn::DoesNotParse);
    }
    let listed: Vec<ListedDefinition> = read.definitions_listed().collect();
    (!listed.is_empty()).then_some(DefinitionsIn::Listed(listed))
}
