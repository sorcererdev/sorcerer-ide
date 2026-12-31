//! What an agent does to the list of a document: the blocks that it brings and takes out, and how a person takes that back.
//! Most tests are over version A of `fixed_clock.rs`, where `at` is block 1 and `now` is block 2.

mod support;

use sorcerer_ide::documents::commands::add_blocks::{AddedOrNot, MOST_BLOCKS_IN_A_CALL};
use sorcerer_ide::documents::commands::close_window::close_window;
use sorcerer_ide::documents::commands::end_told::end_told;
use sorcerer_ide::documents::commands::note_cursor::note_cursor;
use sorcerer_ide::documents::commands::open_window::open_window;
use sorcerer_ide::documents::commands::remove_blocks::RemovedOrNot;
use sorcerer_ide::documents::commands::wait_for_told::wait_for_told;
use sorcerer_ide::documents::{
    BlockNow, BlockNumber, CursorOfAWindow, DocumentEvent, DocumentName, DocumentsRefusal,
    GroupNumber, InGroup, WasCut, Why, WindowNumber,
};
use sorcerer_ide::workspace::Refusal;
use sorcerer_ide::workspace::commands::open_whole_file::open_whole_file;
use support::document_core::{
    Core, FN_AT, FN_NOW, IMPL_CLOCK, assert_turned, block_numbers, block_to_add, file, first_agent,
    second_agent,
};
use support::{A_PATH, VERSION_A, told};

const NOTES: &str = "notes.txt";
const TIMES: &str = "times.txt";
const STRUCT: &str = "pub struct FixedClock {";

const READS: (&str, &str, &str) = (A_PATH, FN_NOW, "reads the time");
const HOLDS: (&str, &str, &str) = (A_PATH, STRUCT, "holds the time");
type DoneByAPerson = fn(&Core);

/// Version A with `at` as block 1, and two files that nobody shows.
fn with_at() -> Core {
    let core = Core::over(A_PATH, VERSION_A);
    core.disk.write(NOTES, "one\n");
    core.disk.write(TIMES, "two\n");
    core.add(A_PATH, FN_AT);
    told(&core.documents);
    core
}

fn added(answer: &AddedOrNot) -> &BlockNow {
    match answer {
        AddedOrNot::Added(block) => block,
        other => panic!("it was not added: {other:?}"),
    }
}

fn nothing_to_undo(core: &Core) {
    assert_eq!(core.try_to_undo(), Err(DocumentsRefusal::NothingToUndo));
}

// What is brought

#[test]
fn an_agent_s_blocks_come_at_the_bottom_in_the_order_named() {
    let core = with_at();
    core.disk.write("b.txt", "b\n");

    let answers = core.agent_adds(&[READS, (NOTES, "file", "says one"), HOLDS]);

    assert_eq!(answers.len(), 3);
    assert_eq!(core.order(), [1, 2, 3, 4]);
    let files: Vec<_> = core.blocks().into_iter().map(|block| block.file).collect();
    assert_eq!(files, [A_PATH, A_PATH, NOTES, A_PATH].map(file));
    core.agent_adds(&[("b.txt", "file", "comes last")]);
    assert_eq!(core.order(), [1, 2, 3, 4, 5]);
}

#[test]
fn each_says_who_brought_it_and_why_and_a_person_s_says_nothing() {
    let core = with_at();

    let answers = core.agent_adds(&[READS]);

    let brought = added(&answers[0]).brought.clone().unwrap();
    assert_eq!(brought.name, "task 1  show the clock");
    assert_eq!(brought.session, Some(first_agent().session));
    assert_eq!(brought.why.as_str(), "reads the time");
    assert_eq!(core.block(2).brought, Some(brought));
    assert_eq!(core.block(1).brought, None);
}

