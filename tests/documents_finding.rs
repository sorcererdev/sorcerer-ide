//! A block is a node (§5.1 and §5.2 of the pieces design): once a file has new nodes, `follow_changes`
//! finds the nodes of its blocks again. A block is divided, lost, found or taken out, and that is told.

mod support;

use std::collections::BTreeSet;
use std::mem;
use std::ops::Range;
use std::sync::Arc;

use proptest::prelude::*;
use proptest::sample::{Index, select};
use proptest::test_runner::{Config, RngSeed};
use sorcerer_ide::documents::commands::add_block::{AddBlockRequest, add_block};
use sorcerer_ide::documents::commands::catch_up::catch_up;
use sorcerer_ide::documents::commands::follow_changes::follow_changes;
use sorcerer_ide::documents::commands::redo::redo;
use sorcerer_ide::documents::commands::remove_block::remove_block;
use sorcerer_ide::documents::commands::type_in_blocks::{
    TypeInBlocksRequest, Typed, type_in_blocks,
};
use sorcerer_ide::documents::commands::undo::{Undone, undo};
use sorcerer_ide::documents::main::Documents;
use sorcerer_ide::documents::queries::document_text::document_text;
use sorcerer_ide::documents::queries::nodes_to_add::nodes_to_add;
use sorcerer_ide::documents::{
    BlockNow, BlockNumber, BlockState, BlockTextEdit, DocumentEvent, DocumentName, DocumentNow,
    DocumentsRefusal, FindingNumber, InGroup, ListNumber, Place,
};
use sorcerer_ide::kernel::edit::Edit;
use sorcerer_ide::kernel::hex_start::HexStart;
use sorcerer_ide::workspace::commands::create_file::{CreateFileRequest, Created, create_file};
use sorcerer_ide::workspace::commands::edit_text::{EditTextRequest, edit_text};
use sorcerer_ide::workspace::commands::rename_file::{RenameFileRequest, rename_file};
use sorcerer_ide::workspace::commands::replace_node::{ReplaceNodeRequest, Replaced, replace_node};
use sorcerer_ide::workspace::commands::save_file::{SaveFileRequest, save_file};
use sorcerer_ide::workspace::commands::settle::{Settled, settle};
use sorcerer_ide::workspace::commands::take_in_from_disk::{MoreWaits, take_in_from_disk};
use sorcerer_ide::workspace::main::{Announced, TestDisk, Workspace};
use sorcerer_ide::workspace::queries::changes_after::ChangesAfterRequest;
use sorcerer_ide::workspace::queries::file_text::file_text;
use sorcerer_ide::workspace::queries::nodes_of_whole_lines::nodes_of_whole_lines;
use sorcerer_ide::workspace::queries::text_and_changes::text_and_changes;
use sorcerer_ide::workspace::{
    Author, ChangeNumber, Event, FilePath, HeldNode, LastChange, NodeLine, NodesOfWholeLines,
    Refusal, SessionNumber, TextEdit, TimeOfTheVersion,
};
use support::lines_of_nodes::{NodesRequest, nodes};
use support::{
    A_PATH, VERSION_A, after_edits, held, one_above_the_other, places_of, told, told_after,
    with_no_list_numbers,
};

const FN_NOW: &str = "fn now(&self) -> SystemTime {";
const FN_AT: &str = "pub fn at(time: SystemTime) -> Self {";
const FN_LATER: &str = "fn later(&self) {}";

/// The bytes of `now`'s lines in version A.
const LINES_OF_NOW: Range<usize> = 986..1044;

/// What a person types below `now`: a blank line and the function `later`, 24 bytes.
const LATER: &str = "\n    fn later(&self) {}\n";

/// A second file, with a function `now` of its own.
const OTHER_PATH: &str = "src/other.rs";

const AGENT: Author = Author::Session(SessionNumber::FIRST);

/// The documents over a workspace, the disk behind it, and what it announces.
struct Core {
    documents: Documents,
    workspace: Arc<Workspace>,
    disk: TestDisk,
    announced: Announced,
}

impl Core {
    fn over(path: &str, text: &str) -> Core {
        let (workspace, disk, announced) = Workspace::in_memory_announcing();
        disk.write(path, text);
        let workspace = Arc::new(workspace);
        Core {
            documents: Documents::in_memory(Arc::clone(&workspace)),
            workspace,
            disk,
            announced,
        }
    }

    fn over_version_a() -> Core {
        Core::over(A_PATH, VERSION_A)
    }

    /// Version A with the block of `now` in `main`, and that block.
    fn with_now() -> (Core, BlockNow) {
        let core = Core::over_version_a();
        let now = core.add(A_PATH, FN_NOW);
        (core, now)
    }

    /// The same once `later` was typed at the end of the block and has become block 2.
    fn with_now_and_later() -> Core {
        let (core, now) = Core::with_now();
        core.type_in(&now, 58..58, LATER);
        core.follow();
        core.settle(A_PATH);
        assert_eq!(numbers(&core.blocks()), [1, 2]);
        core
    }

    /// Adds the outermost node whose first line is `first_line` to `main`, at the bottom.
    fn add(&self, path: &str, first_line: &str) -> BlockNow {
        self.try_to_add(path, self.node(path, first_line)).unwrap()
    }

    fn try_to_add(&self, path: &str, node: HeldNode) -> Result<BlockNow, DocumentsRefusal> {
        let request = AddBlockRequest {
            document: DocumentName::main(),
            file: file(path),
            node: Some(node),
            at: None,
            place: Place::Bottom,
        };
        add_block(&self.documents, &request).map(|added| added.block)
    }

    /// The id of the outermost node whose first line is `first_line`.
    fn node(&self, path: &str, first_line: &str) -> HeldNode {
        self.nth_node(path, first_line, 1)
    }

    /// The same for the `nth` of the functions that begin so, from 1.
    fn nth_node(&self, path: &str, first_line: &str, nth: usize) -> HeldNode {
        held(self.nodes_that_begin(path, first_line)[nth - 1].id)
    }

    /// The nodes whose first line is `first_line`, but for the file itself, the outermost first. None while
    /// the file cannot be read.
    fn nodes_that_begin(&self, path: &str, first_line: &str) -> Vec<NodeLine> {
        let request = NodesRequest {
            file: file(path),
            kind: None,
            lines: None,
        };
        let mut nodes = nodes(&self.workspace, &request).unwrap_or_default();
        nodes.retain(|node| {
            node.first_line == first_line && !["file", "source_file"].contains(&node.kind.as_str())
        });
        nodes
    }

    /// The id of the file's own node.
    fn whole_of(&self, path: &str) -> HeldNode {
        let request = NodesRequest {
            file: file(path),
            kind: Some("file".to_string()),
            lines: None,
        };
        held(nodes(&self.workspace, &request).unwrap()[0].id)
    }

    /// The blocks of `main` as they are now.
    fn blocks(&self) -> Vec<BlockNow> {
        self.document().blocks
    }

    /// `main` as it is now.
    fn document(&self) -> DocumentNow {
        document_text(&self.documents, &DocumentName::main()).unwrap()
    }

    /// The one block of `main` as it is now.
    fn block(&self) -> BlockNow {
        let mut blocks = self.blocks();
        assert_eq!(blocks.len(), 1);
        blocks.remove(0)
    }

    /// The person types in one block, as it was when it was read.
    fn type_in(&self, block: &BlockNow, range: Range<usize>, text: &str) {
        self.try_to_type(&[(block, range, text)]).unwrap();
    }

    /// The person types in several blocks, in one call.
    fn try_to_type(
        &self,
        edits: &[(&BlockNow, Range<usize>, &str)],
    ) -> Result<Typed, DocumentsRefusal> {
        let edits = edits.iter().map(|(block, range, text)| BlockTextEdit {
            block: block.number,
            version: HexStart::parse(&block.version.to_string()).unwrap(),
            last_change: block.last_change,
            finding: block.finding,
            range: range.clone(),
            text: text.to_string(),
        });
        let request = TypeInBlocksRequest {
            document: DocumentName::main(),
            edits: edits.collect(),
            group: InGroup::New,
            author: Author::Person,
        };
        type_in_blocks(&self.documents, &request)
    }

    fn undo(&self) {
        self.try_to_undo().unwrap();
    }

    fn try_to_undo(&self) -> Result<Undone, DocumentsRefusal> {
        undo(&self.documents, &DocumentName::main(), Author::Person)
    }

    fn try_to_redo(&self) -> Result<Undone, DocumentsRefusal> {
        redo(&self.documents, &DocumentName::main(), Author::Person)
    }

    /// An agent puts `text` in place of the outermost node whose first line is `first_line`.
    fn agent_replaces(&self, path: &str, first_line: &str, text: &str) {
        let node = self.node(path, first_line);
        self.try_to_replace(path, node, text).unwrap();
    }

    fn try_to_replace(&self, path: &str, node: HeldNode, text: &str) -> Result<Replaced, Refusal> {
        let request = ReplaceNodeRequest {
            file: file(path),
            node,
            text: text.to_string(),
            author: AGENT,
        };
        replace_node(&self.workspace, &request)
    }

    /// Another program puts `text` in the file. The core takes that in, and the documents follow.
    fn checkout(&self, path: &str, text: &str) -> Vec<DocumentEvent> {
        self.disk.write(path, text);
        self.look_and_follow()
    }

    /// The file goes from the disk. The core takes that in, and the documents follow.
    fn gone(&self, path: &str) -> Vec<DocumentEvent> {
        self.disk.delete(path);
        self.look_and_follow()
    }

    fn look_and_follow(&self) -> Vec<DocumentEvent> {
        self.look();
        self.follow()
    }

    fn look(&self) {
        self.disk.tell_something_changed();
        while take_in_from_disk(&self.workspace) == Ok(MoreWaits::Yes) {}
    }

    /// Follows all that was announced since the last time.
    fn follow(&self) -> Vec<DocumentEvent> {
        with_no_list_numbers(told_after(&self.documents, &self.announced.take()))
    }

    /// Settles the file, and follows that.
    fn settle(&self, path: &str) -> Vec<DocumentEvent> {
        settle(&self.workspace, &file(path)).unwrap();
        self.follow()
    }

    /// Saves every file with unsaved edits. A file that the disk has changed under them is refused.
    fn save(&self) {
        let request = SaveFileRequest {
            file: None,
            author: Author::Person,
        };
        let _ = save_file(&self.workspace, &request);
    }

    fn make(&self, path: &str, text: &str) {
        self.try_to_make(path, text).unwrap();
    }

    fn try_to_make(&self, path: &str, text: &str) -> Result<Created, Refusal> {
        let request = CreateFileRequest {
            file: file(path),
            text: text.to_string(),
            author: AGENT,
        };
        create_file(&self.workspace, &request)
    }

    fn rename(&self, from: &str, to: &str) {
        let request = RenameFileRequest {
            file: file(from),
            to: file(to),
            author: AGENT,
        };
        rename_file(&self.workspace, &request).unwrap();
    }

    fn text(&self, path: &str) -> String {
        file_text(&self.workspace, &file(path)).unwrap().text
    }
}

fn file(path: &str) -> FilePath {
    FilePath::new(path).unwrap()
}

fn numbers(blocks: &[BlockNow]) -> Vec<u64> {
    blocks.iter().map(|block| block.number.0).collect()
}

fn texts(blocks: &[BlockNow]) -> Vec<&str> {
    blocks.iter().map(|block| block.text.as_str()).collect()
}

fn lines(blocks: &[BlockNow]) -> Vec<(usize, usize)> {
    blocks.iter().map(|block| block.lines).collect()
}

fn states(blocks: &[BlockNow]) -> Vec<BlockState> {
    blocks.iter().map(|block| block.state.clone()).collect()
}

