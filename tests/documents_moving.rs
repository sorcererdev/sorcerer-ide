//! Moving a block with all that is under it, and taking that back (section 4 of the design "One buffer of blocks for work
//! with agents").

mod support;

use proptest::prelude::*;
use proptest::test_runner::{Config, RngSeed};
use sorcerer_ide::documents::commands::make_block::MadeBy;
use sorcerer_ide::documents::{DocumentsRefusal, Place};
use support::document_core::{Core, FN_AT, FN_NOW, assert_turned};
use support::tree_core::TreeCore;
use support::{A_PATH, VERSION_A};

use sorcerer_ide::documents::Direction::{self, Down, In, Out, Up};

const TREE: &str = "a(b(c) d) e";

fn nowhere(tree: &TreeCore, letter: char, to: Direction) -> Result<(), DocumentsRefusal> {
    let block = tree.number(letter);
    Err(DocumentsRefusal::NowhereToMove { block, to })
}

#[test]
fn a_block_goes_with_all_that_is_under_it() {
    for (letter, to, after) in [
        ('d', Up, "a(d b(c)) e"),
        ('b', Down, "a(d b(c)) e"),
        ('b', Out, "a(d) b(c) e"),
        ('c', Out, "a(b c d) e"),
        ('d', Out, "a(b(c)) d e"),
        ('d', In, "a(b(c d)) e"),
        ('e', In, "a(b(c) d e)"),
        ('e', Up, "e a(b(c) d)"),
        ('a', Down, "e a(b(c) d)"),
    ] {
        let tree = TreeCore::of(TREE);

        tree.moves(letter, to).unwrap();

        assert_eq!(tree.shows(), after, "{letter} {to:?}");
        assert_eq!(tree.lists_told().len(), 1, "one list is told");
        let number = tree.number(letter).0;
        assert_turned(&tree.core.undo(), &[number], &[]);
        assert_eq!(tree.shows(), TREE, "{letter} {to:?} undone");
        assert_turned(&tree.core.redo(), &[number], &[]);
        assert_eq!(tree.shows(), after, "{letter} {to:?} redone");
        tree.core.undo();
        assert_eq!(tree.shows(), TREE);
    }
}

#[test]
fn where_there_is_no_place_nothing_moves() {
    let tree = TreeCore::of(TREE);
    for (letter, to) in [
        ('a', Up),
        ('b', Up),
        ('d', Down),
        ('e', Down),
        ('a', Out),
        ('b', In),
        ('a', In),
        ('c', In),
    ] {
        assert_eq!(
            tree.moves(letter, to),
            nowhere(&tree, letter, to),
            "{letter} {to:?}"
        );
    }
    assert_eq!(tree.shows(), TREE);
    assert!(tree.lists_told().is_empty());
    assert!(tree.core.try_to_undo().is_err(), "it is no step");
}

#[test]
fn a_list_has_each_block_in_full_that_has_another_depth() {
    let tree = TreeCore::of(TREE);

    tree.moves('b', Out).unwrap();
    assert_eq!(tree.lists_told(), [("adbce".to_string(), "bc".to_string())]);
    tree.moves('b', Up).unwrap();
    assert_eq!(tree.lists_told(), [("bcade".to_string(), String::new())]);
}

/// An undo that put the block back by its line in the list would leave the answer under another one.
#[test]
fn an_answer_that_comes_between_a_move_and_its_undo_stays_with_its_question() {
    let tree = TreeCore::of("a(b c) d");
    tree.moves('b', Out).unwrap();
    tree.makes('x', Place::LastUnder(tree.number('b')), MadeBy::Itself);
    assert_eq!(tree.shows(), "a(c) b(x) d");

    tree.core.undo();
    assert_eq!(tree.shows(), "a(b(x) c) d");
    tree.core.redo();
    assert_eq!(tree.shows(), "a(c) b(x) d");
}

#[test]
fn a_new_block_is_as_deep_as_its_place_says() {
    let tree = TreeCore::of(TREE);
    let b = tree.number('b');

    tree.makes('x', Place::LastUnder(b), MadeBy::ThePerson);
    assert_eq!(tree.shows(), "a(b(c x) d) e");
    tree.makes('y', Place::Behind(b), MadeBy::ThePerson);
    assert_eq!(tree.shows(), "a(b(c x) y d) e");
}

