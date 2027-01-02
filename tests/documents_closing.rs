//! A block is closed to its header: it is in every list with its text all the same, and what changes its text opens it.

mod support;

use std::collections::BTreeMap;

use proptest::prelude::*;
use proptest::test_runner::{Config, RngSeed};
use sorcerer_ide::documents::Shut::{self, Closed, Open};
use sorcerer_ide::documents::commands::make_block::MadeBy;
use sorcerer_ide::documents::{
    BlockNow, BlockNumber, Direction, DocumentEvent, DocumentsRefusal, InGroup, Place,
};
use support::document_core::{Core, FN_NOW, assert_turned};
use support::flat_core::{FlatCore, path_of};
use support::{A_PATH, VERSION_A, told};

const NOTES: &str = "text question answer/2 task code/4 code";

/// The notes with block `number` closed, which was told of.
fn with_closed(number: u64) -> FlatCore {
    let notes = FlatCore::of(NOTES);
    notes.closes(number);
    told(&notes.core.documents);
    notes
}

fn shut_of(notes: &FlatCore, number: u64) -> Shut {
    notes.core.block(number).shut
}

#[test]
fn any_block_of_the_notes_is_closed_and_is_in_the_list_with_its_text() {
    for number in 1..=6 {
        let notes = FlatCore::of(NOTES);

        notes.closes(number);

        assert_eq!(notes.shows(), [1, 2, 3, 4, 5, 6]);
        assert_eq!(shut_of(&notes, number), Closed);
        assert_eq!(notes.core.block(number).text, format!("{number}\n"));
        let list = (notes.shows(), vec![number]);
        assert_eq!(notes.lists_told(), [list]);
        notes.shuts(number, Open).unwrap();
        assert_eq!(shut_of(&notes, number), Open);
    }
}

#[test]
fn closing_it_twice_tells_nothing_and_no_undo_takes_it_back() {
    let notes = with_closed(2);

    notes.closes(2);

    assert!(notes.lists_told().is_empty());
    assert!(notes.core.try_to_undo().is_err());
}

#[test]
fn a_block_of_the_code_has_no_header_to_close_to() {
    let core = Core::over(A_PATH, VERSION_A);
    core.add(A_PATH, FN_NOW);
    let code = FlatCore { core };
    let block = BlockNumber(1);

    let refused = code.shuts(1, Closed);

    assert_eq!(refused, Err(DocumentsRefusal::HasNoRole { block }));
    let block = BlockNumber(9);
    let refused = code.shuts(9, Closed);
    assert_eq!(refused, Err(DocumentsRefusal::NoSuchBlock { block }));
}

#[test]
fn a_closed_block_is_saved_with_the_others() {
    let notes = FlatCore::of(NOTES);
    notes.core.type_in(1, 0..0, "x");
    notes.closes(1);

    assert!(notes.core.space_w().contains(&path_of(1)));
}

/// What was typed is taken back where the person sees it, and made again there too.
#[test]
fn an_undo_and_a_redo_of_what_was_typed_open_it() {
    let notes = FlatCore::of(NOTES);
    notes.core.type_in(1, 0..0, "x");
    notes.closes(1);
    told(&notes.core.documents);

    assert_turned(&notes.core.undo(), &[1], &[]);
    assert_eq!(shut_of(&notes, 1), Open);
    assert_eq!(notes.core.text(&path_of(1)), "1\n");
    assert_eq!(notes.lists_told(), [(notes.shows(), vec![1])]);

    notes.closes(1);
    assert_turned(&notes.core.redo(), &[1], &[]);
    assert_eq!(shut_of(&notes, 1), Open);
}

