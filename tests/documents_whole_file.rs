//! From the blocks of a file to the whole file and back: the whole file stands for the blocks that it took the place of,
//! and `shrink_block` shows them again. Every test but the last is over version A of `fixed_clock.rs`, where `at` is block
//! 1 and `now` is block 2.

mod support;

use std::ops::Range;

use proptest::prelude::*;
use proptest::sample::{Index, select};
use proptest::test_runner::{Config, RngSeed};
use sorcerer_ide::documents::{
    BlockNow, BlockNumber, BlockState, DocumentEvent, DocumentsRefusal, InGroup, Place,
};
use support::document_core::{
    Core, FN_AT, FN_NOW, IMPL_CLOCK, assert_turned, block_to_add, first_agent, numbers,
};
use support::{A_PATH, VERSION_A, one_above_the_other, places_of, told};

/// A second file, for a block between the two of version A.
const NOTES: &str = "notes.txt";

fn nothing_to_go_back_to(block: u64) -> Result<Vec<BlockNow>, DocumentsRefusal> {
    let block = BlockNumber(block);
    Err(DocumentsRefusal::NothingToGoBackTo { block })
}

/// Types `text` in block `number` before the first `mark` there.
fn type_before(core: &Core, number: u64, mark: &str, text: &str) {
    let at = core.block(number).text.find(mark).unwrap();
    core.type_in(number, at..at, text);
}

/// Takes all of `text` out of block `number`.
fn take_out_of(core: &Core, number: u64, text: &str) {
    let at = core.block(number).text.find(text).unwrap();
    core.type_in(number, at..at + text.len(), "");
}

// There and back

#[test]
fn the_whole_file_stands_for_the_blocks_it_took_the_place_of() {
    let core = Core::with_at_and_now();
    let before = core.blocks();

    let whole = core.show_the_whole_file(A_PATH);
    assert_eq!(core.shows(), [(whole, VERSION_A.to_string())]);
    let shown = core.shrink(whole);

    assert_eq!(numbers(&shown), [1, 2]);
    assert_eq!(shown, core.blocks());
    let texts = |blocks: &[BlockNow]| Vec::from_iter(blocks.iter().map(|it| it.text.clone()));
    assert_eq!(texts(&shown), texts(&before));
}

#[test]
fn shrinking_shows_them_again_each_at_its_place_and_the_file_goes() {
    let core = Core::over(A_PATH, VERSION_A);
    core.disk.write(NOTES, "one\n");
    core.add(A_PATH, FN_NOW);
    core.add(NOTES, "file");
    core.add(A_PATH, FN_AT);
    let whole = core.show_the_whole_file(A_PATH);
    assert_eq!(core.order(), [whole, 2]);
    told(&core.documents);

    let shown = core.shrink(whole);

    assert_eq!(numbers(&shown), [1, 3]);
    assert_eq!(core.order(), [1, 2, 3]);
    let [DocumentEvent::BlocksChanged { order, blocks, .. }] = &told(&core.documents)[..] else {
        panic!("one list is told");
    };
    assert_eq!(order, &[1, 2, 3].map(BlockNumber));
    assert_eq!(numbers(blocks), [1, 3]);

    let again = core.show_the_whole_file(A_PATH);
    assert_eq!(core.order(), [again, 2]);
    assert_eq!(numbers(&core.shrink(again)), [1, 3]);
}

/// The `impl` took the place of `now`, and the file that of the `impl`: each stands for what it covered itself.
#[test]
fn it_goes_back_one_step_at_a_time() {
    let core = Core::over(A_PATH, VERSION_A);
    core.add(A_PATH, FN_NOW);
    let around = core.add(A_PATH, IMPL_CLOCK);
    let whole = core.show_the_whole_file(A_PATH);

    assert_eq!(numbers(&core.shrink(whole)), [around]);
    assert_eq!(numbers(&core.shrink(around)), [1]);
}

// What was typed meanwhile

