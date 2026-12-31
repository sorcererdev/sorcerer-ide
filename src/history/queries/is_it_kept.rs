//! The `is_it_kept` query of the history feature: whether the history is kept now, and if not, why.

use crate::history::internals::domain::line::IsKept;
use crate::history::main::History;

/// The `is_it_kept` query: how the keeping went the last time, for a person who is to know when it fails.
///
/// With a full disk it is `NotKept` with the reason `the disk is full`, at the first try and at every one after it, so who
/// tells a person says it once, when the answer is another than before. Once a change is kept it is `Kept` again.
///
/// A query changes nothing and never calls a command, so it can run while a command is running.
pub fn is_it_kept(history: &History) -> IsKept {
    history.line.change(|line| line.is_it_kept())
}
