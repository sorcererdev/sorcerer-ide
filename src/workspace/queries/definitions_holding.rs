//! The `definitions_holding` query of the workspace feature: the smallest definition around each of some pairs of
//! lines of a file.

use crate::kernel::hash::Version;
use crate::workspace::internals::domain::definition::Definition;
use crate::workspace::internals::domain::file_path::FilePath;
use crate::workspace::internals::domain::open_file::SettledFile;
use crate::workspace::internals::domain::refusal::Refusal;
use crate::workspace::main::Workspace;
use crate::workspace::queries::definition_at::parsed_at;

/// What the caller asks `definitions_holding` for: what is around each of `lines` in the text of `file` that has the
/// `version`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DefinitionsHoldingRequest {
    pub file: FilePath,
    pub version: Version,
    /// Pairs of a first and a last line, counted from 1. The two may be the same.
    pub lines: Vec<(usize, usize)>,
}

/// The `definitions_holding` query: for each pair of lines, in order, the smallest definition whose own lines have
/// both, or `None` when there is none. The file is parsed once at most, however many pairs there are.
///
/// In version A of `src/platform/adapters/fixed_clock.rs` lines 36 to 36 are in `fn now`, lines 30 to 32 in the
/// `impl` around `at`, and lines 31 to 35 in no definition. What a definition is, and which lines are its own, is as for
/// `definition_at`.
///
/// Typed edits that wait are parsed in a copy, with no lock held. It is refused where `definition_at` is, and as
/// `NoSuchRange` when a line is not in the text or a pair has its last line first.
///
/// A query changes nothing and never calls a command.
pub fn definitions_holding(
    workspace: &Workspace,
    request: &DefinitionsHoldingRequest,
) -> Result<Vec<Option<Definition>>, Refusal> {
    let path = &request.file;
    let file = parsed_at(workspace, path, request.version, |file| {
        request.lines.iter().all(|lines| has_lines(file, *lines))
    })?;
    let facts = workspace.parser.line_facts(path);
    Ok(Definition::holding(&file, &request.lines, &facts))
}

fn has_lines(file: &SettledFile, (first, last): (usize, usize)) -> bool {
    let has = |line| file.text().start_of_line(line).is_some();
    first <= last && has(first) && has(last)
}