#[test]
fn what_was_typed_in_the_whole_file_is_in_the_block_that_came_back() {
    let core = Core::with_at_and_now();
    let whole = core.show_the_whole_file(A_PATH);
    type_before(&core, whole, "self.time", "/* here */ ");

    let shown = core.shrink(whole);

    assert!(shown[1].text.contains("/* here */ self.time"));
    assert!(!shown[0].text.contains("/* here */"));
    type_before(&core, 2, "self.time", "/* and */ ");
    core.undo();
    core.undo();
    assert_eq!(core.text(A_PATH), VERSION_A);
}

/// Two functions typed in place of one are two blocks: a block is divided once it is shown.
#[test]
fn a_block_that_became_two_definitions_comes_back_as_two_blocks() {
    let core = Core::with_at_and_now();
    let whole = core.show_the_whole_file(A_PATH);
    let last_line_of_now = "self.time\n    }";
    let in_now = core.block(whole).text.find(last_line_of_now).unwrap() + last_line_of_now.len();
    core.type_in(whole, in_now..in_now, "\n\n    fn later(&self) {}");
    core.settle(A_PATH);

    assert_eq!(numbers(&core.shrink(whole)), [1, 2]);

    let [_, now, later] = &core.blocks()[..] else {
        panic!("`now` is divided: {:?}", core.shows());
    };
    assert_eq!((now.number, &*now.first_line), (BlockNumber(2), FN_NOW));
    assert_eq!(later.first_line, "fn later(&self) {}");
}

#[test]
fn what_was_typed_outside_them_is_saved_with_the_document() {
    let core = Core::with_at_and_now();
    let whole = core.show_the_whole_file(A_PATH);
    core.type_in(whole, 0..0, "// first\n");

    let shown = core.shrink(whole);

    assert_eq!(numbers(&shown), [1, 2]);
    assert!(shown.iter().all(|block| !block.text.contains("// first")));
    assert_eq!(core.space_w(), [A_PATH]);
    assert!(core.disk.read(A_PATH).unwrap().starts_with("// first\n"));
}

// What stays away

#[test]
fn a_block_whose_node_went_stays_away_and_the_others_come() {
    let core = Core::with_at_and_now();
    let now = core.block(2).text;
    let whole = core.show_the_whole_file(A_PATH);
    take_out_of(&core, whole, &now);
    core.settle(A_PATH);

    let shown = core.shrink(whole);

    assert_eq!(numbers(&shown), [1]);
    assert_eq!(core.order(), [1]);
}

#[test]
fn with_none_to_show_it_is_refused_and_the_file_stays() {
    let core = Core::with_at_and_now();
    let texts = [core.block(1).text, core.block(2).text];
    let whole = core.show_the_whole_file(A_PATH);
    for text in &texts {
        take_out_of(&core, whole, text);
    }
    core.settle(A_PATH);
    let before = core.shows();
    told(&core.documents);

    assert_eq!(core.try_to_shrink(whole), nothing_to_go_back_to(whole));

    assert_eq!(core.shows(), before);
    assert!(told(&core.documents).is_empty());
}

#[test]
fn a_file_opened_whole_has_nothing_to_go_back_to() {
    let core = Core::over(A_PATH, VERSION_A);
    let whole = core.show_the_whole_file(A_PATH);

    assert_eq!(core.try_to_shrink(whole), nothing_to_go_back_to(whole));

    assert_eq!(core.order(), [whole]);
}

#[test]
fn a_block_that_is_not_shown_is_not_shrunk() {
    let core = Core::with_at_and_now();
    let whole = core.show_the_whole_file(A_PATH);
    core.shrink(whole);

    let block = BlockNumber(whole);
    let refused = Err(DocumentsRefusal::NoSuchBlock { block });
    assert_eq!(core.try_to_shrink(whole), refused);
}

// Saves and the history

