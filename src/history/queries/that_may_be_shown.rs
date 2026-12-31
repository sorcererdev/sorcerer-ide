//! The `that_may_be_shown` query of the history feature: versions without those of a file that has no history now.

use std::collections::BTreeSet;

use crate::history::internals::domain::kept_version::{Before, KeptVersion};
use crate::history::main::History;
use crate::history::queries::is_never_kept::is_never_kept;
use crate::workspace::FilePath;

/// The `that_may_be_shown` query: those of `versions` that are not of a file which Git ignores now, or which is the
/// editor's own.
///
/// `src/a.rs` was `secret.env` before, and since then there is a rule for that: its versions from then are left out, and the
/// one after them goes on from what is not shown. Each path is judged once.
///
/// A query changes nothing and never calls a command.
pub(in crate::history) fn that_may_be_shown(
    history: &History,
    versions: Vec<KeptVersion>,
) -> Vec<KeptVersion> {
    let shown = paths_shown_of(history, &versions);
    let of_shown_files = versions
        .into_iter()
        .filter(|one| shown.contains(&one.is.file));
    of_shown_files
        .map(|one| KeptVersion {
            before: without_what_was_hidden(one.before, &shown),
            ..one
        })
        .collect()
}

fn without_what_was_hidden(before: Before, shown: &BTreeSet<FilePath>) -> Before {
    match before {
        Before::Version(from) if !shown.contains(&from.was.file) => Before::NotShown,
        before => before,
    }
}

fn paths_of(version: &KeptVersion) -> impl Iterator<Item = &FilePath> {
    let before = version.goes_on_from().map(|from| &from.was.file);
    std::iter::once(&version.is.file).chain(before)
}

fn paths_shown_of(history: &History, versions: &[KeptVersion]) -> BTreeSet<FilePath> {
    let paths: BTreeSet<&FilePath> = versions.iter().flat_map(paths_of).collect();
    let shown = paths
        .into_iter()
        .filter(|file| is_never_kept(history, file).is_none());
    shown.cloned().collect()
}
