//! Where the `documents` feature shows lines that a person adds: in a new block below another one, in the block that has
//! them already, or in one that takes the place of those inside it. Every test is over version A of `fixed_clock.rs`.

mod support;

use std::sync::{Arc, Barrier};
use std::thread;

use sorcerer_ide::documents::commands::add_block::Added;
use sorcerer_ide::documents::main::Documents;
use sorcerer_ide::documents::{
    BlockNumber, BlockState, ByteInFile, DocumentEvent, DocumentsRefusal, Place,
};
use sorcerer_ide::kernel::hex_start::HexStart;
use sorcerer_ide::kernel::text::Text;
use sorcerer_ide::workspace::Refusal;
use sorcerer_ide::workspace::main::Workspace;
use support::document_core::{
    Core, FN_AT, FN_NOW, IMPL_CLOCK, assert_turned, block_numbers, file, numbers,
};
use support::{A_PATH, VERSION_A, told};

/// A second file, which is block 1 of most tests.
const NOTES: &str = "notes.txt";

const FILE_AND_BLOCKS: &str = "file";

fn with_notes() -> Core {
    let core = Core::over(A_PATH, VERSION_A);
    core.disk.write(NOTES, "one\n");
    core.add(NOTES, FILE_AND_BLOCKS);
    core
}

/// Adds the node that begins with `first_line` right below block `above`.
fn add_below(core: &Core, first_line: &str, above: u64) -> Added {
    let node = core.node(A_PATH, first_line);
    core.try_to_add(A_PATH, Some(&node), Place::Below(BlockNumber(above)))
        .unwrap()
}

/// Version A with `// x` typed as the first line inside `now`.
fn typed_in_now(core: &Core, now: u64) -> String {
    let inside = core.block(now).text.find('\n').unwrap() + 1;
    core.type_in(now, inside..inside, "        // x\n");
    core.text(A_PATH)
}

#[test]
fn below_a_block() {
    let core = with_notes();
    core.add(A_PATH, FN_AT);

    let now = add_below(&core, FN_NOW, 1);

    assert_eq!(core.order(), [1, 3, 2]);
    assert_eq!(now.block.lines, (35, 37));
    assert!(!now.was_there);
    assert_eq!(now.at, 4);
}

#[test]
fn below_a_block_that_is_not_shown_is_refused() {
    let core = with_notes();
    core.add(A_PATH, FN_AT);
    core.take_out(2);
    let now = core.node(A_PATH, FN_NOW);

    let place = Place::Below(BlockNumber(2));
    let refused = core.try_to_add(A_PATH, Some(&now), place);

    let block = BlockNumber(2);
    assert_eq!(refused, Err(DocumentsRefusal::NoSuchBlock { block }));
    assert_eq!(core.order(), [1]);
}

/// The place is asked only where it counts, so the block that it names may be gone.
#[test]
fn what_is_shown_already_is_not_added() {
    let core = with_notes();
    core.add(A_PATH, FN_AT);
    core.add(A_PATH, FN_NOW);
    let before = core.shows();
    told(&core.documents);

    let again = add_below(&core, FN_NOW, 9);

    assert_eq!((again.block.number, again.at), (BlockNumber(3), 4));
    assert!(again.was_there);
    assert_eq!(core.shows(), before);
    assert_eq!(told(&core.documents), []);
}

#[test]
fn a_definition_in_a_file_that_is_shown() {
    let core = with_notes();
    let whole = core.add(A_PATH, FILE_AND_BLOCKS);

    let now = add_below(&core, FN_NOW, 1);

    assert_eq!((now.block.number, now.at), (BlockNumber(whole), 990));
    assert_eq!(core.order(), [1, whole]);
}