fn lost(block: u64) -> DocumentEvent {
    DocumentEvent::BlockLost {
        document: DocumentName::main(),
        block,
        list: ListNumber(0),
    }
}

/// The list of `main` changed to `order`, with `blocks` in full.
fn changed(order: &[u64], blocks: &[BlockNow]) -> DocumentEvent {
    DocumentEvent::BlocksChanged {
        document: DocumentName::main(),
        list: ListNumber(0),
        order: order.iter().copied().map(BlockNumber).collect(),
        blocks: blocks.to_vec(),
        by: None,
    }
}

/// `events` without what is told of single changes, which are followed as ever.
fn but_for_changes(events: Vec<DocumentEvent>) -> Vec<DocumentEvent> {
    let is_a_change = |event: &DocumentEvent| matches!(event, DocumentEvent::BlockChanged { .. });
    events.into_iter().filter(|e| !is_a_change(e)).collect()
}

/// Version A with another body in `now`.
fn with_another_body() -> String {
    VERSION_A.replacen("self.time\n", "SystemTime::now()\n", 1)
}

/// Version A with no `now`.
fn without_now() -> String {
    [
        &VERSION_A[..LINES_OF_NOW.start],
        &VERSION_A[LINES_OF_NOW.end..],
    ]
    .concat()
}

// A block is divided

#[test]
fn a_function_typed_below_now_becomes_a_block() {
    let (core, now) = Core::with_now();

    core.type_in(&now, 58..58, LATER);
    core.follow();
    let typed = core.block();
    let told = core.settle(A_PATH);

    let blocks = core.blocks();
    assert_eq!(typed.text.len(), 82);
    assert_eq!(numbers(&blocks), [1, 2]);
    assert_eq!(lines(&blocks), [(35, 38), (39, 39)]);
    assert_eq!(blocks[0].text, format!("{}\n", now.text));
    assert_eq!(blocks[1].text, "    fn later(&self) {}\n");
    assert_eq!(blocks[1].first_line, FN_LATER);
    assert_eq!(blocks[1].kind, "function_item");
    assert_eq!(told, [changed(&[1, 2], &blocks)]);
}

/// An agent gives `now` another name, and a moment later puts a line in it. The second change is made before the
/// documents follow the first, whose finding has the name to tell and the text of both.
#[test]
fn a_list_is_told_after_each_change_that_its_text_has() {
    let (core, _) = Core::with_now();
    let renamed = "fn at_last(&self) -> SystemTime {";
    core.agent_replaces(
        A_PATH,
        FN_NOW,
        &format!("{renamed}\n        self.time\n    }}"),
    );
    let with_a_line = format!("{renamed}\n        // The time given.\n        self.time\n    }}");
    core.agent_replaces(A_PATH, renamed, &with_a_line);
    let announced = core.announced.take();

    let told_of_the_first = told_after(&core.documents, &announced[..1]);
    let told_of_the_second = told_after(&core.documents, &announced[1..]);

    let [
        DocumentEvent::BlockChanged { change: first, .. },
        DocumentEvent::BlockChanged { change: second, .. },
        DocumentEvent::BlocksChanged { blocks, .. },
    ] = &told_of_the_first[..]
    else {
        panic!("{told_of_the_first:?}")
    };
    assert_eq!(first.new, second.old);
    assert_eq!(blocks[0].version, second.new);
    assert_eq!(blocks[0].last_change, LastChange::Numbered(second.number));
    assert_eq!(told_of_the_second, []);
}

#[test]
fn a_function_typed_above_now_becomes_a_block_above_it() {
    let (core, now) = Core::with_now();

    core.type_in(&now, 0..0, LATER);
    core.follow();
    let told = core.settle(A_PATH);

    let blocks = core.blocks();
    assert_eq!(numbers(&blocks), [2, 1]);
    assert_eq!(texts(&blocks), [LATER, &now.text]);
    assert_eq!(told, [changed(&[2, 1], &blocks)]);
}

#[test]
fn a_blank_line_stays_while_the_next_function_is_typed() {
    let (core, now) = Core::with_now();

    core.type_in(&now, 58..58, "\n");
    core.follow();
    let told_of_the_line = core.settle(A_PATH);
    let with_the_line = core.block();
    core.type_in(&with_the_line, 59..59, "    fn later(&self) {}\n");
    core.follow();
    core.settle(A_PATH);

    assert_eq!(told_of_the_line, []);
    assert_eq!(with_the_line.lines, (35, 38));
    assert_eq!(lines(&core.blocks()), [(35, 38), (39, 39)]);
}

#[test]
fn an_agent_that_replaces_now_with_two_functions_makes_two_blocks() {
    let (core, _) = Core::with_now();
    let body = "fn now(&self) -> SystemTime {\n        SystemTime::now()\n    }";

    core.agent_replaces(A_PATH, FN_NOW, &format!("{body}\n\n    {FN_LATER}"));
    core.follow();

    let blocks = core.blocks();
    assert_eq!(numbers(&blocks), [1, 2]);
    assert_eq!(blocks[0].text, format!("    {body}\n\n"));
    assert_eq!(blocks[1].text, format!("    {FN_LATER}\n"));
}

/// The doc comment is put at the block's very first byte, and is in the block all the same.
#[test]
fn an_agent_that_puts_a_doc_comment_above_a_function_at_column_0_puts_it_in_the_block() {
    let core = Core::over(OTHER_PATH, "fn a() {\n    1;\n}\n\nfn b() {}\n");
    core.add(OTHER_PATH, "fn a() {");
    let text = "/// Doc.\nfn a() {\n    1;\n}\n\nfn later() {}";

    core.agent_replaces(OTHER_PATH, "fn a() {", text);
    core.follow();

    let blocks = core.blocks();
    assert_eq!(numbers(&blocks), [1, 2]);
    let expected = ["/// Doc.\nfn a() {\n    1;\n}\n\n", "fn later() {}\n"];
    assert_eq!(texts(&blocks), expected);
}

#[test]
fn an_undo_takes_the_new_block_away() {
    let core = Core::with_now_and_later();

    core.undo();
    core.follow();
    let told = core.settle(A_PATH);

    let block = core.block();
    assert_eq!(block.text, VERSION_A[LINES_OF_NOW]);
    assert_eq!(told, [changed(&[1], &[block])]);
}

/// `o` puts its text before the line end of `now`, so that line end becomes the one of `later`. It is all
/// that the undo leaves of the new block, and it goes back to the block of `now`.
#[test]
fn an_undo_takes_away_a_block_typed_before_the_line_end() {
    let (core, now) = Core::with_now();
    core.type_in(&now, 57..57, "\n\n    fn later(&self) {}");
    core.follow();
    core.settle(A_PATH);
    assert_eq!(numbers(&core.blocks()), [1, 2]);

    core.undo();
    core.follow();
    let told = core.settle(A_PATH);

    let block = core.block();
    assert_eq!((&block.text, block.lines), (&now.text, now.lines));
    assert_eq!(told, [changed(&[1], &[block])]);
}

/// At column 0 the node of the block is all of the block but its line end. An agent's replace of it is
/// inside the block for as long as the block has that line end.
#[test]
fn an_agent_replaces_a_function_after_the_one_typed_below_it_was_undone() {
    let core = Core::over(OTHER_PATH, "fn a() {}\n");
    let a = core.add(OTHER_PATH, "fn a() {}");
    core.type_in(&a, 9..9, "\n\nfn c() {}");
    core.follow();
    core.settle(OTHER_PATH);
    core.undo();
    core.follow();
    core.settle(OTHER_PATH);

    core.agent_replaces(OTHER_PATH, "fn a() {}", "fn a() {\n    1;\n}");
    core.follow();

    assert_eq!(core.block().number, a.number);
    assert_eq!(core.block().text, "fn a() {\n    1;\n}\n");
}

/// While the two lines are joined the block ends inside a line. It is one block throughout.
#[test]
fn a_line_end_deleted_after_the_bracket_and_put_back_leaves_one_block() {
    let (core, now) = Core::with_now();

    core.type_in(&now, 57..58, "");
    core.follow();
    core.settle(A_PATH);
    let joined = core.block();
    core.type_in(&joined, 57..57, "\n");
    core.follow();
    core.settle(A_PATH);
    let put_back = core.block();

    assert_eq!(
        (joined.state, &*joined.text),
        (BlockState::Shown, &now.text[..57])
    );
    assert_eq!(joined.first_line, FN_NOW);
    assert_eq!((put_back.text, put_back.lines), (now.text, now.lines));
    assert_eq!(put_back.first_line, FN_NOW);
}

/// The same where the next line is another block's: the edge between the two is inside a line.
#[test]
fn two_blocks_joined_on_one_line_stay_two_that_share_no_byte() {
    let text = "fn a() {\n    x();\n    y();\n}\nfn b() {\n    x();\n    y();\n}\n";
    let core = Core::over(OTHER_PATH, text);
    let a = core.add(OTHER_PATH, "fn a() {");
    let b = core.add(OTHER_PATH, "fn b() {");

    core.type_in(&a, 28..29, "");
    core.follow();
    core.settle(OTHER_PATH);
    let joined = core.blocks();
    core.type_in(&joined[0], 28..28, "\n");
    core.follow();
    core.settle(OTHER_PATH);

    assert_eq!(texts(&joined), [&a.text[..28], &b.text]);
    assert_eq!(texts(&core.blocks()), [a.text, b.text]);
    assert_eq!(numbers(&core.blocks()), [1, 2]);
}

// Another text from the disk, or an agent's guess over the block

#[test]
fn a_checkout_with_another_body_shows_the_new_body() {
    let (core, _) = Core::with_now();

    core.checkout(A_PATH, &with_another_body());

    let block = core.block();
    let body = "    fn now(&self) -> SystemTime {\n        SystemTime::now()\n    }\n";
    assert_eq!((block.state, &*block.text), (BlockState::Shown, body));
    assert_eq!(block.lines, (35, 37));
}

#[test]
fn a_checkout_without_now_loses_the_block_and_the_next_finds_it() {
    let (core, before) = Core::with_now();

    let gone = core.checkout(A_PATH, &without_now());
    let while_gone = core.block();
    let back = core.checkout(A_PATH, VERSION_A);

    assert_eq!(but_for_changes(gone), [lost(1)]);
    assert_eq!(
        (while_gone.state, &*while_gone.text),
        (BlockState::Lost, "")
    );
    assert_eq!(while_gone.first_line, FN_NOW);
    let block = core.block();
    assert_eq!((&block.text, block.lines), (&before.text, before.lines));
    assert_eq!(back, [changed(&[1], &[block])]);
}

#[test]
fn a_file_seen_half_written_is_lost_for_that_moment() {
    let (core, before) = Core::with_now();

    let emptied = core.checkout(A_PATH, "");
    let whole_again = core.checkout(A_PATH, VERSION_A);

    assert_eq!(but_for_changes(emptied), [lost(1)]);
    assert_eq!(core.block().text, before.text);
    assert_eq!(whole_again, [changed(&[1], &[core.block()])]);
}

/// An `impl` with two functions, and the same with the two swapped.
const AT_THEN_NOW: &str = "impl Clock {
    fn at(&self) {
        1;
    }

    fn now(&self) {
        2;
    }
}
";
const NOW_THEN_AT: &str = "impl Clock {
    fn now(&self) {
        2;
    }

    fn at(&self) {
        1;
    }
}
";

#[test]
fn an_agents_replace_of_the_impl_finds_the_block_by_what_is_kept() {
    let core = Core::over(OTHER_PATH, AT_THEN_NOW);
    let now = core.add(OTHER_PATH, "fn now(&self) {");

    core.agent_replaces(OTHER_PATH, "impl Clock {", NOW_THEN_AT.trim_end());
    core.follow();

    assert_eq!(core.text(OTHER_PATH), NOW_THEN_AT);
    assert_eq!(core.block().text, now.text);
    assert_eq!(core.block().lines, (2, 4));
}

