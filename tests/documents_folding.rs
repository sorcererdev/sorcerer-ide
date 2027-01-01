//! What is under a block is folded away: it is in no list that a window gets, and it is in the document all the same.
//!
//! In the trees a `+` is behind each block that is folded.

mod support;

use std::collections::BTreeMap;

use proptest::prelude::*;
use proptest::test_runner::{Config, RngSeed};
use sorcerer_ide::documents::Fold::{self, Folded, Open};
use sorcerer_ide::documents::commands::make_block::MadeBy;
use sorcerer_ide::documents::{
    BlockNow, BlockNumber, Direction, DocumentEvent, DocumentsRefusal, Place,
};
use support::document_core::{Core, FN_NOW, assert_turned};
use support::told;
use support::tree_core::{TreeCore, path_of};
use support::{A_PATH, VERSION_A};

const TREE: &str = "a(b(c) d) e";

/// The tree with `b` folded.
fn with_b_folded() -> TreeCore {
    let tree = TreeCore::of(TREE);
    tree.folds('b', Folded).unwrap();
    told(&tree.core.documents);
    tree
}

fn lists(expected: &[(&str, &str)]) -> Vec<(String, String)> {
    let owned = |(order, in_full): &(&str, &str)| (order.to_string(), in_full.to_string());
    expected.iter().map(owned).collect()
}

#[test]
fn what_is_under_a_folded_block_is_in_no_list_and_comes_back_in_full() {
    let tree = TreeCore::of(TREE);

    tree.folds('a', Folded).unwrap();
    assert_eq!(tree.shows(), "a+ e");
    assert_eq!(tree.holds(), TREE);
    assert_eq!(tree.lists_told(), lists(&[("ae", "a")]));

    tree.folds('a', Open).unwrap();
    assert_eq!(tree.shows(), TREE);
    assert_eq!(tree.lists_told(), lists(&[("abcde", "abcd")]));
}

#[test]
fn a_fold_inside_a_fold_stays() {
    let tree = with_b_folded();
    tree.folds('a', Folded).unwrap();
    assert_eq!(tree.shows(), "a+ e");

    tree.folds('a', Open).unwrap();

    assert_eq!(tree.shows(), "a(b+ d) e");
}

#[test]
fn a_block_with_nothing_under_it_is_not_folded() {
    let tree = TreeCore::of(TREE);
    for letter in ['c', 'd', 'e'] {
        let block = tree.number(letter);
        let refused = tree.folds(letter, Folded);
        assert_eq!(refused, Err(DocumentsRefusal::NothingUnderIt { block }));
    }
    let code = Core::over(A_PATH, VERSION_A);
    code.add(A_PATH, FN_NOW);
    assert!(tree.lists_told().is_empty());
    assert_eq!(code.blocks()[0].fold, Open);
}

#[test]
fn folding_what_is_folded_tells_nothing_and_no_undo_takes_a_fold_back() {
    let tree = with_b_folded();

    tree.folds('b', Folded).unwrap();

    assert!(tree.lists_told().is_empty());
    assert!(tree.core.try_to_undo().is_err());
}

#[test]
fn a_block_that_is_folded_away_is_saved_with_the_others() {
    let tree = TreeCore::of(TREE);
    let c = tree.number('c').0;
    tree.core.type_in(c, 0..0, "x");
    tree.folds('b', Folded).unwrap();

    assert!(tree.core.space_w().contains(&path_of('c')));
}

/// What was typed in `c` is taken back where the person sees it, and made again there too.
#[test]
fn an_undo_of_what_was_typed_opens_what_is_folded_over_it() {
    let tree = TreeCore::of(TREE);
    let c = tree.number('c').0;
    tree.core.type_in(c, 0..0, "x");
    tree.folds('b', Folded).unwrap();
    tree.folds('a', Folded).unwrap();
    told(&tree.core.documents);

    assert_turned(&tree.core.undo(), &[c], &[]);
    assert_eq!(tree.shows(), TREE);
    assert_eq!(tree.core.text(&path_of('c')), "c\n");
    assert_eq!(tree.lists_told()[0], lists(&[("abcde", "abcd")])[0]);

    tree.folds('b', Folded).unwrap();
    assert_turned(&tree.core.redo(), &[c], &[]);
    assert_eq!(tree.shows(), TREE);
}

