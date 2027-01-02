//! Code that an agent offers is kept and shown to nobody. Once the person asks for it, it is shown as one step of theirs.

mod support;

use sorcerer_ide::documents::commands::offer_blocks::{
    OfferBlocksRequest, OfferedOrNot, offer_blocks,
};
use sorcerer_ide::documents::commands::show_offered::{
    PlaceShown, ShowOfferedRequest, show_offered,
};
use sorcerer_ide::documents::commands::take_offered::take_offered;
use sorcerer_ide::documents::{
    BlockNumber, DocumentName, DocumentsRefusal, MOST_OFFERED, Offered, Place,
};
use support::document_core::{
    Core, FN_AT, FN_NOW, IMPL_CLOCK, block_to_add, first_agent, second_agent,
};
use support::{A_PATH, VERSION_A};

const WHY: &str = "reads the time";

/// Version A with nothing shown.
fn empty() -> Core {
    Core::over(A_PATH, VERSION_A)
}

/// The first agent offers the definitions of version A with these first lines, or the whole file for `file`.
fn offers(core: &Core, first_lines: &[&str]) -> Vec<OfferedOrNot> {
    let blocks = first_lines.iter().map(|first_line| {
        let node = (*first_line != "file").then(|| core.node(A_PATH, first_line));
        block_to_add(A_PATH, node.as_ref(), WHY)
    });
    let request = OfferBlocksRequest {
        agent: first_agent(),
        blocks: blocks.collect(),
    };
    offer_blocks(&core.documents, &request).unwrap()
}

fn offered(core: &Core, first_lines: &[&str]) -> Vec<Offered> {
    offers(core, first_lines);
    take_offered(&core.documents, first_agent().session)
}

fn shows(core: &Core, offered: Vec<Offered>) -> (Option<BlockNumber>, usize) {
    let document = DocumentName::main();
    let request = ShowOfferedRequest { document, offered };
    let shown = show_offered(&core.documents, &request).unwrap();
    (shown.first.map(|first| first.block), shown.gone)
}

fn shown(first: Option<u64>, gone: usize) -> (Option<BlockNumber>, usize) {
    (first.map(BlockNumber), gone)
}

/// The block may show more than the place, so the line says where in the file that begins.
#[test]
fn the_line_of_the_first_place_is_told_also_in_a_block_of_the_whole_file() {
    for shows_the_file in [false, true] {
        let core = empty();
        if shows_the_file {
            core.try_to_add(A_PATH, None, Place::Bottom).unwrap();
        }
        let request = ShowOfferedRequest {
            document: DocumentName::main(),
            offered: offered(&core, &[FN_NOW]),
        };

        let shown = show_offered(&core.documents, &request).unwrap();

        let first = PlaceShown {
            block: BlockNumber(1),
            line: 35,
        };
        assert_eq!(shown.first, Some(first), "{shows_the_file}");
    }
}

fn first_lines(core: &Core) -> Vec<String> {
    let blocks = core.blocks().into_iter();
    blocks.map(|block| block.first_line).collect()
}

#[test]
fn an_offer_shows_nothing_and_is_taken_once() {
    let core = empty();

    let answers = offers(&core, &[FN_NOW, "file"]);

    assert!(
        answers
            .iter()
            .all(|it| matches!(it, OfferedOrNot::Offered(_)))
    );
    assert_eq!(core.order(), Vec::<u64>::new());
    assert_eq!(
        take_offered(&core.documents, second_agent().session),
        [],
        "each has its own"
    );
    let taken = take_offered(&core.documents, first_agent().session);
    let lines: Vec<(usize, usize)> = taken.iter().map(|it| it.lines).collect();
    assert_eq!(lines, [(35, 37), (1, 38)]);
    assert_eq!(taken[0].by, first_agent().name);
    assert_eq!(taken[0].why.as_str(), WHY);
    assert_eq!(take_offered(&core.documents, first_agent().session), []);
}

#[test]
fn a_place_is_offered_once() {
    let core = empty();

    let answers = offers(&core, &[FN_NOW, FN_NOW]);
    let again = offers(&core, &[FN_NOW]);

    assert!(matches!(answers[1], OfferedOrNot::OfferedAlready(_)));
    assert!(matches!(again[0], OfferedOrNot::OfferedAlready(_)));
    assert_eq!(
        take_offered(&core.documents, first_agent().session).len(),
        1
    );
}