#[test]
fn typing_after_a_swap_lands_in_each() {
    let core = Core::over(OTHER_PATH, AT_THEN_NOW);
    core.add(OTHER_PATH, "fn at(&self) {");
    core.add(OTHER_PATH, "fn now(&self) {");

    core.checkout(OTHER_PATH, NOW_THEN_AT);
    let blocks = core.blocks();
    let one_in_each = blocks.iter().map(|block| {
        let at = block.text.find(';').unwrap();
        (block, at..at, "0")
    });
    core.try_to_type(&one_in_each.collect::<Vec<_>>()).unwrap();

    let expected = NOW_THEN_AT.replace("1;", "10;").replace("2;", "20;");
    assert_eq!(core.text(OTHER_PATH), expected);
    let [at, now] = &core.blocks()[..] else {
        panic!("two blocks");
    };
    assert!(at.text.contains("fn at") && at.text.contains("10;"));
    assert!(now.text.contains("fn now") && now.text.contains("20;"));
}

/// A key inside `1;` or `2;`, read before the swap, may be of bytes that the diff took out and put elsewhere.
/// Where it was meant is not known then, and it is refused. The diff kept the other function as it was, and a
/// key in that is made in its own block, beside the byte it was typed at.
#[test]
fn a_key_named_before_a_swap_is_not_put_in_the_other_function() {
    let by_a_checkout = |core: &Core, text: &str| drop(core.checkout(OTHER_PATH, text));
    let by_an_agent = |core: &Core, text: &str| {
        core.agent_replaces(OTHER_PATH, "impl Clock {", text.trim_end());
        core.follow();
    };
    for (before, after, moved) in [(AT_THEN_NOW, NOW_THEN_AT, 1), (NOW_THEN_AT, AT_THEN_NOW, 0)] {
        for swap in [by_a_checkout as fn(&Core, &str), by_an_agent] {
            let core = Core::over(OTHER_PATH, before);
            let named = [
                core.add(OTHER_PATH, "fn at(&self) {"),
                core.add(OTHER_PATH, "fn now(&self) {"),
            ];
            let (moved, kept) = (&named[moved], &named[1 - moved]);

            swap(&core, after);

            let inside = moved.text.find(';').unwrap();
            let typed = core.try_to_type(&[(moved, inside..inside, "0")]);
            assert_eq!(typed, Err(text_changed(OTHER_PATH)));
            assert_eq!(core.text(OTHER_PATH), after);

            let inside = kept.text.find(';').unwrap();
            core.type_in(kept, inside..inside, "0");
            let blocks = core.blocks();
            let text_of = |named: &BlockNow| {
                let mut blocks = blocks.iter();
                &blocks
                    .find(|block| block.number == named.number)
                    .unwrap()
                    .text
            };
            assert_eq!(*text_of(moved), moved.text);
            assert_eq!(*text_of(kept), kept.text.replace(';', "0;"));
        }
    }
}

/// What is typed in a block after a guess says that its edges are right, for that text. It says nothing
/// of a key from before the guess. The swap took the bytes of the one key. Those of the other that
/// the diff kept are in a new block then, and it is not put there.
#[test]
fn a_key_named_before_a_swap_is_refused_also_once_a_text_was_typed_after_it() {
    for (before, after, typed_in) in [(AT_THEN_NOW, NOW_THEN_AT, 0), (NOW_THEN_AT, AT_THEN_NOW, 1)]
    {
        let (core, named) = swapped_and_typed_in(before, after, typed_in);
        let text = core.text(OTHER_PATH);
        assert_ne!(core.blocks()[typed_in].finding, named[typed_in].finding);

        for block in &named {
            let inside = block.text.find(';').unwrap();
            let typed = core.try_to_type(&[(block, inside..inside, "0")]);
            assert_eq!(typed, Err(text_changed(OTHER_PATH)));
        }
        assert_eq!(core.text(OTHER_PATH), text);
    }
}

/// Typed in the other block, the text keeps the edges that the guess gave, and the finding moves none of them.
/// It has no number then. The block holds the end of the other function, where the old key would else land.
#[test]
fn a_key_named_before_a_swap_is_refused_also_when_the_finding_moved_nothing() {
    for (before, after, typed_in) in [(AT_THEN_NOW, NOW_THEN_AT, 1), (NOW_THEN_AT, AT_THEN_NOW, 0)]
    {
        let (core, named) = swapped_and_typed_in(before, after, typed_in);
        let text = core.text(OTHER_PATH);
        let (own, lost) = (&named[typed_in], &named[1 - typed_in]);
        assert_eq!(core.blocks()[typed_in].finding, own.finding);

        let not_shown = DocumentsRefusal::BlockNotShown { block: lost.number };
        for (block, refusal) in [(own, text_changed(OTHER_PATH)), (lost, not_shown)] {
            let inside = block.text.find(';').unwrap();
            let typed = core.try_to_type(&[(block, inside..inside, "0")]);
            assert_eq!(typed, Err(refusal));
        }
        assert_eq!(core.text(OTHER_PATH), text);
    }
}

/// The swap took the bytes on both sides of the key. The key of the other function is beside bytes that the
/// diff kept, and is made there.
#[test]
fn a_key_whose_bytes_a_swap_took_is_refused_before_any_finding() {
    for (before, after, moved) in [(AT_THEN_NOW, NOW_THEN_AT, 1), (NOW_THEN_AT, AT_THEN_NOW, 0)] {
        let (core, named) = swapped_by_an_agent(before, after);
        let inside = named[moved].text.find(';').unwrap();

        let typed = core.try_to_type(&[(&named[moved], inside..inside, "0")]);

        assert_eq!(typed, Err(text_changed(OTHER_PATH)));
        assert_eq!(core.text(OTHER_PATH), after);

        let kept = &named[1 - moved];
        let inside = kept.text.find(';').unwrap();
        core.try_to_type(&[(kept, inside..inside, "0")]).unwrap();
        let line = kept.text.lines().nth(1).unwrap();
        assert!(core.text(OTHER_PATH).contains(&line.replace(';', "0;")));
    }
}

/// `at` and `now` as they were read in the text `before`, once an agent made it `after`, a function was typed
/// at the start of the block `typed_in`, and the nodes were looked for.
fn swapped_and_typed_in(before: &str, after: &str, typed_in: usize) -> (Core, [BlockNow; 2]) {
    let (core, named) = swapped_by_an_agent(before, after);
    let guessed = core.blocks().remove(typed_in);
    core.type_in(&guessed, 0..0, "\n    fn fresh(&self) {}\n");
    core.follow();
    core.settle(OTHER_PATH);
    (core, named)
}

/// `at` and `now` as they were read in the text `before`, once an agent made it `after`. Nobody has looked for
/// the nodes since.
fn swapped_by_an_agent(before: &str, after: &str) -> (Core, [BlockNow; 2]) {
    let core = Core::over(OTHER_PATH, before);
    let at = core.add(OTHER_PATH, "fn at(&self) {");
    let now = core.add(OTHER_PATH, "fn now(&self) {");
    core.agent_replaces(OTHER_PATH, "impl Clock {", after.trim_end());
    (core, [at, now])
}

/// An agent takes a helper out of the function that a person types in. What the diff kept of the function by
/// chance is in the helper, and no key goes there.
#[test]
fn a_key_named_before_a_helper_was_taken_out_is_not_put_in_the_helper() {
    for before_the_key in ["    ", "    on", "    one()"] {
        let core = Core::over(OTHER_PATH, "fn a() {\n    one();\n}\n");
        let a = core.add(OTHER_PATH, "fn a() {");
        let with_a_helper = "fn a() {\n    helper()\n}\n\nfn helper() {\n    1\n}";
        core.agent_replaces(OTHER_PATH, "fn a() {", with_a_helper);
        core.follow();
        core.settle(OTHER_PATH);
        assert_eq!(numbers(&core.blocks()), [1, 2]);
        let text = core.text(OTHER_PATH);

        let place = a.text.find(before_the_key).unwrap() + before_the_key.len();
        let typed = core.try_to_type(&[(&a, place..place, "X")]);

        assert_eq!(typed, Err(text_changed(OTHER_PATH)), "{before_the_key:?}");
        assert_eq!(core.text(OTHER_PATH), text);
    }
}

/// Another program changes the file beside the key, in its block or elsewhere, and the blocks are found again.
/// A blank line that was typed at the end of the block goes then, so that an edge moves.
#[test]
fn a_key_named_before_a_harmless_change_is_made_at_the_same_text() {
    let changes = [
        ("fn b", "/// Doc.\nfn b"),
        ("fn a", "use x::y;\n\nfn a"),
        ("2;", "3;"),
        ("    2;\n}\n", "    2;\n}\n\nfn c() {}\n"),
        ("    one();\n", "    one();\n    two();\n"),
    ];
    for (from, to) in changes {
        for typed_below in ["", "\n"] {
            let two_functions = "fn a() {\n    one();\n}\n\nfn b() {\n    2;\n}\n";
            let core = Core::over(OTHER_PATH, two_functions);
            let a = core.add(OTHER_PATH, "fn a() {");
            core.add(OTHER_PATH, "fn b() {");
            core.type_in(&a, a.text.len()..a.text.len(), typed_below);
            core.follow();
            core.save();
            let a = core.blocks().remove(0);

            let changed = core.text(OTHER_PATH).replace(from, to);
            core.checkout(OTHER_PATH, &changed);
            core.settle(OTHER_PATH);
            assert_eq!(core.text(OTHER_PATH), changed);

            let place = a.text.find("e();").unwrap();
            let typed = core.try_to_type(&[(&a, place..place, "X")]);
            assert_eq!(typed.map(drop), Ok(()), "{to:?} with {typed_below:?}");
            assert_eq!(core.text(OTHER_PATH), changed.replace("one", "onXe"));
        }
    }
}

/// A diff keeps single letters, which may be alike by chance: the `n` of `one` is in `and_more` too. So a key has
/// a place after a guess only on a line that is there whole, as it was.
#[test]
fn a_key_on_a_line_that_a_guess_changed_is_refused() {
    let zed = "fn zed(x: u8) -> u8 {\n    x + 1\n}";
    let another_body = "fn a() {\n    completely(different, body);\n    and_more();\n}";
    let cases = [
        (zed, "    on"),
        (another_body, "    on"),
        (another_body, "    "),
        ("fn a() {\n    one(1);\n}", "    on"),
        ("fn a() {\n    one();}", "    on"),
    ];
    for (put, before_the_key) in cases {
        for is_found_again in [false, true] {
            let core = Core::over(OTHER_PATH, "fn a() {\n    one();\n}\n");
            let a = core.add(OTHER_PATH, "fn a() {");
            core.agent_replaces(OTHER_PATH, "fn a() {", put);
            if is_found_again {
                core.follow();
                core.settle(OTHER_PATH);
            }

            let place = a.text.find(before_the_key).unwrap() + before_the_key.len();
            let typed = core.try_to_type(&[(&a, place..place, "KEY")]);

            assert_eq!(
                typed,
                Err(text_changed(OTHER_PATH)),
                "{put} {before_the_key:?}"
            );
            assert_eq!(core.text(OTHER_PATH), format!("{put}\n"));
        }
    }
}

/// The key itself takes in what another program wrote. The bytes before its place are kept, and the line that
/// they were on is not.
#[test]
fn a_key_on_a_line_that_the_disk_changed_unseen_is_refused() {
    let core = Core::over(OTHER_PATH, "fn a() {\n    one();\n}\n");
    let a = core.add(OTHER_PATH, "fn a() {");
    let changed = "fn a() {\n    1 + 2;\n    3;\n}\n\nfn k() {\n    4;\n}\n";
    core.disk.write(OTHER_PATH, changed);

    let place = a.text.find("one").unwrap();
    let typed = core.try_to_type(&[(&a, place..place, "X")]);

    assert_eq!(typed, Err(text_changed(OTHER_PATH)));
}