/// What was taken out comes back under the block that it was under, whatever was made there meanwhile.
#[test]
fn what_is_away_keeps_its_place_as_another_is_made_there() {
    let tree = TreeCore::of("a(b(c)) d(e) f");
    tree.takes_out('d');
    tree.makes('x', Place::LastUnder(tree.number('a')), MadeBy::Itself);

    tree.core.undo();

    assert_eq!(tree.shows(), "a(b(c) x) d(e) f");
}

/// `d` is away between `b` and `x`, and is less deep than `x` is since that went in under `a`.
#[test]
fn a_block_that_is_away_ends_no_run() {
    let tree = TreeCore::of("a(b) d x");
    tree.takes_out('d');
    tree.moves('x', In).unwrap();
    assert_eq!(tree.shows(), "a(b x)");

    tree.makes('m', Place::Behind(tree.number('a')), MadeBy::ThePerson);
    assert_eq!(tree.shows(), "a(b x) m");

    for before in ["a(b x)", "a(b) x", "a(b) d x"] {
        tree.core.undo();
        assert_eq!(tree.shows(), before);
    }
}

/// An answer is no step, so no undo takes it back before the block comes back that was there when it was not.
#[test]
fn what_was_taken_out_comes_back_where_it_stood_whatever_was_answered_since() {
    for (tree, out, moved, to, asked, after) in [
        ("a(b(c) d) e", 'd', 'c', Out, 'b', "a(b(c x) d) e"),
        ("a(b) g h", 'h', 'g', In, 'a', "a(b x) g h"),
    ] {
        let tree = TreeCore::of(tree);
        tree.takes_out(out);
        tree.moves(moved, to).unwrap();
        tree.makes('x', Place::LastUnder(tree.number(asked)), MadeBy::Itself);

        tree.core.undo();
        tree.core.undo();

        assert_eq!(tree.shows(), after);
    }
}

/// The note `n` is undone with its answer `x`, and both are back where they were, above the answer that came meanwhile.
#[test]
fn a_block_that_is_made_again_comes_back_with_its_answer() {
    let tree = TreeCore::of("a(b) c");
    tree.makes('n', Place::Behind(tree.number('b')), MadeBy::ThePerson);
    tree.makes('x', Place::LastUnder(tree.number('n')), MadeBy::Itself);
    tree.core.undo();
    assert_eq!(tree.shows(), "a(b) c");
    tree.makes('m', Place::LastUnder(tree.number('a')), MadeBy::Itself);

    tree.core.redo();

    assert_eq!(tree.shows(), "a(b n(x) m) c");
}

/// A block of the code has no role, and is at no depth.
#[test]
fn a_block_of_the_code_goes_up_and_down_and_in_no_other() {
    let core = Core::over(A_PATH, VERSION_A);
    core.add(A_PATH, FN_AT);
    core.add(A_PATH, FN_NOW);

    core.try_to_move(2, Up).unwrap();
    assert_eq!(core.order(), [2, 1]);
    for to in [In, Out] {
        assert!(core.try_to_move(1, to).is_err());
    }
    core.undo();
    assert_eq!(core.order(), [1, 2]);
}

#[derive(Clone, Debug)]
enum What {
    Moves(usize, Direction),
    TakesOut(usize),
    /// A person makes one, or an answer comes.
    Makes(usize, bool),
    Undoes,
    Redoes,
}

fn what() -> impl Strategy<Value = What> {
    let direction = prop::sample::select(vec![Up, Down, In, Out]);
    prop_oneof![
        5 => (0usize..40, direction).prop_map(|(at, to)| What::Moves(at, to)),
        2 => (0usize..40).prop_map(What::TakesOut),
        2 => (0usize..40, any::<bool>()).prop_map(|(at, by_a_person)| What::Makes(at, by_a_person)),
        3 => Just(What::Undoes),
        2 => Just(What::Redoes),
    ]
}

/// Steps by chance on a tree, and what it held before and after each, to compare each undo and redo with.
struct ByChance {
    tree: TreeCore,
    /// What is held on either side of each step that can be undone, the newest last. An answer that came since is in neither.
    made: Vec<(Vec<Listed>, Vec<Listed>)>,
    undone: Vec<(Vec<Listed>, Vec<Listed>)>,
    next_letter: char,
}

/// A block and the one that it is under.
type Listed = (char, Option<char>);