#[test]
fn an_undo_shows_a_block_that_comes_back_under_a_folded_one() {
    let tree = TreeCore::of("a(b(c d)) e");
    tree.takes_out('c');
    tree.folds('b', Folded).unwrap();

    tree.core.undo();
    assert_eq!(tree.shows(), "a(b(c d)) e");

    tree.folds('b', Folded).unwrap();
    tree.core.redo();
    assert_eq!(tree.shows(), "a(b(d)) e", "it is seen that it goes");
}

/// The run went with its fold, and comes back with it.
#[test]
fn a_folded_block_that_was_taken_out_comes_back_folded() {
    let tree = with_b_folded();
    let b = tree.number('b').0;

    tree.takes_out('b');
    assert_eq!(tree.holds(), "a(d) e");
    assert_turned(&tree.core.undo(), &[b], &[]);

    assert_eq!(tree.shows(), "a(b+ d) e");
    assert_eq!(tree.holds(), TREE);
    tree.core.redo();
    assert_eq!(tree.holds(), "a(d) e");
}

#[test]
fn a_block_that_goes_in_under_a_folded_one_opens_it() {
    let tree = with_b_folded();

    tree.moves('d', Direction::In).unwrap();
    assert_eq!(tree.shows(), "a(b(c d)) e");
    assert_eq!(tree.lists_told(), lists(&[("abcde", "bcd")]));

    tree.folds('b', Folded).unwrap();
    assert_turned(&tree.core.undo(), &[tree.number('d').0], &[]);
    assert_eq!(tree.shows(), TREE);
}

#[test]
fn a_folded_block_is_moved_folded() {
    let tree = with_b_folded();

    tree.moves('b', Direction::Down).unwrap();
    assert_eq!(tree.shows(), "a(d b+) e");
    assert_eq!(tree.holds(), "a(d b(c)) e");

    tree.core.undo();
    assert_eq!(tree.shows(), "a(b+ d) e");
}

/// A person sees what they make. An answer comes by itself, and what is folded stays so.
#[test]
fn only_what_a_person_makes_opens_what_is_folded() {
    let tree = with_b_folded();

    let under_b = Place::LastUnder(tree.number('b'));
    tree.makes('x', under_b, MadeBy::Itself);
    assert_eq!(tree.shows(), "a(b+ d) e");
    assert_eq!(tree.holds(), "a(b(c x) d) e");
    assert_eq!(tree.lists_told(), lists(&[("abde", "")]));

    tree.makes('y', under_b, MadeBy::ThePerson);
    assert_eq!(tree.shows(), "a(b(c x y) d) e");
    assert_eq!(tree.lists_told(), lists(&[("abcxyde", "ybcx")]));
}

#[test]
fn a_block_that_is_taken_out_with_all_others_goes_folded_away_too() {
    let tree = with_b_folded();

    tree.core.take_all_out();

    assert_eq!(tree.holds(), "");
    tree.core.undo();
    assert_eq!(tree.shows(), "a(b+ d) e");
}

/// What a window has, which reads the document once and then only takes the lists that are told.
struct Window {
    blocks: BTreeMap<BlockNumber, BlockNow>,
    order: Vec<BlockNumber>,
}

impl Window {
    fn of(core: &Core) -> Window {
        let blocks = core.blocks();
        Window {
            order: blocks.iter().map(|block| block.number).collect(),
            blocks: blocks.into_iter().map(|it| (it.number, it)).collect(),
        }
    }

    /// Takes each list that was told. It forgets a block that is not in one.
    fn takes_what_is_told(&mut self, core: &Core) {
        for event in told(&core.documents) {
            let DocumentEvent::BlocksChanged { order, blocks, .. } = event else {
                continue;
            };
            let in_full = blocks.into_iter().map(|block| (block.number, block));
            self.blocks.extend(in_full);
            self.blocks.retain(|number, _| order.contains(number));
            self.order = order;
        }
    }