/// An agent rewrites a function and leaves `two();` as it was, with a line put just above it and one just below.
/// A key at the start of that line, in it or at its end is made there, and one of a whole line replaces it.
#[test]
fn a_key_on_a_line_that_an_agent_left_alone_is_made_at_its_text() {
    let left_alone = "    two();\n";
    let put = "fn a(x: u8) {\n    one(x);\n    // Above.\n    two();\n    // Below.\n}";
    for is_found_again in [false, true] {
        for typed in [0..0, 5..5, left_alone.len() - 1..left_alone.len() - 1, 4..7] {
            let core = Core::over(OTHER_PATH, "fn a() {\n    one();\n    two();\n}\n");
            let a = core.add(OTHER_PATH, "fn a() {");
            core.agent_replaces(OTHER_PATH, "fn a() {", put);
            if is_found_again {
                core.follow();
                core.settle(OTHER_PATH);
            }

            let line = a.text.find(left_alone).unwrap();
            let range = line + typed.start..line + typed.end;
            core.try_to_type(&[(&a, range, "KEY")]).unwrap();

            let mut with_the_key = left_alone.to_string();
            with_the_key.replace_range(typed, "KEY");
            let expected = format!("{put}\n").replace(left_alone, &with_the_key);
            assert_eq!(core.text(OTHER_PATH), expected);
        }
    }
}

fn text_changed(path: &str) -> DocumentsRefusal {
    DocumentsRefusal::Workspace(Refusal::TextChanged { file: file(path) })
}

#[test]
fn one_of_two_alike_left_makes_the_later_block_lost() {
    let core = Core::over(OTHER_PATH, "fn a() {\n    1;\n}\nfn a() {\n    2;\n}\n");
    for nth in [1, 2] {
        let node = core.nth_node(OTHER_PATH, "fn a() {", nth);
        core.try_to_add(OTHER_PATH, node).unwrap();
    }

    let told = core.checkout(OTHER_PATH, "fn a() {\n    3;\n}\n");

    let blocks = core.blocks();
    assert_eq!(states(&blocks), [BlockState::Shown, BlockState::Lost]);
    assert_eq!(blocks[0].text, "fn a() {\n    3;\n}\n");
    // The guess had put block 1 on other lines, so every block of the file is told in full.
    let in_full = changed(&[1, 2], &blocks);
    assert_eq!(but_for_changes(told), [lost(2), in_full]);
}

/// The block that was lost is higher in the document, and does not take the node from the one shown.
#[test]
fn a_lost_block_takes_no_node_that_another_block_shows() {
    let (core, _) = Core::with_now();
    core.checkout(A_PATH, &without_now());
    let node_of_now = {
        core.disk.write(A_PATH, VERSION_A);
        core.node(A_PATH, FN_NOW)
    };
    let added = core.try_to_add(A_PATH, node_of_now).unwrap();
    core.follow();
    core.checkout(A_PATH, &with_another_body());

    assert_eq!(added.number, BlockNumber(2));
    assert_eq!(
        states(&core.blocks()),
        [BlockState::Lost, BlockState::Shown]
    );
}

// Blocks with no bytes

#[test]
fn an_emptied_block_that_borders_none_stays() {
    let (core, now) = Core::with_now();

    core.type_in(&now, 0..58, "");
    core.follow();
    let told = core.settle(A_PATH);
    let empty = core.block();
    core.type_in(&empty, 0..0, &format!("    {FN_LATER}\n"));
    core.follow();
    core.settle(A_PATH);

    assert_eq!(told, []);
    assert_eq!((empty.state, &*empty.text), (BlockState::Shown, ""));
    assert_eq!(core.block().text, format!("    {FN_LATER}\n"));
    assert_eq!(core.block().first_line, FN_LATER);
}

#[test]
fn of_two_emptied_blocks_at_one_byte_the_lower_goes() {
    let core = Core::over(OTHER_PATH, "\nfn a() {}\nfn b() {}\n");
    let b = core.add(OTHER_PATH, "fn b() {}");
    let a = core.add(OTHER_PATH, "fn a() {}");

    core.try_to_type(&[(&a, 0..10, ""), (&b, 0..10, "")])
        .unwrap();
    core.follow();
    let told = core.settle(OTHER_PATH);

    let blocks = core.blocks();
    assert_eq!(numbers(&blocks), [a.number.0]);
    assert_eq!(told, [changed(&[2], &blocks)]);
}

/// The line end of `/// two` is typed away, and one is typed in the block below, which goes as it is blank. For
/// the grammar a doc comment holds its line end, and it is in the comment's block all the same.
#[test]
fn a_doc_comment_that_gets_its_line_end_from_a_blank_block_has_its_label() {
    let text = "/// one\n/// two\n#[derive(Debug)]\nstruct A;\n";
    let core = Core::over(OTHER_PATH, text);
    let two = core.add(OTHER_PATH, "/// two");
    let derive = core.add(OTHER_PATH, "#[derive(Debug)]");

    core.type_in(&two, 4..8, "2");
    core.type_in(&derive, 0..derive.text.len(), "\n");
    core.follow();
    core.settle(OTHER_PATH);

    let block = core.block();
    assert_eq!((&*block.text, &*block.first_line), ("/// 2\n", "/// 2"));
}

/// A person who empties a block has taken nothing out of the document, and may want its text back.
#[test]
fn a_block_that_a_finding_took_out_leaves_its_undo() {
    let core = Core::over(OTHER_PATH, "\nfn a() {}\nfn b() {}\n");
    let a = core.add(OTHER_PATH, "fn a() {}");
    core.add(OTHER_PATH, "fn b() {}");
    core.type_in(&a, 0..10, "");
    core.follow();
    core.settle(OTHER_PATH);
    assert_eq!(core.blocks().len(), 1);

    core.undo();

    assert_eq!(core.text(OTHER_PATH), "\nfn a() {}\nfn b() {}\n");
}

/// `later` was typed in the block of `now` and got a block of its own, which a person removes. An undo would take
/// it out of the file where nobody sees it, so the first one shows the block.
#[test]
fn a_function_whose_new_block_was_removed_is_shown_again_before_it_is_undone() {
    let core = Core::with_now_and_later();
    let before = core.text(A_PATH);

    remove_block(&core.documents, &DocumentName::main(), BlockNumber(2)).unwrap();

    assert_eq!(core.try_to_undo().unwrap().shown, [BlockNumber(2)]);
    assert_eq!(core.text(A_PATH), before);
    core.undo();
    assert_eq!(core.text(A_PATH), VERSION_A);
}

#[test]
fn what_was_undone_is_not_redone_once_a_new_block_of_the_file_was_removed() {
    let core = Core::with_now_and_later();
    core.type_in(&core.blocks()[0], 0..0, "    // Why.\n");
    core.undo();
    let before = core.text(A_PATH);

    remove_block(&core.documents, &DocumentName::main(), BlockNumber(2)).unwrap();

    assert_eq!(core.try_to_redo(), Err(DocumentsRefusal::NothingToRedo));
    assert_eq!(core.text(A_PATH), before);
}

/// One of the two is emptied and goes. A text typed in each as it was read before that is put at one byte, and
/// the upper block's is above, whichever is sent first.
#[test]
fn texts_typed_at_one_byte_keep_their_order_once_a_block_went() {
    for (emptied, upper_at, lower_at) in [("a", 0, 0), ("b", 10, 0)] {
        for settled in [false, true] {
            for upper_first in [true, false] {
                let core = Core::over(OTHER_PATH, "\nfn a() {}\nfn b() {}\n");
                core.add(OTHER_PATH, "fn a() {}");
                core.add(OTHER_PATH, "fn b() {}");
                let block = core.blocks().remove(usize::from(emptied == "b"));
                core.type_in(&block, 0..10, "");
                core.follow();
                let [upper, lower] = &core.blocks()[..] else {
                    panic!("two blocks");
                };
                if settled {
                    core.settle(OTHER_PATH);
                    assert_eq!(core.blocks().len(), 1);
                }

                let mut edits = vec![
                    (upper, upper_at..upper_at, "// 1\n"),
                    (lower, lower_at..lower_at, "// 2\n"),
                ];
                if !upper_first {
                    edits.reverse();
                }
                core.try_to_type(&edits).unwrap();

                let expected = match emptied {
                    "a" => "\n// 1\n// 2\nfn b() {}\n",
                    _ => "\nfn a() {}\n// 1\n// 2\n",
                };
                assert_eq!(core.text(OTHER_PATH), expected);
            }
        }
    }
}

/// A finding took block 1 out and gave its bytes to block 2, which a person then removed. A key that was
/// measured in block 1 before is put in neither, nor in block 3.
#[test]
fn a_key_for_a_block_that_went_into_a_removed_one_is_refused() {
    let core = Core::over(OTHER_PATH, "\nfn a() {}\nfn b() {}\nfn c() {}\n");
    core.add(OTHER_PATH, "fn a() {}");
    core.add(OTHER_PATH, "fn b() {}");
    core.add(OTHER_PATH, "fn c() {}");
    core.type_in(&core.blocks()[0], 0..9, "");
    core.follow();
    let blank = core.blocks().remove(0);
    assert_eq!(blank.text, "\n");
    core.settle(OTHER_PATH);
    assert_eq!(core.blocks()[0].text, "\nfn b() {}\n");

    remove_block(&core.documents, &DocumentName::main(), BlockNumber(2)).unwrap();
    let before = core.text(OTHER_PATH);

    for range in [0..0, 0..1, 1..1] {
        let typed = core.try_to_type(&[(&blank, range, "x")]);
        assert_eq!(typed, Err(text_changed(OTHER_PATH)));
    }
    assert_eq!(core.text(OTHER_PATH), before);
}

/// The block of another file that is above in the order says nothing of the place, as a finding in its own
/// file moves it.
#[test]
fn texts_typed_at_one_byte_keep_their_order_whatever_is_found_in_another_file() {
    let core = Core::over(OTHER_PATH, "\nfn a() {}\nfn b() {}\n");
    core.make("src/third.rs", "fn c() {}\n");
    core.follow();
    core.add(OTHER_PATH, "fn a() {}");
    core.add(OTHER_PATH, "fn b() {}");
    core.add("src/third.rs", "fn c() {}");
    core.type_in(&core.blocks()[0], 0..10, "");
    core.follow();
    let [upper, lower, c] = &core.blocks()[..] else {
        panic!("three blocks");
    };
    core.settle(OTHER_PATH);
    core.type_in(c, 10..10, "\nfn d() {}\n");
    core.follow();
    core.settle("src/third.rs");
    assert_eq!(numbers(&core.blocks()), [2, 3, 4]);

    core.try_to_type(&[(upper, 0..0, "// 1\n"), (lower, 0..0, "// 2\n")])
        .unwrap();

    assert_eq!(core.text(OTHER_PATH), "\n// 1\n// 2\nfn b() {}\n");
}

// The number of a finding

/// `now`, `at` and a block of another file. A function typed below `now` is divided off, and `at`, whose own
/// edges stay, has the new number too.
#[test]
fn a_finding_that_makes_a_block_has_a_number_in_every_block_of_the_file() {
    let (core, now) = Core::with_now();
    core.add(A_PATH, FN_AT);
    core.disk.write(OTHER_PATH, "fn a() {}\n");
    core.add(OTHER_PATH, "fn a() {}");

    core.type_in(&now, 58..58, LATER);
    core.follow();
    let findings_before: Vec<FindingNumber> = findings(&core.blocks());
    let told = core.settle(A_PATH);

    let blocks = core.blocks();
    assert_eq!(numbers(&blocks), [1, 4, 2, 3]);
    assert_eq!(findings_before, [0, 0, 0].map(FindingNumber));
    assert_eq!(findings(&blocks), [1, 1, 1, 0].map(FindingNumber));
    assert_eq!(told, [changed(&[1, 4, 2, 3], &blocks[..3])]);
}