#[test]
fn a_why_is_one_line_of_120_characters_at_most() {
    let read = |given: &str| Why::read(given).map(|(why, cut)| (why.as_str().to_string(), cut));
    let whole = |text: &str| Ok((text.to_string(), WasCut::No));
    let cut = |text: &str| Ok((text.to_string(), WasCut::Yes));

    assert_eq!(read("draws the rows"), whole("draws the rows"));
    assert_eq!(read("  draws the rows \n"), whole("draws the rows"));
    assert_eq!(read("  draws the rows\nand more"), cut("draws the rows"));
    assert_eq!(read("draws\tthe\u{1b} rows"), whole("draws�the� rows"));
    assert_eq!(read(&"é".repeat(120)), whole(&"é".repeat(120)));
    assert_eq!(read(&"é".repeat(121)), cut(&"é".repeat(120)));
    for nothing in ["", " \n\t "] {
        assert_eq!(read(nothing), Err(DocumentsRefusal::NoWhy));
    }
}

#[test]
fn one_call_is_one_list() {
    let core = with_at();

    core.agent_adds(&[READS, (NOTES, "file", "says one"), HOLDS]);

    let [
        DocumentEvent::BlocksChanged {
            order, blocks, by, ..
        },
    ] = &told(&core.documents)[..]
    else {
        panic!("one list is told");
    };
    assert_eq!(*order, block_numbers(&[1, 2, 3, 4]));
    assert_eq!(*blocks, core.blocks()[1..]);
    assert_eq!(by.as_deref(), Some("task 1  show the clock"));
}

#[test]
fn what_is_shown_already_adds_nothing_and_names_its_block() {
    let core = with_at();
    core.adds_as(&second_agent(), &[READS]);
    core.undo();
    core.redo();
    told(&core.documents);

    let answers = core.agent_adds(&[(A_PATH, FN_AT, "sets it"), (A_PATH, FN_NOW, "another why")]);

    let shown = core.blocks().into_iter().map(AddedOrNot::ShownAlready);
    assert_eq!(answers, shown.collect::<Vec<_>>());
    let kept = core.block(2).brought.unwrap();
    assert_eq!(
        (&*kept.name, kept.why.as_str()),
        ("claude-code 2.1", "reads the time")
    );
    assert!(told(&core.documents).is_empty());
    core.undo();
    nothing_to_undo(&core);
}

#[test]
fn a_part_of_what_is_shown_is_shown_already_and_more_than_that_is_refused() {
    let core = with_at();
    core.add(A_PATH, FN_NOW);

    let refused = |first_line: &str| match &core.agent_adds(&[(A_PATH, first_line, "all")])[..] {
        [AddedOrNot::Refused(refusal)] => refusal.clone(),
        other => panic!("it is refused: {other:?}"),
    };
    let overlaps = |block: u64, first_line: &str| DocumentsRefusal::BlockOverlaps {
        block: BlockNumber(block),
        kind: "function_item".to_string(),
        first_line: first_line.to_string(),
    };
    assert_eq!(refused(IMPL_CLOCK), overlaps(2, FN_NOW));
    assert_eq!(refused("file"), overlaps(1, FN_AT));
    assert_eq!(core.order(), [1, 2]);

    let whole = core.show_the_whole_file(A_PATH);
    let answers = core.agent_adds(&[READS]);
    assert_eq!(answers, [AddedOrNot::ShownAlready(core.block(whole))]);
}

#[test]
fn one_item_that_changed_is_refused_and_the_others_come() {
    let core = with_at();
    let of_before = core.node(A_PATH, FN_NOW);
    core.agent_replaces(
        A_PATH,
        FN_NOW,
        "fn now(&self) -> SystemTime {\n        todo!()\n    }",
    );

    let named = vec![
        block_to_add(A_PATH, Some(&of_before), "reads the time"),
        block_to_add("gone.rs", None, "is not there"),
        block_to_add(NOTES, None, "says one"),
    ];
    let answers = core.try_to_add_as(&first_agent(), named).unwrap();

    let [
        AddedOrNot::Refused(DocumentsRefusal::Workspace(changed)),
        AddedOrNot::Refused(DocumentsRefusal::Workspace(gone)),
        AddedOrNot::Added(notes),
    ] = &answers[..]
    else {
        panic!("the last one comes: {answers:?}");
    };
    assert!(matches!(changed, Refusal::NodeChanged { .. }));
    assert!(matches!(gone, Refusal::NoSuchFile { .. }));
    assert_eq!((notes.number, &*notes.text), (BlockNumber(2), "one\n"));
}