    /// Whether it has each block of the core's list, as deep and as folded as there.
    fn is_as(&self, core: &Core) {
        let as_listed = |block: &BlockNow| (block.number, block.role.clone(), block.fold);
        let here = self.order.iter().map(|number| self.blocks.get(number));
        let here: Vec<_> = here.map(|block| block.map(as_listed)).collect();
        let there: Vec<_> = core.blocks().iter().map(as_listed).map(Some).collect();
        assert_eq!(here, there);
    }
}

#[derive(Clone, Debug)]
enum What {
    Folds(usize, Fold),
    Moves(usize, Direction),
    TakesOut(usize),
    Types(usize),
    /// A person, or nobody, makes a block under this one.
    Makes(usize, bool),
    Undoes,
    Redoes,
}

fn what() -> impl Strategy<Value = What> {
    use Direction::{Down, In, Out, Up};
    let at = 0usize..20;
    let to = prop::sample::select(vec![Up, Down, In, Out]);
    let fold = prop::sample::select(vec![Folded, Folded, Open]);
    prop_oneof![
        3 => (at.clone(), fold).prop_map(|(at, fold)| What::Folds(at, fold)),
        2 => (at.clone(), to).prop_map(|(at, to)| What::Moves(at, to)),
        1 => at.clone().prop_map(What::TakesOut),
        1 => at.clone().prop_map(What::Types),
        2 => (at, any::<bool>()).prop_map(|(at, by_a_person)| What::Makes(at, by_a_person)),
        3 => Just(What::Undoes),
        2 => Just(What::Redoes),
    ]
}

/// Does `what` to a block that is in sight, as a person does. What is refused changes nothing.
fn does(tree: &TreeCore, what: &What, new: char) {
    let blocks = tree.core.blocks();
    let letter = |at: usize| tree.letter(blocks[at % blocks.len()].number);
    match what {
        What::Undoes => turns(tree, tree.core.try_to_undo().map(|undone| undone.shown)),
        What::Redoes => turns(tree, tree.core.try_to_redo().map(|redone| redone.shown)),
        _ if blocks.is_empty() => {}
        What::Folds(at, fold) => drop(tree.folds(letter(*at), *fold)),
        What::Moves(at, to) => {
            let block = letter(*at);
            if tree.moves(block, *to).is_ok() {
                is_in_sight(tree, tree.number(block));
            }
        }
        What::TakesOut(at) => tree.takes_out(letter(*at)),
        What::Types(at) => tree.core.type_in(tree.number(letter(*at)).0, 0..0, "t"),
        What::Makes(at, by_a_person) => {
            let under = Place::LastUnder(tree.number(letter(*at)));
            if *by_a_person {
                tree.makes(new, under, MadeBy::ThePerson);
                is_in_sight(tree, tree.number(new));
            } else {
                tree.makes(new, under, MadeBy::Itself);
            }
        }
    }
}

/// Whatever an undo says it shows is in sight.
fn turns(tree: &TreeCore, shown: Result<Vec<BlockNumber>, DocumentsRefusal>) {
    for block in shown.unwrap_or_default() {
        is_in_sight(tree, block);
    }
}

fn is_in_sight(tree: &TreeCore, block: BlockNumber) {
    assert!(
        tree.core.order().contains(&block.0),
        "{block:?} is in sight"
    );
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

    /// A window never has to read the document again: each list has in full what it did not have.
    #[test]
    fn a_window_that_takes_the_lists_has_what_the_core_has(steps in prop::collection::vec(what(), 1..20)) {
        let tree = TreeCore::of("a(b(c) d(f g)) h(i)");
        let mut window = Window::of(&tree.core);
        for (step, new) in steps.iter().zip('j'..='z') {
            does(&tree, step, new);
            window.takes_what_is_told(&tree.core);
            window.is_as(&tree.core);
        }
    }
}