#[test]
fn a_closed_block_that_was_taken_out_or_moved_is_closed_all_the_while() {
    let notes = with_closed(2);

    notes.core.take_out(2);
    notes.core.undo();
    assert_eq!(shut_of(&notes, 2), Closed);

    notes.core.try_to_move(2, Direction::Up).unwrap();
    assert_eq!(shut_of(&notes, 2), Closed);
    notes.core.undo();
    assert_eq!(shut_of(&notes, 2), Closed);
    notes.core.redo();
    assert_eq!(shut_of(&notes, 2), Closed);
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

    /// Whether it has each block of the core's list, of the same question and as closed as there.
    fn is_as(&self, core: &Core) {
        let as_listed = |block: &BlockNow| (block.number, block.role.clone(), block.shut);
        let here = self.order.iter().map(|number| self.blocks.get(number));
        let here: Vec<_> = here.map(|block| block.map(as_listed)).collect();
        let there: Vec<_> = core.blocks().iter().map(as_listed).map(Some).collect();
        assert_eq!(here, there);
    }
}

#[derive(Clone, Debug)]
enum What {
    Shuts(usize, Shut),
    Moves(usize, Direction),
    TakesOut(usize),
    Types(usize),
    Makes(usize),
    IsAnswered(usize),
    Undoes,
    Redoes,
}

fn what() -> impl Strategy<Value = What> {
    let at = 0usize..20;
    let to = prop::sample::select(vec![Direction::Up, Direction::Down]);
    let shut = prop::sample::select(vec![Closed, Closed, Open]);
    prop_oneof![
        3 => (at.clone(), shut).prop_map(|(at, shut)| What::Shuts(at, shut)),
        2 => (at.clone(), to).prop_map(|(at, to)| What::Moves(at, to)),
        1 => at.clone().prop_map(What::TakesOut),
        1 => at.clone().prop_map(What::Types),
        1 => at.clone().prop_map(What::Makes),
        1 => at.prop_map(What::IsAnswered),
        3 => Just(What::Undoes),
        2 => Just(What::Redoes),
    ]
}

/// Does `what` to a shown block. What is refused changes nothing.
fn does(notes: &FlatCore, what: &What) {
    let blocks = notes.core.blocks();
    let number = |at: usize| blocks[at % blocks.len()].number.0;
    match what {
        What::Undoes => drop(notes.core.try_to_undo()),
        What::Redoes => drop(notes.core.try_to_redo()),
        _ if blocks.is_empty() => {}
        What::Shuts(at, shut) => notes.shuts(number(*at), *shut).unwrap(),
        What::Moves(at, to) => drop(notes.core.try_to_move(number(*at), *to)),
        What::TakesOut(at) => notes.core.take_out(number(*at)),
        What::Types(at) => {
            // An answer takes no text.
            let block = &blocks[at % blocks.len()];
            drop(notes.core.try_to_type(block, 0..0, "t", InGroup::New));
        }
        What::Makes(at) => {
            let place = Place::Behind(BlockNumber(number(*at)));
            notes.makes("question", place, MadeBy::ThePerson);
        }
        What::IsAnswered(at) => {
            let mut asked = blocks.iter().cycle().skip(at % blocks.len());
            let asked = asked.by_ref().take(blocks.len()).find(|block| {
                let role = block.role.as_ref();
                role.is_some_and(|role| role.kind.asking().is_some())
            });
            if let Some(asked) = asked {
                notes.is_answered(asked.number.0);
            }
        }
    }
}

/// The same steps in every run.
fn config() -> Config {
    Config {
        cases: 256,
        rng_seed: RngSeed::Fixed(20_270_101),
        failure_persistence: None,
        ..Config::default()
    }
}

proptest! {
    #![proptest_config(config())]

    /// A window never has to read the document again: each list has in full what it did not have.
    #[test]
    fn a_window_that_takes_the_lists_has_what_the_core_has(steps in prop::collection::vec(what(), 1..20)) {
        let notes = FlatCore::of(NOTES);
        let mut window = Window::of(&notes.core);
        for step in &steps {
            does(&notes, step);
            window.takes_what_is_told(&notes.core);
            window.is_as(&notes.core);
        }
    }
}