/// A key waits while the documents' lock is held, so a file is looked at before that and not once more under it.
#[test]
fn a_file_is_looked_at_as_often_as_one_opening_does_it() {
    let core = with_at();
    open_whole_file(&core.workspace, &file(TIMES)).unwrap();

    let named = vec![block_to_add(NOTES, None, "says one")];
    core.try_to_add_as(&first_agent(), named).unwrap();

    assert_eq!(core.disk.reads_of(NOTES), core.disk.reads_of(TIMES));
}

/// The file is written on the disk once the first item was measured in it. The second one takes that change in, before
/// anything is put in the list.
#[test]
fn an_item_whose_file_changed_since_it_was_measured_is_shown_as_the_file_is_now() {
    let core = with_at();
    core.disk
        .is_written_after_the_next_read(NOTES, "one\nand more\n");

    let twice = vec![block_to_add(NOTES, None, "says one"); 2];
    let answers = core.try_to_add_as(&first_agent(), twice).unwrap();

    assert_eq!(added(&answers[0]).text, "one\nand more\n");
    assert!(matches!(&answers[1], AddedOrNot::ShownAlready(shown) if shown.number.0 == 2));
    core.follow();
    assert_eq!(core.block(2).text, core.text(NOTES));
}

#[test]
fn twenty_one_items_are_refused_whole_and_so_is_none() {
    let core = with_at();
    let named = |count: usize| vec![block_to_add(NOTES, None, "says one"); count];
    let add = |count: usize| core.try_to_add_as(&first_agent(), named(count));

    let most = MOST_BLOCKS_IN_A_CALL;
    assert_eq!(add(21), Err(DocumentsRefusal::TooManyBlocks { most }));
    assert_eq!(add(0), Err(DocumentsRefusal::NoBlocksNamed));
    assert_eq!(core.order(), [1]);

    let answers = add(20).unwrap();
    assert_eq!(core.order(), [1, 2]);
    assert!(matches!(&answers[..], [AddedOrNot::Added(_), rest @ ..] if rest.len() == 19));
}

// One undo

#[test]
fn one_undo_takes_back_all_that_an_agent_brought_in_three_calls() {
    let core = with_at();
    core.agent_adds(&[READS]);
    core.agent_adds(&[(NOTES, "file", "says one"), HOLDS]);
    core.agent_adds(&[(TIMES, "file", "says two")]);
    let all = core.shows();
    assert_eq!(core.order(), [1, 2, 3, 4, 5]);

    for _ in 0..2 {
        assert_turned(&core.undo(), &[], &[]);
        assert_eq!(core.order(), [1]);
        assert_turned(&core.redo(), &[2, 3, 4, 5], &[]);
        assert_eq!(core.shows(), all);
    }
    assert_eq!(
        core.block(2).brought.unwrap().why.as_str(),
        "reads the time"
    );
    core.undo();
    nothing_to_undo(&core);
}

#[test]
fn one_undo_shows_again_what_an_agent_took_out() {
    let core = Core::with_at_and_now();
    let before = core.shows();
    told(&core.documents);

    let answers = core.agent_takes_out(&[2, 1, 2]);

    let taken_out = |block: u64| RemovedOrNot::Removed {
        block: BlockNumber(block),
        file: file(A_PATH),
        unsaved: false,
    };
    assert_eq!(answers, [taken_out(2), taken_out(1)]);
    assert!(core.blocks().is_empty());
    let [DocumentEvent::BlocksChanged { order, by, .. }] = &told(&core.documents)[..] else {
        panic!("one list is told");
    };
    assert!(order.is_empty() && by.is_some());
    for _ in 0..2 {
        assert_turned(&core.undo(), &[1, 2], &[]);
        assert_eq!(core.shows(), before);
        core.redo();
        assert!(core.blocks().is_empty());
    }
}

