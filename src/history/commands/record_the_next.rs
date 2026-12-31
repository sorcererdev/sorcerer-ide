//! The `record_the_next` command of the history feature: has the store keep the first change of the line.

use std::time::Duration;

use crate::history::internals::domain::change_to_keep::{ChangeInLine, ReadyChange};
use crate::history::internals::domain::line::{Next, PlaceInLine, Stage};
use crate::history::internals::domain::not_kept::NotKept;
use crate::history::main::History;
use crate::workspace::queries::by_the_rules_of_git::by_the_rules_of_git;
use crate::workspace::{FilePath, ToGit};

/// What became of the first change of the line.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Recorded {
    /// It is kept, or it had nothing that may be kept.
    Done,
    /// It is not kept. It stays the first, and `wait_for_a_change` waits this long before the next try.
    Waits(Duration),
    /// It is not kept and never will be.
    GivenUp {
        why: String,
    },
    NothingInLine,
}

/// The `record_the_next` command: hands the first change of the line to the store.
///
/// 1. The first time it is taken up, make it ready: leave out the files that Git ignores, the editor's own and those of
///    over 2 MB, draw its id and ask Git for the person. All of that is kept with it, so each try hands in the same.
/// 2. Hand it in. None of the feature's locks is held meanwhile, so nobody waits for the disk but the caller.
/// 3. One that is kept leaves the line. One that may be kept later stays the first, and what came after it waits. One that
///    is refused, or that ended in a panic three times, leaves the line, so that no bad change holds up the others.
///
/// A store that cannot be used before the core starts again takes the whole line with it.
///
/// For example: a save of `src/a.rs` with a full disk gives `Waits(1 s)`, then `Waits(2 s)`. The person makes room, and
/// the third try gives `Done`. The change has the time of the save.
pub fn record_the_next(history: &History) -> Recorded {
    let Some(next) = history.line.change(|line| line.take_up()) else {
        return Recorded::NothingInLine;
    };
    let place = next.place;
    if next.is_past_trying {
        return give_up(history, place, "it could not be written".to_string());
    }
    let Some(ready) = made_ready(history, next) else {
        history.line.change(|line| line.leaves(place));
        return Recorded::Done;
    };
    match history.versions.keep(&ready) {
        Ok(()) => {
            history.line.change(|line| line.is_kept(place));
            Recorded::Done
        }
        Err(NotKept::TryAgain { why }) => {
            let line = &history.line;
            Recorded::Waits(line.change(|line| line.is_to_be_tried_again(place, why)))
        }
        Err(NotKept::Refused { why }) => give_up(history, place, why),
        Err(NotKept::NoStore { why }) => {
            history.line.change(|line| line.store_is_lost(why.clone()));
            Recorded::GivenUp { why }
        }
    }
}

fn give_up(history: &History, place: PlaceInLine, why: String) -> Recorded {
    let given_up = why.clone();
    history
        .line
        .change(|line| line.is_given_up(place, given_up));
    Recorded::GivenUp { why }
}

/// The change as it is handed in at every try. `None` where no file of it may be kept.
fn made_ready(history: &History, next: Next) -> Option<ReadyChange> {
    let change = match next.stage {
        Stage::Ready(ready) => return Some(ready),
        Stage::AsItCame(change) => change,
    };
    let ready = made_ready_first(history, change)?;
    let kept_in_line = ready.clone();
    history
        .line
        .change(|line| line.is_ready(next.place, kept_in_line));
    Some(ready)
}

fn made_ready_first(history: &History, change: ChangeInLine) -> Option<ReadyChange> {
    let change = change.without(|file| is_never_kept(history, file))?;
    let id = history.random.sixteen();
    Some(ReadyChange::of(change, id, history.person.who_commits()))
}

/// The person's notes are never kept, whatever Git's rules say of them. Neither is a file that Git ignores, nor one of
/// which the rules cannot be told now: what is kept is there for good.
fn is_never_kept(history: &History, file: &FilePath) -> bool {
    file.is_the_editors_own() || by_the_rules_of_git(&history.workspace, file) != Ok(ToGit::Kept)
}
