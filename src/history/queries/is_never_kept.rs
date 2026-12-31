//! The `is_never_kept` query of the history feature: whether a file has no history, whatever becomes of it.

use crate::history::main::History;
use crate::workspace::queries::by_the_rules_of_git::by_the_rules_of_git;
use crate::workspace::{FilePath, ToGit};

/// Why no version of a file is kept.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::history) enum NeverKept {
    /// It is in `.sorcerer-ide/`, as the person's notes are.
    IsTheEditorsOwn,
    GitIgnoresIt,
    /// Git's rules cannot be read now, and what is kept is there for good.
    RulesNotKnown,
}

/// The `is_never_kept` query: why no version of `file` is kept, and `None` where they are.
///
/// The person's notes have no history, whatever Git's rules say of them. With the rule `.env`, neither has `.env`. A text
/// that was kept before there was such a rule is not shown either: each path is judged by the rules of now.
///
/// A query changes nothing and never calls a command.
pub(in crate::history) fn is_never_kept(history: &History, file: &FilePath) -> Option<NeverKept> {
    if file.is_the_editors_own() {
        return Some(NeverKept::IsTheEditorsOwn);
    }
    match by_the_rules_of_git(&history.workspace, file) {
        Ok(ToGit::Kept) => None,
        Ok(ToGit::Ignored) => Some(NeverKept::GitIgnoresIt),
        Err(_) => Some(NeverKept::RulesNotKnown),
    }
}

impl NeverKept {
    /// It ends the title of an empty list.
    pub(in crate::history) fn text(self) -> &'static str {
        match self {
            NeverKept::IsTheEditorsOwn => "the editor's own files have no history",
            NeverKept::GitIgnoresIt => "Git ignores this file, so it has no history",
            NeverKept::RulesNotKnown => {
                "Git's rules cannot be read now, so nothing is shown of this file"
            }
        }
    }
}