#[test]
fn a_group_with_both_turns_both() {
    let core = Core::with_at_and_now();
    core.disk.write(NOTES, "one\n");
    core.agent_takes_out(&[1]);
    core.agent_adds(&[HOLDS]);
    core.agent_adds(&[(NOTES, "file", "says one")]);
    assert_eq!(core.order(), [2, 3, 4]);

    for _ in 0..2 {
        core.undo();
        assert_eq!(core.order(), [1, 2]);
        core.redo();
        assert_eq!(core.order(), [2, 3, 4]);
    }
}

/// `now` is brought where the `impl` around it was taken out: the undo has the `impl` in its place.
#[test]
fn a_part_brought_in_place_of_the_whole_goes_as_the_whole_comes_back() {
    let core = Core::over(A_PATH, VERSION_A);
    core.add(A_PATH, IMPL_CLOCK);
    core.agent_takes_out(&[1]);
    core.agent_adds(&[READS]);

    for _ in 0..2 {
        assert_turned(&core.undo(), &[1], &[]);
        assert_eq!(core.order(), [1]);
        assert_turned(&core.redo(), &[2], &[]);
        assert_eq!(core.order(), [2]);
    }
}

#[test]
fn brought_and_taken_out_by_the_same_agent_is_in_no_group() {
    let core = with_at();
    core.agent_adds(&[READS, HOLDS]);
    core.agent_takes_out(&[2]);
    assert_eq!(core.order(), [1, 3]);

    core.undo();
    assert_eq!(core.order(), [1]);
    core.redo();
    assert_eq!(core.order(), [1, 3]);

    let core = with_at();
    core.agent_adds(&[READS]);
    core.agent_takes_out(&[2]);
    nothing_to_undo(&core);
}

#[test]
fn two_agents_make_two_groups() {
    let core = with_at();
    core.agent_adds(&[READS]);
    core.adds_as(&second_agent(), &[HOLDS]);
    core.agent_adds(&[(NOTES, "file", "says one")]);

    let orders = [vec![1, 2, 3], vec![1, 2], vec![1]];
    for order in orders {
        core.undo();
        assert_eq!(core.order(), order);
    }
}

#[test]
fn a_person_s_step_between_two_calls_makes_two_groups() {
    let core = with_at();
    core.agent_adds(&[READS]);
    core.take_out(1);
    core.agent_adds(&[HOLDS]);

    core.undo();
    assert_eq!(core.order(), [2]);
    core.undo();
    assert_eq!(core.order(), [1, 2]);
    core.undo();
    assert_eq!(core.order(), [1]);
}

/// The person has read what the agent brought by then, and one `u` is not to take that away with what came after it.
#[test]
fn whatever_a_person_does_between_two_calls_makes_two_groups() {
    let what_a_person_does: [(&str, DoneByAPerson); 6] = [
        ("an add", |core| {
            core.add(TIMES, "file");
        }),
        ("a whole file and back", |core| {
            core.shrink(core.show_the_whole_file(A_PATH));
        }),
        ("a save", |core| {
            core.space_w();
        }),
        ("typing and an undo of it", |core| {
            core.type_in(1, 0..0, "// x\n");
            core.undo();
        }),
        ("a redo and an undo of what they typed before", |core| {
            core.redo();
            core.undo();
        }),
        ("an undo and a redo of the agent's step", |core| {
            core.undo();
            core.redo();
        }),
    ];
    for (what, act) in what_a_person_does {
        let core = with_at();
        core.type_in(1, 0..0, "// y\n");
        core.undo();
        core.agent_adds(&[READS]);
        act(&core);
        let before = core.order();
        core.agent_adds(&[(NOTES, "file", "says one")]);

        core.undo();

        assert_eq!(core.order(), before, "after {what}");
    }
}