#[test]
fn of_very_many_the_first_20_are_kept_and_each_other_is_refused() {
    let core = empty();
    for number in 0..15 {
        core.disk.write(&format!("src/{number}.txt"), "a\n");
    }
    let offers_15 = |ending: &str| {
        let blocks =
            (0..15).map(|number| block_to_add(&format!("src/{number}.{ending}"), None, WHY));
        let request = OfferBlocksRequest {
            agent: first_agent(),
            blocks: blocks.collect(),
        };
        offer_blocks(&core.documents, &request).unwrap()
    };
    offers_15("txt");
    for number in 0..15 {
        core.disk.write(&format!("src/{number}.md"), "b\n");
    }

    let answers = offers_15("md");

    let too_many = DocumentsRefusal::TooManyOffered { most: MOST_OFFERED };
    assert!(matches!(answers[4], OfferedOrNot::Offered(_)));
    assert_eq!(answers[5], OfferedOrNot::Refused(too_many));
    assert_eq!(
        take_offered(&core.documents, first_agent().session).len(),
        20
    );
}

#[test]
fn what_cannot_be_read_is_refused_for_itself() {
    let core = empty();
    let request = OfferBlocksRequest {
        agent: first_agent(),
        blocks: vec![
            block_to_add("src/nothing.rs", None, WHY),
            block_to_add(A_PATH, None, WHY),
        ],
    };

    let answers = offer_blocks(&core.documents, &request).unwrap();

    assert!(matches!(answers[0], OfferedOrNot::Refused(_)));
    assert!(matches!(answers[1], OfferedOrNot::Offered(_)));
}

#[test]
fn what_was_offered_is_shown_in_order_and_one_undo_takes_it_out() {
    let core = empty();
    let offered = offered(&core, &[FN_NOW, FN_AT]);

    let answer = shows(&core, offered);

    assert_eq!(answer, shown(Some(1), 0));
    assert_eq!(first_lines(&core), [FN_NOW, FN_AT]);
    let brought = core.block(1).brought.unwrap();
    assert_eq!(
        (brought.name, brought.why.as_str()),
        (first_agent().name, WHY)
    );
    core.undo();
    assert_eq!(core.order(), Vec::<u64>::new());
    core.redo();
    assert_eq!(core.order(), [1, 2]);
}

#[test]
fn a_place_that_is_shown_is_gone_to_and_not_added() {
    let core = empty();
    core.add(A_PATH, FN_NOW);
    let offered = offered(&core, &[FN_NOW, FN_AT]);

    assert_eq!(shows(&core, offered.clone()), shown(Some(1), 0));
    assert_eq!(core.order(), [1, 2]);

    assert_eq!(shows(&core, offered), shown(Some(1), 0));
    assert_eq!(core.order(), [1, 2]);
    core.undo();
    assert_eq!(core.order(), [1], "what was there already stays");
}

/// The person asked for it, so what is larger takes the place of its part, as the whole file does that they open.
#[test]
fn a_larger_place_takes_the_place_of_its_part_until_an_undo() {
    let core = empty();
    core.add(A_PATH, FN_NOW);
    let offered = offered(&core, &[FN_NOW, IMPL_CLOCK]);

    assert_eq!(shows(&core, offered), shown(Some(2), 0));

    assert_eq!(first_lines(&core), [IMPL_CLOCK]);
    core.undo();
    assert_eq!(first_lines(&core), [FN_NOW]);
}

#[test]
fn a_place_is_found_again_after_an_edit_above_it() {
    let core = empty();
    let offered = offered(&core, &[FN_NOW]);
    core.agent_types(A_PATH, 0..0, "//! More.\n//! Lines.\n");

    assert_eq!(shows(&core, offered), shown(Some(1), 0));

    assert_eq!(core.block(1).lines, (37, 39));
}

#[test]
fn what_is_deleted_is_counted_and_the_others_come() {
    let core = empty();
    let offered = offered(&core, &[FN_NOW, FN_AT]);
    let text = core.text(A_PATH);
    let start = text.find(FN_NOW).unwrap();
    let end = start + text[start..].find("    }\n").unwrap() + 6;
    core.agent_types(A_PATH, start..end, "\n");
    core.settle(A_PATH);

    assert_eq!(shows(&core, offered), shown(Some(1), 1));

    assert_eq!(first_lines(&core), [FN_AT]);
}

#[test]
fn where_all_are_gone_nothing_is_shown_and_there_is_no_step() {
    let core = empty();
    core.add(A_PATH, FN_AT);
    core.disk.write("src/b.txt", "b\n");
    let request = OfferBlocksRequest {
        agent: first_agent(),
        blocks: vec![block_to_add("src/b.txt", None, WHY)],
    };
    offer_blocks(&core.documents, &request).unwrap();
    let offered = take_offered(&core.documents, first_agent().session);
    core.disk.delete("src/b.txt");

    assert_eq!(shows(&core, offered), shown(None, 1));

    assert_eq!(core.order(), [1]);
    assert_eq!(core.try_to_undo(), Err(DocumentsRefusal::NothingToUndo));
}
