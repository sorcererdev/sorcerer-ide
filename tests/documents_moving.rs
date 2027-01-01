//! Moving a block with the exchange that it is in, and taking that back (part 4 of the design "Flat notes"). Steps by chance at
//! the end show that no step takes an exchange apart.

mod support;

use std::collections::BTreeSet;

use proptest::prelude::*;
use proptest::test_runner::{Config, RngSeed};
use sorcerer_ide::documents::Direction::{self, Down, Up};
use sorcerer_ide::documents::commands::make_block::MadeBy;
use sorcerer_ide::documents::{BlockNumber, DocumentsRefusal, Place};
use support::document_core::{Core, FN_AT, FN_NOW, assert_turned};
use support::flat_core::FlatCore;
use support::{A_PATH, VERSION_A};

/// Two texts with two exchanges between them.
const NOTES: &str = "text question answer/2 question answer/4 text";

const PIECES: [&[u64]; 4] = [&[1], &[2, 3], &[4, 5], &[6]];

fn moves(notes: &FlatCore, number: u64, to: Direction) -> Result<(), DocumentsRefusal> {
    notes.core.try_to_move(number, to)
}

/// The pieces with the one at `at` taken to the place `to`.
fn with_it_at(at: usize, to: usize) -> Vec<u64> {
    let mut pieces = PIECES.to_vec();
    let it = pieces.remove(at);
    pieces.insert(to, it);
    pieces.concat()
}

#[test]
fn each_block_goes_to_both_ends_with_its_exchange_and_back() {
    for (at, piece) in PIECES.iter().enumerate() {
        for number in *piece {
            for (to, way) in [(Up, (0..at).rev().collect()), (Down, (at + 1..4).collect())] {
                let way: Vec<usize> = way;
                let notes = FlatCore::of(NOTES);

                for passed in &way {
                    moves(&notes, *number, to).unwrap();
                    assert_eq!(notes.shows(), with_it_at(at, *passed), "{number} {to:?}");
                    assert_eq!(notes.lists_told(), [(notes.shows(), vec![])]);
                }

                let block = BlockNumber(*number);
                let nowhere = DocumentsRefusal::NowhereToMove { block, to };
                assert_eq!(moves(&notes, *number, to), Err(nowhere));
                assert!(notes.lists_told().is_empty());
                for _ in &way {
                    assert_turned(&notes.core.undo(), &[*number], &[]);
                }
                assert_eq!(notes.shows(), [1, 2, 3, 4, 5, 6]);
                assert!(notes.core.try_to_undo().is_err(), "a refusal is no step");
            }
        }
    }
}

#[test]
fn a_redo_moves_it_again() {
    let notes = FlatCore::of(NOTES);
    moves(&notes, 3, Down).unwrap();
    notes.core.undo();

    assert_turned(&notes.core.redo(), &[3], &[]);

    assert_eq!(notes.shows(), [1, 4, 5, 2, 3, 6]);
}

/// An undo that put the block back by its line in the list would leave the answer with another question.
#[test]
fn an_answer_that_comes_between_a_move_and_its_undo_stays_with_its_question() {
    let notes = FlatCore::of("text question text");
    moves(&notes, 2, Up).unwrap();
    notes.is_answered(2);
    assert_eq!(notes.shows(), [2, 4, 1, 3]);

    notes.core.undo();
    assert_eq!(notes.shows(), [1, 2, 4, 3]);
    notes.core.redo();
    assert_eq!(notes.shows(), [2, 4, 1, 3]);
}

/// `2` is away right below `1`, and comes back below it.
#[test]
fn what_is_away_goes_along_with_what_it_stands_below() {
    let notes = FlatCore::of("text text text");
    notes.core.take_out(2);
    moves(&notes, 1, Down).unwrap();
    assert_eq!(notes.shows(), [3, 1]);

    notes.core.undo();
    notes.core.undo();

    assert_eq!(notes.shows(), [1, 2, 3]);
}

#[test]
fn what_a_person_makes_on_an_exchange_is_below_all_of_it() {
    for cursor_in in [2, 3] {
        let notes = FlatCore::of(NOTES);

        let place = Place::Behind(BlockNumber(cursor_in));
        notes.makes("text", place, MadeBy::ThePerson);

        assert_eq!(notes.shows(), [1, 2, 3, 7, 4, 5, 6]);
    }
}

#[test]
fn a_block_of_the_code_goes_up_and_down_too() {
    let core = Core::over(A_PATH, VERSION_A);
    core.add(A_PATH, FN_AT);
    core.add(A_PATH, FN_NOW);

    core.try_to_move(2, Up).unwrap();
    assert_eq!(core.order(), [2, 1]);
    core.undo();
    assert_eq!(core.order(), [1, 2]);
}

// --- Steps by chance ---