#[test]
fn a_larger_one_takes_the_place_of_the_smaller() {
    let core = Core::over(A_PATH, VERSION_A);
    core.disk.write(NOTES, "one\n");
    core.disk.write("more.txt", "two\n");
    core.add(NOTES, FILE_AND_BLOCKS);
    core.add(A_PATH, "use std::time::SystemTime;");
    core.add(A_PATH, FN_NOW);
    core.add("more.txt", FILE_AND_BLOCKS);
    told(&core.documents);

    let added = add_below(&core, IMPL_CLOCK, 1);

    assert_eq!(added.block.number, BlockNumber(5));
    assert_eq!(core.order(), [1, 2, 5, 4]);
    let events = told(&core.documents);
    let [DocumentEvent::BlocksChanged { order, blocks, .. }] = events.as_slice() else {
        panic!("one event is told, and not {events:?}");
    };
    assert_eq!(order, &block_numbers(&[1, 2, 5, 4]));
    assert_eq!(numbers(blocks), [5]);
}

/// Two blocks of the file, with another file's between them.
#[test]
fn it_stands_where_the_first_of_them_stood() {
    let core = with_notes();
    core.add(A_PATH, FN_AT);
    core.disk.write("more.txt", "two\n");
    core.add("more.txt", FILE_AND_BLOCKS);
    core.add(A_PATH, FN_NOW);

    let place = Place::Below(BlockNumber(3));
    let whole = core.try_to_add(A_PATH, None, place).unwrap();

    assert_eq!(whole.block.number, BlockNumber(5));
    assert_eq!(core.order(), [1, 5, 3]);
}

/// `## C` was typed at the end of the block of `### B`, and the file has not been looked through since. So the block has
/// more than the section around `### B` has now.
#[test]
fn a_text_shown_in_part_is_refused() {
    let core = Core::over("notes.md", "# All\n\n## T\n\n### B\n\nb\n");
    let inside = core.add("notes.md", "### B");
    let end = core.block(inside).text.len();
    core.type_in(inside, end..end, "\n## C\n");
    let before = core.shows();

    let around = core.node("notes.md", "## T");
    let refused = core.try_to_add("notes.md", Some(&around), Place::Top);

    assert!(
        matches!(refused, Err(DocumentsRefusal::BlockOverlaps { block, .. }) if block.0 == inside),
        "{refused:?}"
    );
    assert_eq!(core.shows(), before);
}

#[test]
fn typing_in_a_block_that_went() {
    let core = with_notes();
    let now = core.add(A_PATH, FN_NOW);
    let typed = typed_in_now(&core, now);
    let whole = core.add(A_PATH, FILE_AND_BLOCKS);
    let order = core.order();
    assert_eq!(order, [1, whole]);
    assert_eq!(core.block(whole).text, typed);

    assert_turned(&core.undo(), &[], &[]);
    assert_eq!(core.block(whole).text, VERSION_A);
    assert_eq!(core.order(), order);

    core.redo();
    assert_eq!(core.space_w(), [A_PATH]);
    assert_eq!(core.disk.read(A_PATH), Some(typed));
}

/// The undo is of the block that a person took out. The whole file shows its text, so it stays away.
#[test]
fn a_block_taken_out_stays_away() {
    let core = with_notes();
    let now = core.add(A_PATH, FN_NOW);
    core.take_out(now);
    let whole = core.add(A_PATH, FILE_AND_BLOCKS);

    assert_turned(&core.undo(), &[], &[now]);

    assert_eq!(core.order(), [1, whole]);
}

#[test]
fn a_section_and_the_one_in_it() {
    let core = Core::over("notes.md", "# T\n\nIt.\n\n## B\n\nb\n");
    let inside = core.add("notes.md", "## B");
    let end = core.block(inside).text.len();
    core.type_in(inside, end..end, "more\n");
    let around = core.add("notes.md", "# T");
    assert_eq!(core.order(), [around]);

    core.undo();
    core.redo();
    core.settle("notes.md");

    let shows = "# T\n\nIt.\n\n## B\n\nb\nmore\n".to_string();
    assert_eq!(core.shows(), [(around, shows)]);
}

