//! The `record_the_next` command of the history feature: has the store keep the first change of the line.

use std::collections::BTreeSet;
use std::time::Duration;

use crate::history::internals::domain::change_to_keep::{ChangeInLine, FileOfAChange, ReadyChange};
use crate::history::internals::domain::left_out::LeftOut;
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
///    over 2 MB, draw its id and ask Git for the person. All of that is kept with it, so each try hands in the same. No text
///    goes in unless its own path may be kept, also not as what was there before: see `LeftOut`.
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
    let kept = match made_ready(history, next) {
        Ok(Some(ready)) => history.versions.keep(&ready),
        Ok(None) => {
            history.line.change(|line| line.leaves(place));
            return Recorded::Done;
        }
        Err(why) => Err(why),
    };
    match kept {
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

/// The change as it is handed in at every try. `None` where no file of it may be kept. An `Err` where the store cannot say
/// which files it has: then nothing is settled yet, and the next try begins here again.
fn made_ready(history: &History, next: Next) -> Result<Option<ReadyChange>, NotKept> {
    let change = match next.stage {
        Stage::Ready(ready) => return Ok(Some(ready)),
        Stage::AsItCame(change) => change,
    };
    let left_out_before = history.left_out();
    let stay_out = files_that_stay_out(history, &change, &left_out_before)?;
    let left_out_now = left_out_before.clone().after(&change, &stay_out);
    let goes_in = change.without(&stay_out, &left_out_before);
    let ready = goes_in.map(|change| {
        let id = history.random.sixteen();
        ReadyChange::of(change, id, history.person.who_commits())
    });
    history.is_left_out_now(left_out_now);
    if let Some(ready) = ready.clone() {
        history.line.change(|line| line.is_ready(next.place, ready));
    }
    Ok(ready)
}

fn files_that_stay_out(
    history: &History,
    change: &ChangeInLine,
    left_out_before: &LeftOut,
) -> Result<BTreeSet<FilePath>, NotKept> {
    let mut stay_out = BTreeSet::new();
    for one in &change.files {
        if stays_out(history, one, left_out_before)? {
            stay_out.insert(one.file.clone());
        }
    }
    Ok(stay_out)
}

/// Besides the files that are never kept, and those of over 2 MB, one stays out that went and that the store does not have:
/// it would only bring in the text that went. So does one that went and was left out before, for the same reason.
fn stays_out(
    history: &History,
    one: &FileOfAChange,
    left_out_before: &LeftOut,
) -> Result<bool, NotKept> {
    if one.is_too_long() || is_never_kept(history, &one.file) {
        return Ok(true);
    }
    let went = one.after.is_none();
    Ok(went && (left_out_before.has(&one.file) || !history.versions.has(&one.file)?))
}

/// The person's notes are never kept, whatever Git's rules say of them. Neither is a file that Git ignores, nor one of
/// which the rules cannot be told now: what is kept is there for good.
fn is_never_kept(history: &History, file: &FilePath) -> bool {
    file.is_the_editors_own() || by_the_rules_of_git(&history.workspace, file) != Ok(ToGit::Kept)
}