#[derive(Clone, Debug)]
enum What {
    Moves(usize, Direction),
    TakesOut(usize),
    Makes(usize, &'static str),
    /// An answer comes by itself, or code that a task changed.
    Comes(usize, &'static str),
    Clears,
    Undoes,
    Redoes,
}

fn what() -> impl Strategy<Value = What> {
    let at = 0usize..40;
    let to = prop::sample::select(vec![Up, Down]);
    let made = prop::sample::select(vec!["text", "question", "task", "code"]);
    let comes = prop::sample::select(vec!["answer", "code"]);
    prop_oneof![
        5 => (at.clone(), to).prop_map(|(at, to)| What::Moves(at, to)),
        3 => at.clone().prop_map(What::TakesOut),
        2 => (at.clone(), made).prop_map(|(at, word)| What::Makes(at, word)),
        3 => (at, comes).prop_map(|(at, kind)| What::Comes(at, kind)),
        1 => Just(What::Clears),
        4 => Just(What::Undoes),
        3 => Just(What::Redoes),
    ]
}

/// The notes, and what they showed on either side of each step that can be undone or redone, the newest last.
struct ByChance {
    notes: FlatCore,
    made: Vec<(Vec<u64>, Vec<u64>)>,
    undone: Vec<(Vec<u64>, Vec<u64>)>,
}

impl ByChance {
    fn does(&mut self, what: &What) {
        match what {
            What::Moves(at, to) => self.step(*at, |notes, number| {
                let _ = moves(notes, number, *to);
            }),
            What::TakesOut(at) => self.step(*at, |notes, number| notes.core.take_out(number)),
            What::Makes(at, word) => self.step(*at, |notes, number| {
                let place = Place::Behind(BlockNumber(number));
                notes.makes(word, place, MadeBy::ThePerson);
            }),
            What::Clears => self.step(0, |notes, _| notes.core.take_all_out()),
            What::Comes(at, kind) => self.comes(*at, kind),
            What::Undoes => self.undoes(),
            What::Redoes => self.redoes(),
        }
    }

    /// Does this to one of the shown blocks. Where the list is the same after it, it was refused and is no step.
    fn step(&mut self, at: usize, does: impl FnOnce(&FlatCore, u64)) {
        let before = self.notes.shows();
        if before.is_empty() {
            return;
        }
        does(&self.notes, before[at % before.len()]);
        let after = self.notes.shows();
        if after != before {
            self.made.push((before, after));
            self.undone.clear();
        }
    }

    fn comes(&self, at: usize, kind: &str) {
        let asked = self.notes.core.blocks().into_iter().filter(|block| {
            let role = block.role.as_ref();
            role.is_some_and(|role| role.kind.asking().is_some())
        });
        let asked: Vec<u64> = asked.map(|block| block.number.0).collect();
        if asked.is_empty() {
            return;
        }
        let asked = asked[at % asked.len()];
        let place = Place::Behind(BlockNumber(asked));
        let word = format!("{kind}/{asked}");
        self.notes.makes(&word, place, MadeBy::Itself);
    }

    fn undoes(&mut self) {
        let has_undone = self.notes.core.try_to_undo().is_ok();
        assert_eq!(has_undone, !self.made.is_empty());
        if let Some((before, after)) = self.made.pop() {
            self.is_now(&before);
            self.undone.push((before, after));
        }
    }

    fn redoes(&mut self) {
        let has_redone = self.notes.core.try_to_redo().is_ok();
        assert_eq!(has_redone, !self.undone.is_empty());
        if let Some((before, after)) = self.undone.pop() {
            self.is_now(&after);
            self.made.push((before, after));
        }
    }

    /// Each block that was there then is there, in the same order. Only what came by itself since may be there too.
    fn is_now(&self, expected: &[u64]) {
        let now = self.notes.shows().into_iter();
        let now: Vec<u64> = now.filter(|number| expected.contains(number)).collect();
        assert_eq!(now, expected, "of {:?}", self.notes.words());
    }

    /// Every exchange is in one piece and has the question or the task that it is of, and no block is there twice.
    fn is_whole(&self) {
        let blocks = self.notes.core.blocks();
        let heads = blocks.iter().map(|block| {
            let of = block.role.as_ref().and_then(|role| role.kind.of());
            of.unwrap_or(block.number)
        });
        let heads: Vec<BlockNumber> = heads.collect();
        let pieces: Vec<BlockNumber> = heads
            .chunk_by(|above, below| above == below)
            .map(|piece| piece[0])
            .collect();
        let words = self.notes.words();
        let different: BTreeSet<&BlockNumber> = pieces.iter().collect();
        assert_eq!(different.len(), pieces.len(), "in one piece: {words:?}");
        for head in pieces {
            let first = heads.iter().position(|it| *it == head).unwrap();
            assert_eq!(blocks[first].number, head, "it comes first: {words:?}");
        }
        let numbers = self.notes.shows().into_iter();
        let numbers: BTreeSet<u64> = numbers.collect();
        assert_eq!(numbers.len(), blocks.len(), "no block twice: {words:?}");
    }
}

/// The same steps in every run.
fn config() -> Config {
    Config {
        cases: 1_000,
        rng_seed: RngSeed::Fixed(20_270_101),
        failure_persistence: None,
        ..Config::default()
    }
}

proptest! {
    #![proptest_config(config())]

    #[test]
    fn no_step_takes_an_exchange_apart(steps in prop::collection::vec(what(), 1..=30)) {
        let mut by_chance = ByChance {
            notes: FlatCore::of("text question answer/2 task~ code/4 question~ answer text"),
            made: Vec::new(),
            undone: Vec::new(),
        };
        for step in &steps {
            by_chance.does(step);
            by_chance.is_whole();
        }
    }
}