#[test]
fn a_finding_that_only_labels_a_block_anew_has_no_number() {
    let (core, now) = Core::with_now();

    core.type_in(&now, 7..10, "later");
    core.follow();
    let told = core.settle(A_PATH);

    let block = core.block();
    assert_eq!(block.first_line, "fn later(&self) -> SystemTime {");
    assert_eq!(block.finding, FindingNumber(0));
    assert_eq!(told, [changed(&[1], &[block])]);
}

fn findings(blocks: &[BlockNow]) -> Vec<FindingNumber> {
    blocks.iter().map(|block| block.finding).collect()
}

/// Version A with `now` emptied in its block, and saved.
fn with_now_emptied() -> Core {
    let (core, now) = Core::with_now();
    core.type_in(&now, 0..58, "");
    core.follow();
    core.settle(A_PATH);
    core.save();
    core.follow();
    core
}

#[test]
fn an_emptied_block_shows_its_function_when_a_checkout_brings_it_back() {
    let core = with_now_emptied();

    let told = core.checkout(A_PATH, VERSION_A);

    let block = core.block();
    assert_eq!(
        (&*block.text, block.lines),
        (&VERSION_A[LINES_OF_NOW], (35, 37))
    );
    assert_eq!(but_for_changes(told), [changed(&[1], &[block])]);
}

/// Its place is gone with the bytes around it, and nothing says where it is once they are back.
#[test]
fn an_emptied_block_is_lost_when_its_file_is_seen_half_written() {
    for half in ["", "//! A cl"] {
        let core = with_now_emptied();

        let told = core.checkout(A_PATH, half);
        core.checkout(A_PATH, &without_now());

        assert_eq!(but_for_changes(told), [lost(1)], "{half}");
        assert_eq!(core.block().state, BlockState::Lost, "{half}");
        core.checkout(A_PATH, VERSION_A);
        assert_eq!(core.block().text, VERSION_A[LINES_OF_NOW], "{half}");
    }
}

#[test]
fn an_emptied_block_stays_where_it_is_when_an_agent_replaces_the_function_above() {
    let core = with_now_emptied();
    let at = "pub fn at(time: SystemTime) -> Self {\n        Self { time }\n    }";
    let with_a_line_more = at.replacen("Self { time }", "// one\n        Self { time }", 1);

    core.agent_replaces(A_PATH, FN_AT, &with_a_line_more);
    core.follow();
    core.type_in(&core.block(), 0..0, &format!("    {FN_LATER}\n"));

    let with_later = format!(
        "{}    {FN_LATER}\n{}",
        &VERSION_A[..LINES_OF_NOW.start],
        &VERSION_A[LINES_OF_NOW.end..]
    );
    assert_eq!(
        core.text(A_PATH),
        with_later.replacen(at, &with_a_line_more, 1)
    );
}

/// The emptied block is the higher of the two, and both are looked for. The one with a text is first.
#[test]
fn an_emptied_block_is_lost_when_another_has_its_node() {
    let core = Core::over(OTHER_PATH, "fn a() {}\n\nfn b() {}\n");
    let a = core.add(OTHER_PATH, "fn a() {}");
    let b = core.add(OTHER_PATH, "fn b() {}");
    core.try_to_type(&[(&a, 0..10, ""), (&b, 3..4, "a")])
        .unwrap();
    core.follow();
    core.settle(OTHER_PATH);
    core.save();

    core.checkout(OTHER_PATH, "// top\n\nfn a() {}\n");

    let blocks = core.blocks();
    assert_eq!(states(&blocks), [BlockState::Lost, BlockState::Shown]);
    assert_eq!(blocks[1].text, "// top\n\nfn a() {}\n"[8..]);
}

// Text typed after a guess, before the node is found

/// `text` with one line more at its top.
fn with_a_line_above(text: &str) -> String {
    format!("// one\n{text}")
}

/// A key typed before the core has looked at the disk takes the disk's change in itself.
#[test]
fn a_function_typed_in_an_emptied_block_before_the_look_at_the_disk_is_shown() {
    let core = with_now_emptied();

    core.disk.write(A_PATH, &with_a_line_above(&without_now()));
    core.type_in(&core.block(), 0..0, "    fn fresh() {}\n");
    core.look_and_follow();
    core.settle(A_PATH);

    assert_shows_fresh(&core.block());
}

#[test]
fn a_function_typed_in_an_emptied_block_after_the_look_at_the_disk_is_shown() {
    let core = with_now_emptied();

    core.disk.write(A_PATH, &with_a_line_above(&without_now()));
    core.look();
    core.type_in(&core.block(), 0..0, "    fn fresh() {}\n");
    core.follow();
    core.settle(A_PATH);

    assert_shows_fresh(&core.block());
}

fn assert_shows_fresh(block: &BlockNow) {
    assert_eq!(
        (&block.state, &*block.text),
        (&BlockState::Shown, "    fn fresh() {}\n")
    );
    assert_eq!(block.first_line, "fn fresh() {}");
}

/// Without its line end `fresh` stands on the line of the bracket below the block, and fills no line of
/// its own. So the block has the text and goes on with the label of `now`, until the line end is typed.
#[test]
fn a_function_typed_without_its_line_end_after_a_guess_stays_in_its_block() {
    let core = with_now_emptied();

    core.disk.write(A_PATH, &with_a_line_above(&without_now()));
    core.type_in(&core.block(), 0..0, "    fn fresh() {}");
    core.look_and_follow();
    core.settle(A_PATH);
    let on_the_line_of_the_bracket = core.block();
    core.type_in(&on_the_line_of_the_bracket, 17..17, "\n");
    core.follow();
    core.settle(A_PATH);

    assert_eq!(on_the_line_of_the_bracket.text, "    fn fresh() {}");
    assert_eq!(on_the_line_of_the_bracket.first_line, FN_NOW);
    assert_shows_fresh(&core.block());
}

#[test]
fn a_function_typed_below_now_before_the_look_at_the_disk_becomes_a_block() {
    let (core, now) = Core::with_now();

    core.disk.write(A_PATH, &with_a_line_above(VERSION_A));
    core.type_in(&now, 58..58, LATER);
    core.look_and_follow();
    core.settle(A_PATH);

    let blocks = core.blocks();
    assert_eq!(numbers(&blocks), [1, 2]);
    let expected = [&*format!("{}\n", now.text), "    fn later(&self) {}\n"];
    assert_eq!(texts(&blocks), expected);
}

/// The second checkout is a guess over the whole file, so the block is looked for by its mark again, and is
/// the lines of `now` and no more.
#[test]
fn a_guess_after_the_typing_makes_the_edges_unknown_again() {
    let (core, now) = Core::with_now();
    core.disk.write(A_PATH, &with_a_line_above(VERSION_A));
    core.type_in(&now, 58..58, LATER);
    core.save();

    let with_two_lines_above = with_a_line_above(&core.text(A_PATH));
    core.disk.write(A_PATH, &with_two_lines_above);
    core.look_and_follow();
    core.settle(A_PATH);

    assert_eq!(core.text(A_PATH), with_two_lines_above);
    assert_eq!(core.block().text, now.text);
}

// Files that do not parse

#[test]
fn a_file_broken_by_typing_keeps_its_blocks() {
    let (core, now) = Core::with_now();

    core.type_in(&now, 51..51, "(");
    core.follow();
    let told = core.settle(A_PATH);

    assert_eq!(told, []);
    assert_eq!(core.block().state, BlockState::Shown);
    assert_eq!(core.block().text.len(), 59);
}

#[test]
fn one_broken_on_the_disk_loses_them_until_it_parses() {
    let (core, now) = Core::with_now();
    let broken = VERSION_A.replacen("self.time\n", "self.time(\n", 1);

    let told = core.checkout(A_PATH, &broken);
    let while_broken = core.block();
    core.checkout(A_PATH, VERSION_A);

    assert_eq!(but_for_changes(told), [lost(1)]);
    assert_eq!(while_broken.state, BlockState::Lost);
    assert_eq!(core.block().text, now.text);
}

// Files that go, come back, are made or are renamed

#[test]
fn a_file_gone_with_unsaved_edits_is_shown() {
    let (core, now) = Core::with_now();
    core.type_in(&now, 58..58, "\n");
    core.follow();
    core.settle(A_PATH);

    let told = core.gone(A_PATH);

    assert_eq!(told, []);
    assert_eq!(core.block().state, BlockState::Shown);
    assert_eq!(core.block().text, format!("{}\n", now.text));
}

#[test]
fn a_file_made_where_one_went_has_its_blocks_looked_for() {
    let (core, now) = Core::with_now();

    let gone = core.gone(A_PATH);
    core.make(A_PATH, &format!("// new\n{VERSION_A}"));
    let made = core.follow();

    assert_eq!(gone, [lost(1)]);
    let block = core.block();
    assert_eq!((&block.text, block.lines), (&now.text, (36, 38)));
    assert_eq!(made, [changed(&[1], &[block])]);
}

#[test]
fn a_rename_loses_the_blocks_of_the_old_path_and_finds_those_of_the_new() {
    let (core, now) = Core::with_now();
    core.disk.write(
        OTHER_PATH,
        "impl A {\n    fn now(&self) -> SystemTime {\n    }\n}\n",
    );
    core.add(OTHER_PATH, FN_NOW);
    core.gone(OTHER_PATH);

    core.rename(A_PATH, OTHER_PATH);
    let told = core.follow();

    let blocks = core.blocks();
    assert_eq!(states(&blocks), [BlockState::Lost, BlockState::Shown]);
    assert_eq!(blocks[1].text, now.text);
    assert_eq!(told, [lost(1), changed(&[1, 2], &blocks[1..])]);
}

/// A block of a whole file needs no node. It is shown as soon as its file has a text again, though what
/// was typed there does not parse.
#[test]
fn a_whole_file_that_is_back_is_told_while_what_is_typed_in_it_does_not_parse() {
    let core = Core::over_version_a();
    core.try_to_add(A_PATH, core.whole_of(A_PATH)).unwrap();
    let gone = core.gone(A_PATH);
    core.disk.write(A_PATH, VERSION_A);
    core.look();
    core.type_in(&core.block(), 1037..1037, "(");

    let told = core.follow();
    let settled = core.settle(A_PATH);

    let block = core.block();
    assert_eq!(gone, [lost(1)]);
    assert_eq!((&block.state, block.text.len()), (&BlockState::Shown, 1047));
    assert_eq!(told, [changed(&[1], &[block])]);
    assert_eq!(settled, []);
}

#[test]
fn a_whole_file_is_told_when_one_broken_by_typing_is_renamed_to_its_path() {
    let core = Core::over_version_a();
    core.try_to_add(A_PATH, core.whole_of(A_PATH)).unwrap();
    core.disk.write(OTHER_PATH, "fn b() {}\n");
    let other = core.whole_of(OTHER_PATH);
    core.try_to_add(OTHER_PATH, other).unwrap();
    core.gone(OTHER_PATH);
    core.type_in(&core.blocks()[0], 1037..1037, "(");
    core.follow();

    core.rename(A_PATH, OTHER_PATH);
    let told = core.follow();

    let blocks = core.blocks();
    assert_eq!(states(&blocks), [BlockState::Lost, BlockState::Shown]);
    assert_eq!(blocks[1].text.len(), 1047);
    assert_eq!(told, [lost(1), changed(&[1, 2], &blocks[1..])]);
}

