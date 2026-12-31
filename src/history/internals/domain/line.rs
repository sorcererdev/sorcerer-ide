//! The changes that wait to be kept, the oldest first, and how the keeping goes.

use std::collections::VecDeque;
use std::time::Duration;

use super::change_to_keep::{ChangeInLine, ReadyChange};

/// How many changes wait at most. Over that the oldest is lost: a store that cannot be written for days must not fill the
/// memory.
pub const MOST_IN_LINE: usize = 2_000;

/// How long the first wait after a try that failed is, and the longest that it doubles to.
const FIRST_WAIT: Duration = Duration::from_secs(1);
const LONGEST_WAIT: Duration = Duration::from_secs(60);

/// How often a change is tried that ends in a panic each time.
const MOST_PANICS: u32 = 3;

const TOO_MANY_WAIT: &str = "over 2,000 changes waited, and the oldest are lost";

/// The changes that wait to be kept. The first one is tried until it is kept or given up, always as the same change, so the
/// order is kept.
#[derive(Debug, Default)]
pub struct Line {
    waiting: VecDeque<Waiting>,
    next_place: u64,
    /// The tries since one ended well.
    failed: u32,
    /// How long to wait before the next try.
    pause: Option<Duration>,
    state: StateOfLine,
    /// Why the last change was not kept, since one was.
    why_not: Option<String>,
    oldest_lost: OldestLost,
}

/// The place of a change in the line, which no other change ever has. The first change of the line may have gone while it
/// was tried, and what is said of it then is of no other.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PlaceInLine(u64);

/// A change of the line as far as it is made ready.
#[derive(Clone, Debug)]
pub enum Stage {
    AsItCame(ChangeInLine),
    /// It was handed in, or was about to be. It is never made ready again.
    Ready(ReadyChange),
}

/// The change that is to be tried now.
#[derive(Clone, Debug)]
pub struct Next {
    pub place: PlaceInLine,
    pub stage: Stage,
    /// Each try before ended in a panic, and there were as many as there may be.
    pub is_past_trying: bool,
}

/// Whether the history is kept, as a person is told. What is equal needs no telling again.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum IsKept {
    /// No change was tried yet.
    NothingYet,
    Kept,
    /// `why` is such as `the disk is full`.
    NotKept {
        why: String,
    },
}

#[derive(Debug)]
struct Waiting {
    place: PlaceInLine,
    stage: Stage,
    /// The tries that began and of which nobody said how they ended.
    begun: u32,
}

#[derive(Debug, Default, PartialEq, Eq)]
enum StateOfLine {
    #[default]
    NothingKeptYet,
    Kept,
    /// Nothing is kept any more until the core starts again, and nothing waits.
    NoStore,
}

#[derive(Debug, Default, PartialEq, Eq)]
enum OldestLost {
    #[default]
    No,
    Yes,
}

impl Line {
    pub fn put(&mut self, changes: Vec<ChangeInLine>) {
        if self.state == StateOfLine::NoStore {
            return;
        }
        for change in changes {
            self.waiting.push_back(Waiting {
                place: PlaceInLine(self.next_place),
                stage: Stage::AsItCame(change),
                begun: 0,
            });
            self.next_place += 1;
        }
        while self.waiting.len() > MOST_IN_LINE {
            self.waiting.pop_front();
            self.oldest_lost = OldestLost::Yes;
        }
    }

    pub fn is_empty(&self) -> bool {
        self.waiting.is_empty()
    }

    pub fn has_no_store(&self) -> bool {
        self.state == StateOfLine::NoStore
    }

    /// The first change, which is tried from now on.
    pub fn take_up(&mut self) -> Option<Next> {
        let first = self.waiting.front_mut()?;
        let is_past_trying = first.begun == MOST_PANICS;
        first.begun += 1;
        Some(Next {
            place: first.place,
            stage: first.stage.clone(),
            is_past_trying,
        })
    }

    /// From now on the change at `place` is handed in as `ready`.
    pub fn is_ready(&mut self, place: PlaceInLine, ready: ReadyChange) {
        if let Some(first) = self.first_at(place) {
            first.stage = Stage::Ready(ready);
        }
    }

    pub fn is_kept(&mut self, place: PlaceInLine) {
        self.leaves(place);
        self.state = StateOfLine::Kept;
        self.why_not = None;
        self.oldest_lost = OldestLost::No;
    }

    /// The change at `place` goes, as it has nothing to keep or will never be kept.
    pub fn leaves(&mut self, place: PlaceInLine) {
        if self.first_at(place).is_some() {
            self.waiting.pop_front();
        }
        self.failed = 0;
        self.pause = None;
    }

    pub fn is_given_up(&mut self, place: PlaceInLine, why: String) {
        self.leaves(place);
        self.why_not = Some(why);
    }

    /// The change at `place` stays the first. Gives how long to wait before the next try: 1 s, then 2 s, 4 s and so on, up
    /// to a minute.
    pub fn is_to_be_tried_again(&mut self, place: PlaceInLine, why: String) -> Duration {
        if let Some(first) = self.first_at(place) {
            first.begun = 0;
        }
        let doubled = 2_u32.saturating_pow(self.failed);
        let wait = FIRST_WAIT.saturating_mul(doubled).min(LONGEST_WAIT);
        self.failed += 1;
        self.pause = Some(wait);
        self.why_not = Some(why);
        wait
    }

    pub fn store_is_lost(&mut self, why: String) {
        self.waiting.clear();
        self.pause = None;
        self.state = StateOfLine::NoStore;
        self.why_not = Some(why);
    }

    /// How long to wait before the next try. It is given once.
    pub fn take_pause(&mut self) -> Option<Duration> {
        self.pause.take()
    }

    /// That the oldest changes are lost is a part of the reason, so it is said once and not again with each one.
    pub fn is_it_kept(&self) -> IsKept {
        let lost = (self.oldest_lost == OldestLost::Yes).then_some(TOO_MANY_WAIT);
        let reasons: Vec<&str> = self.why_not.as_deref().into_iter().chain(lost).collect();
        match (reasons.is_empty(), &self.state) {
            (false, _) => IsKept::NotKept {
                why: reasons.join("; "),
            },
            (true, StateOfLine::NothingKeptYet) => IsKept::NothingYet,
            (true, _) => IsKept::Kept,
        }
    }

    fn first_at(&mut self, place: PlaceInLine) -> Option<&mut Waiting> {
        self.waiting
            .front_mut()
            .filter(|first| first.place == place)
    }
}