#[test]
fn two_windows_add_at_once() {
    for _ in 0..20 {
        let core = Core::over(A_PATH, VERSION_A);
        let nodes = [core.node(A_PATH, FN_NOW), core.node(A_PATH, IMPL_CLOCK)];
        let together = Barrier::new(2);

        let numbers: Vec<BlockNumber> = thread::scope(|scope| {
            let adding = nodes.map(|node| {
                let (core, together) = (&core, &together);
                scope.spawn(move || {
                    together.wait();
                    core.try_to_add(A_PATH, Some(&node), Place::Bottom)
                })
            });
            let added = adding.map(|one| one.join().unwrap().unwrap());
            added.map(|one| one.block.number).to_vec()
        });

        let blocks = core.blocks();
        assert_eq!(blocks.len(), 1);
        assert_eq!(blocks[0].first_line, IMPL_CLOCK);
        assert_eq!(blocks[0].number, numbers[1]);
    }
}

#[test]
fn the_whole_file_needs_no_node() {
    let core = with_notes();
    core.agent_types(A_PATH, 0..0, "// top\n");

    let whole = core.try_to_add(A_PATH, None, Place::Bottom).unwrap();

    assert_eq!(whole.block.text, format!("// top\n{VERSION_A}"));
    assert_eq!((whole.block.kind.as_str(), whole.at), ("file", 0));
}

/// A `(` alone is typed, so no node of the file can be named. The file still can.
#[test]
fn a_whole_file_that_does_not_parse_is_added() {
    let core = with_notes();
    let now = core.add(A_PATH, FN_NOW);
    core.type_in(now, 0..0, "(");

    let whole = core.try_to_add(A_PATH, None, Place::Bottom).unwrap();

    assert_eq!(whole.block.state, BlockState::Shown);
    assert_eq!(core.order(), [1, 3]);
}

#[test]
fn a_file_that_is_not_there_adds_nothing() {
    let core = with_notes();

    let refused = core.try_to_add("gone.rs", None, Place::Bottom);

    assert!(
        matches!(refused, Err(DocumentsRefusal::Workspace(_))),
        "{refused:?}"
    );
    assert_eq!(core.order(), [1]);
}

/// Somebody reads the document, which has no block yet, while the file is parsed that is added. If the lock of the
/// documents were held for that, it would never end.
#[test]
fn the_documents_can_be_asked_while_an_added_file_is_parsed() {
    let (workspace, disk, parses) = Workspace::in_memory_counting_parses();
    disk.write(A_PATH, VERSION_A);
    let workspace = Arc::new(workspace);
    let documents = Arc::new(Documents::in_memory(Arc::clone(&workspace)));
    let core = Arc::new(Core {
        announced: Workspace::in_memory_announcing().2,
        documents,
        workspace,
        disk,
    });
    let reader = Arc::clone(&core);
    parses.during_the_next(move || assert!(reader.order().is_empty()));

    core.try_to_add(A_PATH, None, Place::Bottom).unwrap();

    assert_eq!(core.order(), [1]);
}

// --- Adding for a place ---

/// The first `text` of `file` as it is now, and the bytes behind it by `behind`.
fn place_of(core: &Core, text: &str, behind: usize) -> ByteInFile {
    let now = core.text(A_PATH);
    ByteInFile {
        version: HexStart::parse(&Text::new(&now).version().to_string()).unwrap(),
        byte: now.find(text).unwrap() + behind,
    }
}

/// Adds what begins with `first_line`, or the whole file, for the place `at`, right below the notes.
fn show(core: &Core, first_line: Option<&str>, at: ByteInFile) -> Result<Added, DocumentsRefusal> {
    let node = first_line.map(|line| core.node(A_PATH, line));
    core.try_to_show(
        A_PATH,
        node.as_ref(),
        Some(at),
        Place::Below(BlockNumber(1)),
    )
}

/// What the block that was given has at the place that was asked for.
fn there(added: &Added) -> &str {
    &added.block.text[added.at..]
}