#[test]
fn a_save_does_not_forget_a_block_that_is_stood_for() {
    let core = Core::with_at_and_now();
    let whole = core.show_the_whole_file(A_PATH);
    type_before(&core, whole, "self.time", "/* here */ ");
    core.space_w();
    core.space_w();

    assert_eq!(numbers(&core.shrink(whole)), [1, 2]);
}

#[test]
fn an_undo_of_before_brings_no_block_back_into_the_whole_file() {
    let core = Core::with_at_and_now();
    core.take_out(2);
    let whole = core.show_the_whole_file(A_PATH);

    assert_turned(&core.undo(), &[], &[2]);
    assert_eq!(core.order(), [whole]);

    assert_eq!(numbers(&core.shrink(whole)), [1]);
}

/// The redo would take `now` out, which the whole file shows. It waits until the way back has shown `now` again.
#[test]
fn a_redo_waits_while_the_whole_file_shows_what_it_takes_out() {
    let core = Core::with_at_and_now();
    core.take_out(2);
    core.undo();
    let whole = core.show_the_whole_file(A_PATH);

    assert_eq!(core.try_to_redo(), Err(DocumentsRefusal::NothingToRedo));
    assert_eq!(core.try_to_undo(), Err(DocumentsRefusal::NothingToUndo));
    assert_eq!(core.order(), [whole]);

    core.shrink(whole);
    assert_eq!(core.order(), [1, 2]);
    core.redo();
    assert_eq!(core.order(), [1]);
}

#[test]
fn taking_the_whole_file_out_and_back_keeps_what_it_stands_for() {
    let core = Core::with_at_and_now();
    let whole = core.show_the_whole_file(A_PATH);
    core.take_out(whole);
    core.space_w();
    core.add(A_PATH, IMPL_CLOCK);

    assert_turned(&core.undo(), &[whole], &[]);
    assert_eq!(core.order(), [whole]);

    let shown = numbers(&core.shrink(whole));
    assert_eq!(shown.len(), 2);
    assert_eq!(shown, core.order());
}

// Anything at all

const PATH: &str = "src/letters.rs";
const TEXT: &str = "// top\n\nfn a() {}\n\nimpl S {\n    fn b() {}\n\n    fn c() {\n        c();\n    }\n}\n\nfn d() {}\n";
const TYPED: [&str; 6] = ["", "\n", "x", "// c\n", "fn e() {}\n", "}"];