// Beside what a person does

#[test]
fn typing_goes_on_in_its_group_over_an_agent_s_call_and_is_undone_first() {
    let core = with_at();
    let type_one = |text: &str, group| {
        let block = core.block(1);
        core.try_to_type(&block, 0..0, text, group).unwrap()
    };
    let first = GroupNumber::FIRST;
    assert_eq!(type_one("// b\n", InGroup::New), first);
    core.agent_adds(&[READS]);
    assert_eq!(type_one("// a\n", InGroup::Numbered(first)), first);
    assert!(core.block(1).text.starts_with("// a\n// b\n"));

    let undone = core.undo();
    // Two edits, each told for the two blocks of the file.
    assert_eq!((undone.group, undone.changes.len()), (first, 4));
    assert_eq!(core.text(A_PATH), VERSION_A);
    assert_eq!(core.order(), [1, 2]);
    core.undo();
    assert_eq!(core.order(), [1]);
    nothing_to_undo(&core);
}

/// Block 1 goes with `// b` typed in it. Were the group still open, the undo of it would change block 1, which nobody
/// sees then.
#[test]
fn an_agent_that_takes_a_block_out_closes_the_group_that_a_person_types_in() {
    let core = with_at();
    core.add(NOTES, "file");
    let start = core.shows();
    let first = core
        .try_to_type(&core.block(1), 0..0, "// b\n", InGroup::New)
        .unwrap();
    let typed = core.shows();
    core.agent_takes_out(&[1]);

    let on = |group| core.try_to_type(&core.block(2), 0..0, "c", group);
    let refused = on(InGroup::Numbered(first));
    assert_eq!(refused, Err(DocumentsRefusal::GroupClosed { group: first }));
    on(InGroup::New).unwrap();

    core.undo();
    assert_eq!(core.shows(), typed[1..]);
    core.undo();
    assert_eq!(core.shows(), typed);
    core.undo();
    assert_eq!(core.shows(), start);
    core.redo();
    assert_eq!(core.shows(), typed);
}

/// The agent's call leaves open what is open, and opens nothing.
#[test]
fn a_group_that_a_person_s_step_closed_stays_closed_over_an_agent_s_call() {
    let core = with_at();
    let block = core.block(1);
    let first = core
        .try_to_type(&block, 0..0, "// b\n", InGroup::New)
        .unwrap();
    core.add(NOTES, "file");
    core.take_out(2);
    core.agent_adds(&[READS]);

    let refused = core.try_to_type(&core.block(1), 0..0, "// a\n", InGroup::Numbered(first));

    assert_eq!(refused, Err(DocumentsRefusal::GroupClosed { group: first }));
}

#[test]
fn an_agent_s_call_forgets_no_redo() {
    let core = with_at();
    core.type_in(1, 0..0, "// why\n");
    core.undo();

    core.agent_adds(&[READS]);
    core.redo();

    assert!(core.block(1).text.starts_with("// why\n"));
    core.undo();
    assert_eq!(core.text(A_PATH), VERSION_A);
    assert_eq!(core.order(), [1, 2]);
    core.undo();
    assert_eq!(core.order(), [1]);
}

#[test]
fn a_block_with_unsaved_edits_goes_and_the_save_writes_them() {
    let core = with_at();
    core.type_in(1, 0..0, "    // Why.\n");

    let answers = core.agent_takes_out(&[1]);

    let [RemovedOrNot::Removed { unsaved: true, .. }] = &answers[..] else {
        panic!("it says that the file is not saved: {answers:?}");
    };
    assert_eq!(core.space_w(), [A_PATH]);
    assert!(core.disk.read(A_PATH).unwrap().contains("// Why."));
    core.undo();
    assert!(core.block(1).text.starts_with("    // Why.\n"));
}