#[test]
fn an_unreadable_file_is_told() {
    let (core, now) = Core::with_now();
    core.add(A_PATH, FN_AT);

    core.disk.write_bytes(A_PATH, &[0x66, 0xff]);
    let told = core.look_and_follow();
    let unreadable = core.blocks();
    let back = core.checkout(A_PATH, VERSION_A);

    let reason = Refusal::NotUtf8 { file: file(A_PATH) };
    let state = BlockState::Unreadable { reason };
    assert_eq!(states(&unreadable), [state.clone(), state]);
    assert_eq!(told, [changed(&[1, 2], &unreadable)]);
    assert_eq!(core.blocks()[0].text, now.text);
    assert_eq!(back, [changed(&[1, 2], &core.blocks())]);
}

/// Each way of not being there is told, whichever came before it.
#[test]
fn an_unreadable_file_that_goes_loses_its_block() {
    let (core, _) = Core::with_now();
    core.disk.write_bytes(A_PATH, &[0x66, 0xff]);
    core.look_and_follow();

    assert_eq!(core.gone(A_PATH), [lost(1)]);
    assert_eq!(but_for_changes(core.checkout(A_PATH, &without_now())), []);
    assert_eq!(core.block().state, BlockState::Lost);
}

#[test]
fn a_reading_shows_no_text_that_no_command_took_in() {
    let (core, now) = Core::with_now();
    core.disk.write(A_PATH, &with_another_body());

    let not_taken_in = core.block();
    core.look_and_follow();

    assert_eq!(not_taken_in, now);
    assert!(core.block().text.contains("SystemTime::now()"));
}

// What is told, and what waits

#[test]
fn a_finding_that_changes_nothing_tells_nothing() {
    let (core, now) = Core::with_now();
    core.add(A_PATH, FN_AT);

    core.type_in(&now, 51..51, " ");
    let typed = core.follow();
    let settled = core.settle(A_PATH);

    assert_eq!(but_for_changes(typed), []);
    assert_eq!(settled, []);
}

#[test]
fn a_new_first_line_is_told() {
    let (core, now) = Core::with_now();

    core.type_in(&now, 7..10, "then");
    core.follow();
    let told = core.settle(A_PATH);

    let block = core.block();
    assert_eq!(block.first_line, "fn then(&self) -> SystemTime {");
    assert_eq!(told, [changed(&[1], &[block])]);
}

#[test]
fn a_lost_block_cannot_be_typed_in_and_goes_away_for_the_whole_file_alone() {
    let (core, now) = Core::with_now();
    core.checkout(A_PATH, &without_now());

    let typed = core.try_to_type(&[(&now, 0..0, "x")]);
    let at = core.add(A_PATH, FN_AT);
    let with_at = numbers(&core.blocks());
    let whole = core.whole_of(A_PATH);
    core.try_to_add(A_PATH, whole).unwrap();

    let block = now.number;
    assert_eq!(typed, Err(DocumentsRefusal::BlockNotShown { block }));
    assert_eq!(at.number, BlockNumber(2));
    assert_eq!(with_at, [1, 2]);
    assert_eq!(numbers(&core.blocks()), [3]);
}

/// A change waits to be followed. The new block is measured after it, and the other is taken there first.
#[test]
fn a_block_is_added_beside_one_with_a_change_to_follow() {
    let (core, now) = Core::with_now();
    core.agent_replaces(
        A_PATH,
        FN_AT,
        "pub fn at(t: SystemTime) -> Self {\n        Self { time: t }\n    }",
    );

    let added = core.add(A_PATH, "pub fn at(t: SystemTime) -> Self {");
    let told = core.follow();

    assert_eq!(added.number, BlockNumber(2));
    assert_eq!(core.blocks()[0].text, now.text);
    assert_eq!(
        told.len(),
        1,
        "the change is told of block 1 alone: {told:?}"
    );
}

/// Two changes of the list wait to be told as somebody reads the document. The first names block 1, which the
/// reading has no more.
#[test]
fn a_reading_that_overtakes_what_waits_passes_over_it() {
    let core = Core::with_now_and_later();
    told(&core.documents);
    core.add(A_PATH, FN_AT);
    remove_block(&core.documents, &DocumentName::main(), BlockNumber(1)).unwrap();

    let mut reading = Reading::of(core.document());
    let waited = told(&core.documents);
    let told_of = waited.len();
    waited.into_iter().for_each(|event| reading.take(event));

    let read = core.document();
    assert_eq!(told_of, 2);
    assert_eq!(numbers(&read.blocks), [2, 3]);
    assert_eq!((reading.list, reading.copy.0), (read.list, read.blocks));
}

/// What was announced is never followed, as after a panic.
#[test]
fn catching_up_finds_the_blocks_again() {
    let (core, now) = Core::with_now();
    core.type_in(&now, 58..58, LATER);
    settle(&core.workspace, &file(A_PATH)).unwrap();
    core.announced.take();

    catch_up(&core.documents);

    assert_eq!(numbers(&core.blocks()), [1, 2]);
}

#[test]
fn catching_up_loses_the_blocks_of_a_file_that_went() {
    let (core, _) = Core::with_now();
    core.disk.delete(A_PATH);
    core.look();
    core.announced.take();

    catch_up(&core.documents);
    let back = core.checkout(A_PATH, VERSION_A);

    assert_eq!(back, [changed(&[1], &[core.block()])]);
}

// All that happens to blocks, at random

/// A file whose blocks go through the random runs, and what others may put in it.
struct Scene {
    text: String,
    /// The nodes that are blocks at first: the first line of each, and which of the nodes that begin so it is,
    /// from 1.
    blocks: &'static [(&'static str, usize)],
    /// What another program may put in the file's place, the text as it is at first among them.
    on_the_disk: Vec<String>,
    /// The first line of a node, and what an agent may put in place of it.
    by_an_agent: &'static [(&'static str, &'static str)],
}

/// Three functions at the start of a line. The first and the last begin alike, and so are looked for by one
/// label. The last two touch.
fn three_functions() -> Scene {
    let text = "fn a() {\n    1\n}\n\nfn b() {\n    2\n}\nfn a() {\n    3\n}\n";
    let two_swapped = "// top\nfn a() {\n    3\n}\nfn a() {\n    1\n}\n";
    let one_of_two_alike = "fn a() {\n    1 + 1\n}\n\nfn b() {\n    2 + 2\n}\n";
    let half_written = "fn a() {\n    1\n}\n\nfn b() {\n";
    Scene {
        text: text.to_string(),
        blocks: &[("fn a() {", 1), ("fn b() {", 1), ("fn a() {", 2)],
        on_the_disk: [text, two_swapped, one_of_two_alike, half_written]
            .map(String::from)
            .to_vec(),
        by_an_agent: &[
            ("fn a() {", "fn a() {}"),
            ("fn b() {", "fn b() {\n    2 + 2\n}\n\nfn helper() {}"),
            ("3", "3 + 3"),
        ],
    }
}

/// Version A with the functions `at` and `now`, each in an `impl`. An agent replaces that of `now` too.
fn two_functions_in_impls() -> Scene {
    let half_written = VERSION_A[..LINES_OF_NOW.start + 40].to_string();
    Scene {
        text: VERSION_A.to_string(),
        blocks: &[(FN_AT, 1), (FN_NOW, 1)],
        on_the_disk: vec![
            VERSION_A.to_string(),
            with_another_body(),
            without_now(),
            with_a_line_above(VERSION_A),
            half_written,
        ],
        by_an_agent: &[
            (FN_NOW, "fn now(&self) {}\n\n    fn then(&self) {}"),
            ("self.time", "SystemTime::now()"),
            (
                "impl Clock for FixedClock {",
                "impl Clock for FixedClock {}",
            ),
            (
                "impl Clock for FixedClock {",
                "impl Clock for FixedClock {\n    fn first(&self) {}\n    fn now(&self) -> SystemTime {\n        \
                 self.time\n    }\n}",
            ),
        ],
    }
}

/// What a person types. A `#` stands for a number of its own, so that the text can be found again.
const TYPED: [&str; 9] = [
    "",
    "\n",
    "}",
    "#",
    "// #\n",
    "fn #() {}\n",
    "\n    fn #() {}",
    "\n    // #",
    "\nfn #() {\n    1\n}\n",
];

/// Where in a text something is typed.
#[derive(Clone, Debug)]
enum Spot {
    /// Before the last line end, where `o` opens a line.
    EndOfTheLastLine,
    End,
    All,
    /// In place of so many bytes.
    At(Index, usize),
}

impl Spot {
    fn in_text(&self, text: &str) -> Range<usize> {
        let end_of_the_last_line = text.strip_suffix('\n').unwrap_or(text).len();
        match self {
            Spot::EndOfTheLastLine => end_of_the_last_line..end_of_the_last_line,
            Spot::End => text.len()..text.len(),
            Spot::All => 0..text.len(),
            Spot::At(at, taken) => {
                let start = at.index(text.len() + 1);
                start..text.len().min(start + taken)
            }
        }
    }
}

