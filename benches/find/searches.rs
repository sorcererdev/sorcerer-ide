//! One search, over the socket.

use std::time::Duration;

use sorcerer_ide::protocol::commands::ask::ask;
use sorcerer_ide::protocol::main::Watched;
use sorcerer_ide::protocol::messages::{Answer, Request, WireFound, WireWhat};

use crate::harness::{Result, measure};
use crate::large_repository::ONLY_IN_THE_LAST;
use crate::running_core::{RunningCore, next_reply_on};

/// A person who types 20 letters in a second has each one's rows before the next.
const BUDGET: Duration = Duration::from_millis(50);

const RUNS: usize = 300;

/// What is typed: one letter that most names have, the first letters of two words, two words, and what nothing has.
const TYPED: [&str; 4] = ["e", "fc", "now clock", "zzqx"];

pub fn measure_all(core: &RunningCore) -> Vec<Result> {
    let watched = core.connection_to("main");
    [WireWhat::Definitions, WireWhat::Files]
        .into_iter()
        .flat_map(|what| TYPED.map(|typed| (what, typed)))
        .map(|(what, typed)| measure_one(&watched, what, typed))
        .collect()
}

/// The same for the lines of all files.
pub fn measure_lines(core: &RunningCore) -> Vec<Result> {
    let watched = core.connection_to("main");
    ["e", ONLY_IN_THE_LAST, "zzqx"]
        .map(|typed| measure_one(&watched, WireWhat::Lines, typed))
        .into()
}

fn measure_one(watched: &Watched, what: WireWhat, typed: &str) -> Result {
    let (rows, complete) = found(watched, what, typed);
    assert!(complete, "the repository is read");
    let name = format!("{what:?}, `{typed}`, {} rows", rows.len());
    measure(&name, BUDGET, RUNS, || (), |()| found(watched, what, typed))
}

/// The rows for `typed`, and whether the core had read the whole repository.
pub fn found(watched: &Watched, what: WireWhat, typed: &str) -> (Vec<WireFound>, bool) {
    let typed = typed.to_string();
    ask(watched, &Request::Find { what, typed }).expect("the request is written");
    let Answer::Found { rows, complete, .. } = next_reply_on(watched) else {
        panic!("expected what was found");
    };
    (rows, complete)
}