#[test]
fn what_was_typed_in_a_brought_block_stays_in_the_file_as_it_goes() {
    let core = with_at();
    core.agent_adds(&[READS]);
    core.type_in(2, 0..0, "    // Why.\n");
    let typed = core.text(A_PATH);
    core.adds_as(&second_agent(), &[(NOTES, "file", "says one")]);

    core.agent_takes_out(&[2]);

    assert_eq!(core.text(A_PATH), typed);
    assert_eq!(core.space_w(), [A_PATH]);
    core.undo();
    assert_eq!(core.order(), [1, 2, 3]);
}

#[test]
fn a_number_that_is_not_shown_is_refused_for_itself() {
    let core = with_at();

    let answers = core.agent_takes_out(&[9, 1]);

    let [RemovedOrNot::Refused(refusal), RemovedOrNot::Removed { .. }] = &answers[..] else {
        panic!("only the first is refused: {answers:?}");
    };
    let block = BlockNumber(9);
    assert_eq!(*refusal, DocumentsRefusal::NoSuchBlock { block });
    core.undo();
    core.agent_takes_out(&[9]);
    nothing_to_undo(&core);
}

// Where a person's cursor is

/// A window that shows `main`, with its cursor in `block`.
fn window_in(core: &Core, block: u64) -> WindowNumber {
    let window = open_window(&core.documents, &DocumentName::main());
    goes_to(core, window, CursorOfAWindow::In(BlockNumber(block)));
    window
}

fn goes_to(core: &Core, window: WindowNumber, cursor: CursorOfAWindow) {
    note_cursor(&core.documents, &DocumentName::main(), window, cursor).unwrap();
}

fn person_is_in(block: u64) -> RemovedOrNot {
    let block = BlockNumber(block);
    RemovedOrNot::Refused(DocumentsRefusal::PersonIsIn { block })
}

fn cursor_not_known(block: u64) -> RemovedOrNot {
    let block = BlockNumber(block);
    RemovedOrNot::Refused(DocumentsRefusal::CursorNotKnown { block })
}

#[test]
fn the_block_of_a_person_s_cursor_stays_and_the_others_go() {
    let core = Core::with_at_and_now();
    let window = window_in(&core, 2);

    let answers = core.agent_takes_out(&[1, 2]);

    assert_eq!(answers[1], person_is_in(2));
    assert_eq!(core.order(), [2]);
    close_window(&core.documents, window);
    core.agent_takes_out(&[2]);
    assert!(core.blocks().is_empty());
    assert_turned(&core.undo(), &[1, 2], &[]);
}

#[test]
fn no_block_goes_while_the_block_that_a_window_told_of_is_not_shown_any_more() {
    let core = Core::with_at_and_now();
    let window = window_in(&core, 1);
    let whole = core.show_the_whole_file(A_PATH);

    assert_eq!(core.agent_takes_out(&[whole]), [cursor_not_known(whole)]);

    goes_to(&core, window, CursorOfAWindow::In(BlockNumber(whole)));
    assert_eq!(core.agent_takes_out(&[whole]), [person_is_in(whole)]);
}

#[test]
fn no_block_goes_while_a_window_tells_of_no_block_and_there_is_one() {
    let core = Core::with_at_and_now();
    let window = window_in(&core, 1);
    goes_to(&core, window, CursorOfAWindow::InNoBlock);

    assert_eq!(
        core.agent_takes_out(&[1, 2]),
        [cursor_not_known(1), cursor_not_known(2)]
    );
}