/// Something that happens. What it announces is followed at a later `Follow`, `Settle`, `Goes` or
/// `IsNoText`.
#[derive(Clone, Debug)]
enum Step {
    /// A person types in one of the blocks shown.
    Type(Index, Spot, &'static str),
    Undo,
    Redo,
    Save,
    /// A person adds a node of the file that no block is in the way of.
    Add(Index, Place),
    Remove(Index),
    /// An agent replaces a node, which is a guess.
    Replace(Index),
    /// An agent puts a text somewhere in the file, exactly.
    Put(Spot, &'static str),
    /// An agent makes the file, if it is gone.
    Make,
    /// Another program writes the file. Nobody has looked yet.
    Write(Index),
    Look,
    Goes,
    IsNoText,
    Follow,
    /// The file is settled, and all is followed.
    Settle,
    /// Somebody begins to watch, and reads the document.
    Watch,
    /// From now on what is to be told waits in line, as when another thread is slow to hand it over.
    HoldBack,
    /// All that waits in line is handed over, and what comes next is told at once.
    HandOver,
    /// Somebody who watches reads the document again. What waits in line then is told to them after.
    Read,
}

fn spot() -> impl Strategy<Value = Spot> {
    let taken = (0..30_usize).prop_map(|taken| taken.saturating_sub(10));
    prop_oneof![
        2 => Just(Spot::EndOfTheLastLine),
        2 => Just(Spot::End),
        1 => Just(Spot::All),
        4 => (any::<Index>(), taken).prop_map(|(at, taken)| Spot::At(at, taken)),
    ]
}

fn step() -> impl Strategy<Value = Step> {
    let typed = || select(&TYPED[..]);
    let place = select(vec![Place::Top, Place::Bottom]);
    prop_oneof![
        10 => (any::<Index>(), spot(), typed()).prop_map(|(block, at, text)| Step::Type(block, at, text)),
        3 => Just(Step::Undo),
        1 => Just(Step::Redo),
        2 => Just(Step::Save),
        2 => (any::<Index>(), place).prop_map(|(node, place)| Step::Add(node, place)),
        1 => any::<Index>().prop_map(Step::Remove),
        2 => any::<Index>().prop_map(Step::Replace),
        1 => (spot(), select(vec!["\n", "// by an agent\n"])).prop_map(|(at, text)| Step::Put(at, text)),
        1 => Just(Step::Make),
        3 => any::<Index>().prop_map(Step::Write),
        2 => Just(Step::Look),
        1 => Just(Step::Goes),
        1 => Just(Step::IsNoText),
        3 => Just(Step::Follow),
        8 => Just(Step::Settle),
        1 => Just(Step::Watch),
        2 => Just(Step::HoldBack),
        3 => Just(Step::HandOver),
        3 => Just(Step::Read),
    ]
}

/// A scene as it is played, and who watches it.
struct Run {
    scene: Scene,
    core: Core,
    watching: Watching,
    /// Who also watches, and reads the document at any time.
    reading: Reading,
    /// Whether what is to be told waits in line. The copies are the document again once it is handed over.
    is_held_back: bool,
    /// What was announced and is not followed yet.
    waiting: Vec<Event>,
    /// The texts typed that are to be in a block, each with the change that typed it.
    marks: Vec<(String, ChangeNumber)>,
    marks_made: usize,
    /// Whether a guess came since the nodes of the blocks were last found. Their edges may then be unknown.
    is_guessed: bool,
    /// Whether something was typed since the file was last settled. A block may then hold more than one node.
    is_typed: bool,
}

impl Run {
    fn of(scene: Scene) -> Run {
        let core = Core::over(A_PATH, &scene.text);
        for (first_line, nth) in scene.blocks {
            let node = core.nth_node(A_PATH, first_line, *nth);
            core.try_to_add(A_PATH, node).unwrap();
        }
        told(&core.documents);
        Run {
            watching: Watching(core.blocks()),
            reading: Reading::of(core.document()),
            is_held_back: false,
            scene,
            core,
            waiting: Vec::new(),
            marks: Vec::new(),
            marks_made: 0,
            is_guessed: false,
            is_typed: false,
        }
    }

    /// Does `step`, and holds what comes of it against what is to be so after every step.
    fn play(&mut self, step: &Step) {
        self.is_typed |= matches!(
            step,
            Step::Type(..) | Step::Undo | Step::Redo | Step::Put(..)
        );
        match step {
            Step::Type(block, at, text) => self.type_in_a_block(block, at, text),
            Step::Undo => drop(self.core.try_to_undo()),
            Step::Redo => drop(self.core.try_to_redo()),
            Step::Save => self.core.save(),
            Step::Add(node, place) => self.add(node, *place),
            Step::Remove(block) => self.remove(block),
            Step::Replace(which) => self.an_agent_replaces(which),
            Step::Put(at, text) => self.an_agent_puts(at, text),
            Step::Make => drop(self.core.try_to_make(A_PATH, &self.scene.text)),
            Step::Write(which) => {
                let text = which.get(&self.scene.on_the_disk);
                self.core.disk.write(A_PATH, text);
            }
            Step::Look => self.core.look(),
            Step::Goes => {
                self.core.disk.delete(A_PATH);
                self.core.look();
            }
            Step::IsNoText => {
                self.core.disk.write_bytes(A_PATH, &[0x66, 0xff]);
                self.core.look();
            }
            Step::Follow => self.follow(),
            Step::Settle => self.settle(),
            // All that was put in line is told first, so the reading and what is told later are in one
            // order without a number.
            Step::Watch => {
                self.hand_over();
                self.watching = Watching(self.core.blocks());
            }
            Step::HoldBack => self.is_held_back = true,
            Step::HandOver => self.hand_over(),
            Step::Read => self.reading = Reading::of(self.core.document()),
        }
        self.hear();
        self.tell();
        self.forget_marks_that_left_the_file();
        self.assert_no_two_blocks_share_a_byte();
        self.assert_the_copies_are_the_document();
        if self.waiting.is_empty() && !self.is_typed {
            self.assert_each_block_holds_one_node();
        }
    }

    fn type_in_a_block(&mut self, block: &Index, at: &Spot, text: &str) {
        let shown = self.blocks_shown();
        if shown.is_empty() {
            return;
        }
        let block = block.get(&shown);
        self.marks_made += 1;
        let mark = format!("m{}_", self.marks_made);
        let has_a_mark = text.contains('#');
        let text = text.replace('#', &mark);
        // A key is refused where the disk has changed under unsaved edits.
        let typed = self
            .core
            .try_to_type(&[(block, at.in_text(&block.text), &text)]);
        if let (Ok(typed), true) = (typed, has_a_mark) {
            self.marks.push((mark, typed.made[0].1));
        }
    }

    /// Adds any node, also one that a block shows, or one that takes the place of others.
    fn add(&mut self, node: &Index, place: Place) {
        // Refused while the file is gone, or has changed on the disk and nobody has looked.
        let nodes = nodes_to_add(&self.core.documents, &DocumentName::main(), &file(A_PATH));
        let nodes = nodes.unwrap_or_default();
        if !nodes.is_empty() {
            let request = AddBlockRequest {
                document: DocumentName::main(),
                file: file(A_PATH),
                node: Some(held(node.get(&nodes).node.id)),
                at: None,
                place,
            };
            // Refused when a block shows only a part of it.
            let _ = add_block(&self.core.documents, &request);
            self.tell();
        }
    }

    /// Takes a block out. What was typed in it is in no block then, as the person asked.
    fn remove(&mut self, block: &Index) {
        let blocks = self.core.blocks();
        if blocks.is_empty() {
            return;
        }
        let block = block.get(&blocks);
        // Refused for the last one, with unsaved edits in the file.
        if remove_block(&self.core.documents, &DocumentName::main(), block.number).is_ok() {
            self.marks.retain(|(mark, _)| !block.text.contains(mark));
        }
        self.tell();
    }

    fn an_agent_replaces(&self, which: &Index) {
        let (first_line, text) = which.get(self.scene.by_an_agent);
        // There is none while the file is gone or broken, or once it was changed.
        if let Some(node) = self.core.nodes_that_begin(A_PATH, first_line).first() {
            // Refused where the disk has changed under unsaved edits.
            let _ = self.core.try_to_replace(A_PATH, held(node.id), text);
        }
    }

    fn an_agent_puts(&self, at: &Spot, text: &str) {
        let Ok(now) = file_text(&self.core.workspace, &file(A_PATH)) else {
            return;
        };
        let start = at.in_text(&now.text).start;
        let request = EditTextRequest {
            edits: vec![TextEdit {
                file: file(A_PATH),
                version: HexStart::parse(&now.version.to_string()).unwrap(),
                time: TimeOfTheVersion::Latest,
                range: start..start,
                text: text.to_string(),
            }],
            author: AGENT,
        };
        // Refused where the disk has changed under unsaved edits.
        let _ = edit_text(&self.core.workspace, &request);
    }

    /// Follows all that was announced. Whoever watches then has the document. While no guess came since the
    /// last finding, no byte that was in a block is in none.
    fn follow(&mut self) {
        self.hear();
        let events = mem::take(&mut self.waiting);
        self.is_guessed |= events.iter().any(is_a_guess);
        let guesses = events.iter().filter(|event| is_a_guess(event));
        for guess in guesses {
            self.marks.retain(|(_, typed)| came_after(*typed, guess));
        }
        let before = self.core.blocks();

        follow_changes(&self.core.documents, &events);
        self.tell();

        self.assert_the_copies_are_the_document();
        if !self.is_guessed {
            self.assert_none_left(&before, &self.core.blocks());
        }
    }

    /// Takes in what was announced. It waits to be followed.
    fn hear(&mut self) {
        self.waiting.extend(self.core.announced.take());
    }

    /// Settles the file and follows that. If it parses the nodes of the blocks are found then: each block
    /// holds one, which is checked after the step, and each text typed is in one.
    fn settle(&mut self) {
        self.follow();
        // Refused while the file is gone.
        let settled = settle(&self.core.workspace, &file(A_PATH));
        self.follow();
        if let Ok(Settled::Recorded | Settled::NothingToSettle) = settled {
            self.is_guessed = false;
            self.is_typed = false;
            self.assert_the_marks_are_in_blocks();
        }
    }

    fn hand_over(&mut self) {
        self.is_held_back = false;
        self.tell();
    }

    fn tell(&mut self) {
        if self.is_held_back {
            return;
        }
        for event in told(&self.core.documents) {
            self.watching.take(event.clone());
            self.reading.take(event);
        }
    }

    fn blocks_shown(&self) -> Vec<BlockNow> {
        let mut blocks = self.core.blocks();
        blocks.retain(|block| block.state == BlockState::Shown);
        blocks
    }

    /// The file's text as the core holds it, if it does.
    fn held_text(&self) -> Option<String> {
        let request = ChangesAfterRequest {
            file: file(A_PATH),
            after: LastChange::NoneYet,
        };
        let now = text_and_changes(&self.core.workspace, &request);
        now.ok().map(|now| now.text.text)
    }

    fn forget_marks_that_left_the_file(&mut self) {
        let text = self.held_text().unwrap_or_default();
        self.marks.retain(|(mark, _)| text.contains(mark));
    }

    fn assert_no_two_blocks_share_a_byte(&self) {
        let shown = self.blocks_shown();
        let text = self.held_text().unwrap_or_default();
        for (at, one) in shown.iter().enumerate() {
            for other in &shown[at + 1..] {
                assert!(
                    one_above_the_other(&text, one, other)
                        || one_above_the_other(&text, other, one),
                    "{one:?} and {other:?} share a byte"
                );
            }
        }
    }

    /// Checks what a window has that was told all so far. Its blocks are the document's, in the same order, and
    /// each that holds the same changes is the same. Once nothing waits to be followed, all are.
    fn assert_the_copies_are_the_document(&self) {
        if self.is_held_back {
            return;
        }
        let read = self.core.document();
        self.assert_is_as_read(&self.watching, &read.blocks);
        self.assert_is_as_read(&self.reading.copy, &read.blocks);
        assert_eq!(self.reading.list, read.list);
    }

    fn assert_is_as_read(&self, copy: &Watching, read: &[BlockNow]) {
        assert_eq!(numbers(&copy.0), numbers(read));
        // A key takes its block through what waits, and a text that cannot be read is seen by whoever reads.
        // Both are told once they are followed.
        let has_no_text = |event: &Event| {
            matches!(
                event,
                Event::FileDeleted { .. } | Event::FileUnreadable { .. }
            )
        };
        let a_loss_waits = self.waiting.iter().any(has_no_text);
        for (copied, read) in copy.0.iter().zip(read) {
            let holds_the_same = copied.last_change == read.last_change && !a_loss_waits;
            if self.waiting.is_empty() || holds_the_same {
                assert_eq!(as_told(copied), as_told(read), "{:?}", self.waiting);
            }
        }
    }

    /// Checks that `after`, the blocks once their nodes were looked for, hold every byte that `before` did.
    fn assert_none_left(&self, before: &[BlockNow], after: &[BlockNow]) {
        let text = self.held_text().unwrap_or_default();
        let (before, after) = (bytes_in(&text, before), bytes_in(&text, after));
        if let (Some(before), Some(after)) = (before, after) {
            assert!(
                before.is_subset(&after),
                "{before:?} are not all in {after:?}"
            );
        }
    }

    /// Checks that each block shown holds one node, whose label it has, beside comments, attributes and blanks. Two
    /// kinds of block are passed over: one that begins or ends inside a line, and one with a line that two nodes
    /// share. Neither can be parted there. One that has a part of a node may hold one more, and any label. One with no
    /// node in it keeps its label, as when a person deletes `time: SystemTime` from the block of a field and
    /// leaves the comma.
    fn assert_each_block_holds_one_node(&self) {
        let Some((all, found)) = self.nodes_of_the_file() else {
            return;
        };
        let text = self.held_text().unwrap_or_default();
        let mut of_whole_lines = self.blocks_shown();
        of_whole_lines.retain(|block| has_whole_lines(&text, block));
        for block in of_whole_lines {
            let inside = nodes_inside(&block, &found);
            if !has_a_line_of_no_node(&block, &inside) {
                assert_is_of_one_node(&block, &inside);
            } else if !two_share_a_line(&block, &all) {
                assert!(
                    inside.is_empty() || has_part_of_a_node(&block, &all),
                    "{block:?} holds a line of no node"
                );
                assert!(
                    nodes_to_divide_by(&inside).len() < 2,
                    "{block:?} is not divided"
                );
            }
        }
    }

    /// The nodes of the file, all of them and those that fill whole lines. `None` while it does not parse, or
    /// is another on the disk and nobody has looked.
    fn nodes_of_the_file(&self) -> Option<(Vec<NodeLine>, NodesOfWholeLines)> {
        let request = NodesRequest {
            file: file(A_PATH),
            kind: None,
            lines: None,
        };
        let all = nodes(&self.core.workspace, &request).ok()?;
        let found = nodes_of_whole_lines(&self.core.workspace, &file(A_PATH)).ok()?;
        let parses = found.nodes.len() > 1;
        let is_of_one_text = all[0].id.version == found.nodes[0].1.version;
        (parses && is_of_one_text).then_some((all, found))
    }

    fn assert_the_marks_are_in_blocks(&self) {
        let shown = self.blocks_shown();
        for (mark, _) in &self.marks {
            assert!(
                shown.iter().any(|block| block.text.contains(mark)),
                "{mark} was typed and is in none of {shown:?}"
            );
        }
    }
}

/// Whether the blocks are looked for by their marks after `event`: a guess is among its edits, or there is
/// no text to follow them through.
fn is_a_guess(event: &Event) -> bool {
    match event {
        Event::FileChanged { edits, .. } => {
            let mut edits = edits.iter();
            edits.any(|edit| matches!(edit, Edit::Guessed { .. }))
        }
        Event::FileDeleted { .. } | Event::FileUnreadable { .. } => true,
        _ => false,
    }
}

/// Whether the change `typed` came after `guess`, or took it in itself.
fn came_after(typed: ChangeNumber, guess: &Event) -> bool {
    match guess {
        Event::FileChanged { number, .. } => typed >= *number,
        _ => false,
    }
}

/// The bytes of `text` that `blocks` show. `None` when a block's text is on its first line twice, so that it
/// is not known which bytes it shows.
fn bytes_in(text: &str, blocks: &[BlockNow]) -> Option<BTreeSet<usize>> {
    let with_a_text = blocks.iter().filter(|block| !block.text.is_empty());
    let places = with_a_text.map(|block| match &places_of(text, block)[..] {
        [place] => Some(place.clone()),
        _ => None,
    });
    let places: Vec<Range<usize>> = places.collect::<Option<_>>()?;
    Some(places.into_iter().flatten().collect())
}

/// The nodes that fill whole lines and lie on the lines of `block`: the file itself for a block of the whole
/// file, and the others for any other.
fn nodes_inside<'a>(block: &BlockNow, found: &'a NodesOfWholeLines) -> Vec<&'a NodeLine> {
    let nodes = found.nodes.iter().map(|(node, _)| node);
    let is_inside = |node: &&NodeLine| {
        (node.kind == "file") == (block.kind == "file")
            && block.lines.0 <= node.lines.0
            && node.lines.1 <= block.lines.1
    };
    nodes.filter(is_inside).collect()
}

