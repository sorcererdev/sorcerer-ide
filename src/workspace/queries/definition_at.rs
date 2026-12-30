//! The `definition_at` query of the workspace feature: the definition around a byte of a file.

use crate::kernel::hash::Version;
use crate::kernel::tree::Parse;
use crate::workspace::internals::domain::definition::Definition;
use crate::workspace::internals::domain::file_path::FilePath;
use crate::workspace::internals::domain::open_file::SettledFile;
use crate::workspace::internals::domain::refusal::Refusal;
use crate::workspace::main::Workspace;
use crate::workspace::queries::file_settled::file_settled;

/// What the caller asks `definition_at` for: what is around `byte` in the text of `file` that has the `version`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DefinitionAtRequest {
    pub file: FilePath,
    pub version: Version,
    pub byte: usize,
}

/// The `definition_at` query: the smallest definition around a byte of a file, or `None` when there is none, as in a
/// `use`, in a JSON file or in a file of a language with no grammar.
///
/// Byte 1,030 of version A of `src/platform/adapters/fixed_clock.rs`, in `self.time`, is in `fn now` on lines 35 to
/// 37. What a definition is in each language is in `LineFacts::definition_kinds`; `Definition::around` says whose
/// a line beside one is.
///
/// Typed edits that wait are parsed in a copy, with no lock held. Refused as `TextChanged` when the file has another
/// text by now, as `NoSuchRange` when the byte is not in the text, or is inside a character, and as `NotParsing` when
/// the text does not parse.
///
/// A query changes nothing and never calls a command.
pub fn definition_at(
    workspace: &Workspace,
    request: &DefinitionAtRequest,
) -> Result<Option<Definition>, Refusal> {
    let path = &request.file;
    let file = parsed_at(workspace, path, request.version, |file| {
        file.text().line_column(request.byte).is_ok()
    })?;
    let facts = workspace.parser.line_facts(path);
    Ok(Definition::around(&file, request.byte, &facts))
}

/// The file at `path` with the nodes of its text, for a question about a place in its text of `version`.
///
/// Refused as `TextChanged` when it has another text by now, as `NoSuchRange` when that text does not have the place,
/// and as `NotParsing` when it does not parse.
pub(in crate::workspace) fn parsed_at(
    workspace: &Workspace,
    path: &FilePath,
    version: Version,
    has_the_place: impl Fn(&SettledFile) -> bool,
) -> Result<SettledFile, Refusal> {
    let open = workspace.open.now()?;
    let file = file_settled(workspace, &open, path)?;
    if file.text().version() != version {
        return Err(Refusal::TextChanged { file: path.clone() });
    }
    if !has_the_place(&file) {
        return Err(Refusal::NoSuchRange { file: path.clone() });
    }
    refuse_one_opened_broken(path, &file)?;
    Ok(file)
}

/// A file that typed edits broke was refused before, with who typed them.
fn refuse_one_opened_broken(path: &FilePath, file: &SettledFile) -> Result<(), Refusal> {
    match file.tree().parse() {
        Parse::Clean => Ok(()),
        Parse::Broken => Err(Refusal::NotParsing {
            file: path.clone(),
            author: None,
        }),
    }
}