#[test]
fn no_block_goes_while_a_window_has_not_told_where_its_cursor_is() {
    let core = Core::with_at_and_now();
    let told = window_in(&core, 2);
    let connected_just_now = open_window(&core.documents, &DocumentName::main());

    let answers = core.agent_takes_out(&[1, 2, 9]);

    let block = BlockNumber(9);
    let no_such_block = RemovedOrNot::Refused(DocumentsRefusal::NoSuchBlock { block });
    assert_eq!(
        answers,
        [cursor_not_known(1), person_is_in(2), no_such_block]
    );
    close_window(&core.documents, told);
    assert_eq!(core.agent_takes_out(&[2]), [cursor_not_known(2)]);
    close_window(&core.documents, connected_just_now);
    core.agent_takes_out(&[1, 2]);
    assert!(core.blocks().is_empty());
}

#[test]
fn each_of_two_windows_holds_the_block_of_its_cursor() {
    let core = Core::with_at_and_now();
    let first = window_in(&core, 1);
    window_in(&core, 2);

    let answers = core.agent_takes_out(&[1, 2]);

    assert_eq!(answers, [person_is_in(1), person_is_in(2)]);
    close_window(&core.documents, first);
    core.agent_takes_out(&[1, 2]);
    assert_eq!(core.order(), [2]);
}

#[test]
fn a_window_on_another_document_holds_nothing_in_this_one() {
    let core = Core::with_at_and_now();
    let notes = DocumentName::new("notes").unwrap();
    let window = open_window(&core.documents, &notes);

    let main = DocumentName::main();
    let cursor = CursorOfAWindow::In(BlockNumber(1));
    let refused = note_cursor(&core.documents, &main, window, cursor);

    let not_shown = DocumentsRefusal::NotShownThere { name: main };
    assert_eq!(refused, Err(not_shown));
    core.agent_takes_out(&[1, 2]);
    assert!(core.blocks().is_empty());
}

#[test]
fn a_person_takes_out_the_block_of_any_cursor() {
    let core = Core::with_at_and_now();
    window_in(&core, 1);
    open_window(&core.documents, &DocumentName::main());

    core.take_out(1);

    assert_eq!(core.order(), [2]);
    core.take_all_out();
    assert!(core.blocks().is_empty());
}

#[test]
fn what_was_typed_is_undone_after_an_agent_took_the_block_out_that_the_cursor_left() {
    let core = Core::with_at_and_now();
    let before = core.text(A_PATH);
    let window = window_in(&core, 1);
    core.type_in(1, 0..0, "    // Why.\n");
    goes_to(&core, window, CursorOfAWindow::In(BlockNumber(2)));

    core.agent_takes_out(&[1]);

    assert!(core.text(A_PATH).contains("// Why."));
    assert_turned(&core.undo(), &[1], &[]);
    assert!(core.block(1).text.starts_with("    // Why.\n"));
    core.undo();
    assert_eq!(core.text(A_PATH), before);
}

#[test]
fn a_block_that_two_groups_name_comes_back_once() {
    let core = Core::with_at_and_now();
    core.take_out(1);
    core.undo();
    core.agent_takes_out(&[1]);

    assert_eq!(core.try_to_redo(), Err(DocumentsRefusal::NothingToRedo));
    assert_eq!(core.order(), [2]);
    assert_turned(&core.undo(), &[1], &[]);
    nothing_to_undo(&core);

    assert_eq!(core.order(), [1, 2]);
}

#[test]
fn an_agent_s_block_under_a_person_s_whole_file_goes_away_and_space_z_shows_it() {
    let core = with_at();
    core.agent_adds(&[READS]);
    let whole = core.show_the_whole_file(A_PATH);
    assert_eq!(core.order(), [whole]);

    core.shrink(whole);
    assert_eq!(core.order(), [1, 2]);
    let whole = core.show_the_whole_file(A_PATH);
    nothing_to_undo(&core);
    assert_eq!(core.order(), [whole], "the whole file is the person's");
}