/// Whether one of `nodes` begins or ends in `block` and reaches out of it, as when a person deletes the bracket of
/// `now` and types one in the block below.
fn has_part_of_a_node(block: &BlockNow, nodes: &[NodeLine]) -> bool {
    let (first, last) = block.lines;
    let is_in_it = |line: usize| first <= line && line <= last;
    let mut but_for_roots = nodes.iter().filter(|node| !is_a_root(node));
    but_for_roots.any(|node| is_in_it(node.lines.0) != is_in_it(node.lines.1))
}

/// Whether `node` is the file's own, or the one of its grammar below it.
fn is_a_root(node: &NodeLine) -> bool {
    ["file", "source_file"].contains(&node.kind.as_str())
}

/// Those of the nodes `inside` a block, down the file, that are in no other of them, comments left out.
fn nodes_to_divide_by<'a>(inside: &[&'a NodeLine]) -> Vec<&'a NodeLine> {
    let mut outermost: Vec<&NodeLine> = Vec::new();
    for node in inside {
        if outermost.last().is_none_or(|it| it.lines.1 < node.lines.0) {
            outermost.push(node);
        }
    }
    outermost.retain(|node| !is_a_comment(node));
    outermost
}

/// Whether `node` is a comment or an attribute, which is no block of its own beside another node.
fn is_a_comment(node: &NodeLine) -> bool {
    let kinds = [
        "line_comment",
        "block_comment",
        "attribute_item",
        "inner_attribute_item",
    ];
    kinds.contains(&node.kind.as_str())
}

/// Whether `block` has a line that is not blank and is in none of the nodes `inside` it. It is one that two
/// nodes share, that the block begins or ends inside, or of a node that reaches out of the block.
fn has_a_line_of_no_node(block: &BlockNow, inside: &[&NodeLine]) -> bool {
    let mut lines = (block.lines.0..).zip(block.text.lines());
    lines.any(|(line, text)| !text.trim().is_empty() && !inside.iter().any(|it| is_on(it, line)))
}

/// Whether two of `nodes` stand on one line of `block`, as `later` typed on the line of the bracket that closes
/// `now`. Only functions, their like and comments count: `self` and `time` are on one line too.
fn two_share_a_line(block: &BlockNow, nodes: &[NodeLine]) -> bool {
    let is_one_to_part = |node: &&NodeLine| {
        let ends = ["_item", "_declaration", "_statement", "_comment"];
        ends.iter().any(|end| node.kind.ends_with(end))
    };
    let parted: Vec<&NodeLine> = nodes.iter().filter(is_one_to_part).collect();
    let on_the = |line: usize| parted.iter().filter(|node| is_on(node, line)).count();
    (block.lines.0..=block.lines.1).any(|line| on_the(line) > 1)
}

fn is_on(node: &NodeLine, line: usize) -> bool {
    node.lines.0 <= line && line <= node.lines.1
}

/// Checks that `block`, all of whose lines are of the nodes `inside` it, holds one node and has its label. Beside
/// it are comments and attributes at most. A block of nothing else has the label of the first.
fn assert_is_of_one_node(block: &BlockNow, inside: &[&NodeLine]) {
    let nodes = nodes_to_divide_by(inside);
    assert!(nodes.len() < 2, "{block:?} holds {nodes:?}");
    let mut comments = inside.iter().filter(|node| is_a_comment(node));
    let own = nodes.first().or(comments.next());
    let has_its_label =
        |node: &&NodeLine| (&node.kind, &node.first_line) == (&block.kind, &block.first_line);
    assert!(
        own.is_none_or(has_its_label),
        "{block:?} has another label than {own:?}"
    );
}

/// Whether `block` begins where a line of `text`, its file, begins, and ends where one ends.
fn has_whole_lines(text: &str, block: &BlockNow) -> bool {
    let place = places_of(text, block).remove(0);
    let (above, below) = (&text[..place.start], &text[place.end..]);
    let begins = above.is_empty() || above.ends_with('\n');
    begins && (below.is_empty() || block.text.ends_with('\n'))
}

/// The blocks as a window has them that read the document once and was told all since. A change to a block
/// read as lost or unreadable is passed over: it was made before the file went. Once the file is back the
/// list has the block in full.
struct Watching(Vec<BlockNow>);

impl Watching {
    fn take(&mut self, event: DocumentEvent) {
        match event {
            DocumentEvent::BlockChanged { change, .. } => {
                let mut blocks = self.0.iter_mut();
                let block = blocks.find(|block| block.number == change.block).unwrap();
                if block.state == BlockState::Shown && !block.last_change.holds(change.number) {
                    assert_eq!(block.version, change.old);
                    assert_eq!(block.finding, change.finding);
                    block.text = after_edits(&block.text, &change.edits);
                    block.version = change.new;
                    block.lines = change.lines;
                    block.last_change = LastChange::Numbered(change.number);
                }
            }
            DocumentEvent::BlockLost { block, .. } => {
                let mut blocks = self.0.iter_mut();
                let lost = blocks.find(|held| held.number.0 == block).unwrap();
                lost.state = BlockState::Lost;
                lost.text.clear();
            }
            DocumentEvent::BlocksChanged { order, blocks, .. } => {
                self.assert_had_the_changes_of(&blocks);
                let in_full = |number: &BlockNumber| {
                    let mut told = blocks.iter().chain(&self.0);
                    told.find(|block| block.number == *number).cloned()
                };
                self.0 = order
                    .iter()
                    .map(|number| in_full(number).unwrap())
                    .collect();
            }
            _ => {}
        }
    }
    /// Checks that no block of a list has a text ahead of the changes that were told of it. A window would not know
    /// where in that text its cursor is.
    fn assert_had_the_changes_of(&self, told: &[BlockNow]) {
        let is_shown = |block: &&BlockNow| block.state == BlockState::Shown;
        for block in told.iter().filter(is_shown) {
            let mut held = self.0.iter().filter(is_shown);
            if let Some(held) = held.find(|held| held.number == block.number) {
                assert!(held.last_change >= block.last_change, "{held:?} {block:?}");
            }
        }
    }
}

/// The blocks as a window has them that reads the document at any time, also while something waits to be told
/// that the reading has already. It goes by the number of the list.
struct Reading {
    list: ListNumber,
    copy: Watching,
}

impl Reading {
    fn of(document: DocumentNow) -> Reading {
        Reading {
            list: document.list,
            copy: Watching(document.blocks),
        }
    }

    /// Passes over a list that it has, and takes the next one. None is ever missing. A change in a block that
    /// went is passed over too: the reading had the list without that block before it was told of.
    fn take(&mut self, event: DocumentEvent) {
        match &event {
            DocumentEvent::BlockLost { list, .. } | DocumentEvent::BlocksChanged { list, .. } => {
                if *list <= self.list {
                    return;
                }
                assert_eq!(*list, ListNumber(self.list.0 + 1), "a list is missing");
                self.list = *list;
            }
            DocumentEvent::BlockChanged { change, .. } => {
                if !self.copy.0.iter().any(|held| held.number == change.block) {
                    return;
                }
            }
            DocumentEvent::FileSaved { .. } => {}
        }
        self.copy.take(event);
    }
}

/// What is told of a block: all but whether it is saved, and for one with no text its label alone.
fn as_told(block: &BlockNow) -> impl PartialEq + std::fmt::Debug + use<> {
    let is_shown = block.state == BlockState::Shown;
    let text_of = || {
        (
            block.text.clone(),
            block.lines,
            block.version,
            block.finding,
        )
    };
    let text = is_shown.then(text_of);
    let label = (block.number, block.first_line.clone(), block.kind.clone());
    (label, block.state.clone(), text)
}

proptest! {
    #![proptest_config(Config {
        rng_seed: RngSeed::Fixed(20_261_228),
        failure_persistence: None,
        ..Config::default()
    })]

    /// A person types in the blocks, adds some and removes some, an agent changes the file, and other
    /// programs write it, take it away and put it back. The nodes of the blocks are looked for each time the
    /// file is settled.
    ///
    /// - No two blocks share a byte, after every step.
    /// - Whoever read the document once, and is told of all since, has it as it is. After every step they have
    ///   its blocks in its order, and each block with the changes they were told of. Once all is followed they
    ///   have all of it. While what is to be told waits in line they are behind, and have it once it is told.
    /// - Whoever reads the document again at any step, and goes by the number of its list, has the same.
    /// - After each step at which the file parses, all is followed and nothing typed waits to be settled, a
    ///   block holds one node, whose label it has, beside comments, attributes and blanks. For the blocks
    ///   that are passed over, see `assert_each_block_holds_one_node`.
    /// - No byte leaves the document when nodes are looked for, as long as no guess came.
    /// - What was typed in a block is in a block, until somebody takes it out or a guess comes.
    #[test]
    fn what_is_told_makes_a_copy_the_document(
        in_impls in any::<bool>(),
        steps in prop::collection::vec(step(), 1..32),
    ) {
        let scene = if in_impls { two_functions_in_impls() } else { three_functions() };
        let mut run = Run::of(scene);
        for step in steps.iter().chain([&Step::HandOver, &Step::Settle]) {
            run.play(step);
        }
    }
}