impl ByChance {
    fn of(tree: &str) -> ByChance {
        ByChance {
            tree: TreeCore::of(tree),
            made: Vec::new(),
            undone: Vec::new(),
            next_letter: 'k',
        }
    }

    fn does(&mut self, what: &What) {
        match what {
            What::Moves(at, to) => self.moves(*at, *to),
            What::TakesOut(at) => self.step(*at, |tree, letter| {
                tree.takes_out(letter);
                true
            }),
            What::Makes(at, by_a_person) => self.makes(*at, *by_a_person),
            What::Undoes => self.undoes(),
            What::Redoes => self.redoes(),
        }
    }

    fn letter(&self, at: usize) -> Option<char> {
        let shown = self.letters();
        (!shown.is_empty()).then(|| shown[at % shown.len()])
    }

    fn letters(&self) -> Vec<char> {
        let shown = self.tree.shows();
        shown.chars().filter(|it| it.is_alphabetic()).collect()
    }

    fn step(&mut self, at: usize, does: impl FnOnce(&TreeCore, char) -> bool) {
        let Some(letter) = self.letter(at) else {
            return;
        };
        let before = self.listed();
        if does(&self.tree, letter) {
            self.made.push((before, self.listed()));
            self.undone.clear();
        }
    }

    fn moves(&mut self, at: usize, to: Direction) {
        let parents = self.tree.parents();
        self.step(at, |tree, letter| {
            let has_moved = tree.moves(letter, to).is_ok();
            let mut expected = parents;
            expected.insert(letter, tree.parents()[&letter]);
            assert_eq!(
                tree.parents(),
                expected,
                "only {letter} is under another one"
            );
            has_moved
        });
    }

    fn makes(&mut self, at: usize, by_a_person: bool) {
        let new = self.next_letter;
        if new > 'z' {
            return;
        }
        self.next_letter = char::from(new as u8 + 1);
        let mut expected = self.tree.parents();
        if by_a_person {
            self.step(at, |tree, letter| {
                expected.insert(new, expected[&letter]);
                tree.makes(new, Place::Behind(tree.number(letter)), MadeBy::ThePerson);
                assert_eq!(tree.parents(), expected, "{new} behind {letter}");
                true
            });
        } else if let Some(letter) = self.letter(at) {
            expected.insert(new, Some(letter));
            let under = Place::LastUnder(self.tree.number(letter));
            self.tree.makes(new, under, MadeBy::Itself);
            assert_eq!(self.tree.parents(), expected, "{new} under {letter}");
        }
    }

    fn undoes(&mut self) {
        let has_undone = self.tree.core.try_to_undo().is_ok();
        let Some((before, after)) = self.made.pop() else {
            return assert!(!has_undone);
        };
        assert!(has_undone);
        self.is_now(&before);
        self.undone.push((before, after));
    }

    fn redoes(&mut self) {
        let has_redone = self.tree.core.try_to_redo().is_ok();
        let Some((before, after)) = self.undone.pop() else {
            return assert!(!has_redone);
        };
        assert!(has_redone);
        self.is_now(&after);
        self.made.push((before, after));
    }

    /// Each block that was there then is under the same one and in the same order. Only an answer may have come since.
    fn is_now(&self, expected: &[Listed]) {
        let was_there = |listed: &Listed| expected.iter().any(|(letter, _)| *letter == listed.0);
        let now: Vec<Listed> = self.listed().into_iter().filter(was_there).collect();
        assert_eq!(now, expected, "of {}", self.tree.shows());
    }

    fn listed(&self) -> Vec<Listed> {
        let parents = self.tree.parents();
        let letters = self.letters().into_iter();
        letters.map(|letter| (letter, parents[&letter])).collect()
    }
}

/// The same steps in every run.
fn config() -> Config {
    Config {
        cases: 256,
        rng_seed: RngSeed::Fixed(20_261_231),
        failure_persistence: None,
        ..Config::default()
    }
}

proptest! {
    #![proptest_config(config())]

    /// No move has another block under another one, and each undo and redo gives what was there, with what is away among it.
    #[test]
    fn steps_by_chance_are_undone_and_redone(steps in prop::collection::vec(what(), 1..30)) {
        let mut by_chance = ByChance::of("a(b(c) d(e f)) g h(i)");
        for step in &steps {
            by_chance.does(step);
        }
    }
}