/// The agent's block went for the person's whole file, so its step has nothing to take out.
#[test]
fn an_undo_and_a_redo_pass_over_a_step_that_turns_nothing() {
    let core = with_at();
    core.type_in(1, 0..0, "// mine\n");
    core.settle(A_PATH);
    let typed = core.text(A_PATH);
    core.agent_adds(&[READS]);
    let whole = core.show_the_whole_file(A_PATH);

    for _ in 0..2 {
        core.undo();
        assert_eq!(core.text(A_PATH), VERSION_A);
        nothing_to_undo(&core);
        core.redo();
        assert_eq!(core.text(A_PATH), typed);
        assert_eq!(core.try_to_redo(), Err(DocumentsRefusal::NothingToRedo));
        assert_eq!(core.order(), [whole]);
    }
}

/// The agent's step comes back with the typing below it, so the block is there to take out once it is shown again.
#[test]
fn a_step_that_was_passed_over_is_turned_once_its_block_is_shown_again() {
    let core = with_at();
    core.type_in(1, 0..0, "// mine\n");
    core.settle(A_PATH);
    let typed = core.text(A_PATH);
    core.agent_adds(&[READS]);
    let whole = core.show_the_whole_file(A_PATH);
    core.undo();
    core.redo();

    core.shrink(whole);
    assert_eq!(core.order(), [1, 2]);
    core.undo();
    assert_eq!((core.order(), core.text(A_PATH)), (vec![1], typed));
    core.undo();
    assert_eq!(core.text(A_PATH), VERSION_A);

    core.redo();
    core.redo();
    assert_eq!(core.order(), [1, 2]);
    nothing_to_redo(&core);
}

fn nothing_to_redo(core: &Core) {
    assert_eq!(core.try_to_redo(), Err(DocumentsRefusal::NothingToRedo));
}

/// The two parts are the agent's block still, for the undo that takes it out.
#[test]
fn a_brought_block_that_is_divided_goes_whole() {
    let core = with_at();
    core.agent_adds(&[READS]);
    core.agent_replaces(
        A_PATH,
        FN_NOW,
        "fn now(&self) -> SystemTime {\n        self.time\n    }\n\n    fn later(&self) {}",
    );
    core.settle(A_PATH);
    assert_eq!(core.order(), [1, 2, 3]);
    assert_eq!(core.block(3).brought, None);

    for _ in 0..2 {
        core.undo();
        assert_eq!(core.order(), [1]);
        core.redo();
        assert_eq!(core.order(), [1, 2, 3]);
    }
}

#[test]
fn wait_for_told_returns_for_an_agent_s_call_until_it_was_told() {
    let core = with_at();
    core.agent_adds(&[READS]);
    core.agent_takes_out(&[1]);

    assert_eq!(wait_for_told(&core.documents), Some(()));
    let told_of = told(&core.documents);

    let lists = told_of.iter().filter(|event| is_by_an_agent(event));
    assert_eq!(lists.count(), 2, "one `tell` has both");
    end_told(&core.documents);
    assert_eq!(wait_for_told(&core.documents), None);
}

fn is_by_an_agent(event: &DocumentEvent) -> bool {
    matches!(event, DocumentEvent::BlocksChanged { by: Some(_), .. })
}

#[test]
fn an_agent_s_call_wakes_the_one_that_waits_and_a_person_s_does_not() {
    let core = with_at();
    std::thread::scope(|scope| {
        let waits = scope.spawn(|| {
            let woken = wait_for_told(&core.documents);
            (woken, told(&core.documents))
        });
        core.add(A_PATH, FN_NOW);
        core.agent_adds(&[HOLDS]);
        let (woken, told_of) = waits.join().unwrap();
        assert_eq!(woken, Some(()));
        assert!(
            told_of.iter().any(is_by_an_agent),
            "it was not woken before the agent's call"
        );
    });
}

#[test]
fn end_told_ends_a_wait_that_goes_on() {
    let core = with_at();
    std::thread::scope(|scope| {
        let waits = scope.spawn(|| wait_for_told(&core.documents));
        end_told(&core.documents);
        assert_eq!(waits.join().unwrap(), None);
    });
}