#[derive(Clone, Debug)]
enum Step {
    /// The whole file.
    Grow,
    /// Which of the blocks goes back to what it stands for.
    Shrink(Index),
    /// Any node of the file.
    Add(Index),
    TakeOut(Index),
    /// Which of the blocks, from where in it, how many bytes, and what is typed in their place.
    Type(Index, Index, usize, &'static str),
    /// An agent types a line at the start of a line of the file.
    AgentTypes(Index),
    /// An agent shows any two nodes of the file, or the whole of it.
    AgentAdds(Index, Index),
    AgentTakesOut(Index),
    Undo,
    Redo,
    Save,
    Settle,
}

fn step() -> impl Strategy<Value = Step> {
    let taken = prop_oneof![Just(0), 0..40_usize];
    prop_oneof![
        4 => Just(Step::Grow),
        5 => any::<Index>().prop_map(Step::Shrink),
        3 => any::<Index>().prop_map(Step::Add),
        2 => any::<Index>().prop_map(Step::TakeOut),
        5 => (any::<Index>(), any::<Index>(), taken, select(&TYPED[..]))
            .prop_map(|(block, at, taken, text)| Step::Type(block, at, taken, text)),
        1 => any::<Index>().prop_map(Step::AgentTypes),
        3 => (any::<Index>(), any::<Index>())
            .prop_map(|(first, second)| Step::AgentAdds(first, second)),
        2 => any::<Index>().prop_map(Step::AgentTakesOut),
        4 => Just(Step::Undo),
        2 => Just(Step::Redo),
        1 => Just(Step::Save),
        4 => Just(Step::Settle),
    ]
}

fn play(core: &Core, step: &Step) {
    let mut shown = core.blocks();
    shown.retain(|block| block.state == BlockState::Shown);
    match step {
        Step::Grow => drop(core.try_to_add(PATH, None, Place::Bottom)),
        Step::Add(node) => {
            let nodes = core.nodes(PATH);
            if !nodes.is_empty() {
                drop(core.try_to_add(PATH, Some(node.get(&nodes)), Place::Bottom));
            }
        }
        Step::Undo => drop(core.try_to_undo()),
        Step::Redo => drop(core.try_to_redo()),
        Step::Save => drop(core.space_w()),
        Step::Settle => core.settle(PATH),
        Step::AgentTypes(line) => {
            let text = core.text(PATH);
            let ends = text.match_indices('\n').map(|(at, _)| at + 1);
            let starts: Vec<usize> = [0].into_iter().chain(ends).collect();
            let at = *line.get(&starts);
            core.agent_types(PATH, at..at, "// agent\n");
        }
        Step::AgentAdds(first, second) => agent_adds_two(core, first, second),
        _ if shown.is_empty() => {}
        Step::TakeOut(block) => core.take_out(block.get(&shown).number.0),
        Step::AgentTakesOut(block) => {
            core.agent_takes_out(&[block.get(&shown).number.0]);
        }
        Step::Shrink(block) => shrink_one(core, block.get(&shown)),
        Step::Type(block, at, taken, text) => {
            let block = block.get(&shown);
            let start = at.index(block.text.len() + 1);
            let range: Range<usize> = start..block.text.len().min(start + taken);
            core.try_to_type(block, range, text, InGroup::New).unwrap();
        }
    }
}

/// Whatever an agent shows comes below all that was shown, and nothing of that goes.
fn agent_adds_two(core: &Core, first: &Index, second: &Index) {
    let nodes = core.nodes(PATH);
    if nodes.is_empty() {
        return;
    }
    let before = core.order();
    let named = [first, second].map(|node| block_to_add(PATH, Some(node.get(&nodes)), "is read"));
    core.try_to_add_as(&first_agent(), named.to_vec()).unwrap();
    assert!(core.order().starts_with(&before));
}

/// What came back is shown, the block is gone, and what was not in it is where it was. Refused, all stays.
fn shrink_one(core: &Core, block: &BlockNow) {
    let (before, text) = (core.order(), core.text(PATH));
    let number = block.number.0;
    match core.try_to_shrink(number) {
        Ok(shown) => {
            let order = core.order();
            assert!(!shown.is_empty() && !order.contains(&number));
            let mut others = before.into_iter().filter(|other| *other != number);
            assert!(others.all(|other| order.contains(&other)));
        }
        refused => {
            assert_eq!(refused, nothing_to_go_back_to(number));
            assert_eq!(core.order(), before);
        }
    }
    assert_eq!(core.text(PATH), text);
}

fn assert_no_text_is_shown_twice(core: &Core) {
    let text = core.text(PATH);
    let mut shown = core.blocks();
    shown.retain(|block| block.state == BlockState::Shown);
    for (at, one) in shown.iter().enumerate() {
        assert!(!places_of(&text, one).is_empty(), "{one:?} is not in it");
        for other in &shown[at + 1..] {
            assert!(
                one_above_the_other(&text, one, other) || one_above_the_other(&text, other, one),
                "{one:?} and {other:?} share a byte"
            );
        }
    }
}

fn config() -> Config {
    Config {
        rng_seed: RngSeed::Fixed(20_261_230),
        failure_persistence: None,
        ..Config::default()
    }
}

proptest! {
    #![proptest_config(config())]

    #[test]
    fn no_text_is_shown_twice_after_any_of_it(steps in prop::collection::vec(step(), 1..40)) {
        let core = Core::over(PATH, TEXT);
        core.add(PATH, "fn a() {}");
        core.add(PATH, "fn c() {");
        for step in &steps {
            play(&core, step);
            assert_no_text_is_shown_twice(&core);
        }
    }
}