#[test]
fn a_place_is_gone_to_in_the_block_that_is_added() {
    let core = with_notes();
    let at = place_of(&core, "self.time", 0);

    let added = show(&core, Some(FN_NOW), at).unwrap();

    assert_eq!(
        (added.block.number, added.was_there),
        (BlockNumber(2), false)
    );
    assert!(there(&added).starts_with("self.time\n"));
    let line_start = added.block.text.find('\n').unwrap() + 1;
    assert_eq!(added.at, line_start + 8);
}

/// Without the place the whole file would take the place of `now`.
#[test]
fn a_place_that_is_shown_is_gone_to() {
    let core = with_notes();
    core.add(A_PATH, FN_NOW);
    let before = core.shows();
    told(&core.documents);

    let shown = show(&core, None, place_of(&core, "self.time", 0)).unwrap();

    assert_eq!(
        (shown.block.number, shown.was_there),
        (BlockNumber(2), true)
    );
    assert!(there(&shown).starts_with("self.time\n"));
    assert_eq!(core.shows(), before);
    assert_eq!(told(&core.documents), []);
}

#[test]
fn a_place_beside_what_is_shown_adds_what_is_around_it() {
    let core = with_notes();
    core.add(A_PATH, FN_NOW);

    let added = show(&core, Some(IMPL_CLOCK), place_of(&core, IMPL_CLOCK, 0)).unwrap();

    assert_eq!((added.block.number, added.at), (BlockNumber(3), 0));
    assert_eq!(core.order(), [1, 3]);
}

#[test]
fn a_place_in_a_shown_whole_file_that_was_typed_in() {
    let core = with_notes();
    let whole = core.add(A_PATH, FILE_AND_BLOCKS);
    core.type_in(whole, 0..0, "// top\n");

    let shown = show(&core, Some(FN_NOW), place_of(&core, "self.time", 0)).unwrap();

    assert_eq!(
        (shown.block.number, shown.was_there),
        (BlockNumber(whole), true)
    );
    assert!(there(&shown).starts_with("self.time\n"));
}

/// The node of `at` is as it was, but the text of the file is another.
#[test]
fn a_place_in_another_text_is_refused() {
    let core = with_notes();
    let now = core.add(A_PATH, FN_NOW);
    let at = place_of(&core, "FixedClock", 0);
    typed_in_now(&core, now);
    let before = core.shows();

    let refused = show(&core, Some(FN_AT), at);

    let changed = Refusal::TextChanged { file: file(A_PATH) };
    assert_eq!(refused, Err(DocumentsRefusal::Workspace(changed)));
    assert_eq!(core.shows(), before);
}

#[test]
fn a_place_in_a_file_typed_broken() {
    let core = with_notes();
    let now = core.add(A_PATH, FN_NOW);
    core.type_in(now, 0..0, "(");

    let shown = show(&core, None, place_of(&core, "self.time", 0)).unwrap();
    assert_eq!(
        (shown.block.number, shown.was_there),
        (BlockNumber(now), true)
    );
    assert_eq!(core.order(), [1, now]);

    let whole = show(&core, None, place_of(&core, "use std::time", 0)).unwrap();
    assert_eq!(
        (whole.block.number, whole.was_there),
        (BlockNumber(3), false)
    );
    assert_eq!(core.order(), [1, 3]);
}

/// Behind the text, inside a character, and outside the lines that were to be added.
#[test]
fn a_place_that_is_not_there_is_refused() {
    let core = with_notes();
    core.agent_types(A_PATH, 0..0, "// é\n");
    let before = core.shows();
    let no_such_range = Refusal::NoSuchRange { file: file(A_PATH) };
    let refused = Err(DocumentsRefusal::Workspace(no_such_range));

    let behind = core.text(A_PATH).len();
    assert_eq!(show(&core, None, place_of(&core, "//", behind)), refused);
    assert_eq!(show(&core, None, place_of(&core, "é", 1)), refused);
    let outside = place_of(&core, IMPL_CLOCK, 0);
    assert_eq!(show(&core, Some(FN_NOW), outside), refused);
    assert_eq!(core.shows(), before);
}
