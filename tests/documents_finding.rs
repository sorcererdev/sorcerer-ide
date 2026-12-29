//! A block is a node (§5.1 and §5.2 of the pieces design): once a file has new nodes, `follow_changes`
//! finds the nodes of its blocks again. A block is divided, lost, found or taken out, and that is told.

mod support;

use std::ops::Range;
use std::sync::Arc;

use proptest::prelude::*;
use proptest::sample::{Index, select};
use proptest::test_runner::{Config, RngSeed};
use sorcerer_ide::documents::commands::add_block::{AddBlockRequest, add_block};
use sorcerer_ide::documents::commands::catch_up::catch_up;
use sorcerer_ide::documents::commands::type_in_blocks::{TypeInBlocksRequest, type_in_blocks};
use sorcerer_ide::documents::commands::undo::undo;
use sorcerer_ide::documents::main::Documents;
use sorcerer_ide::documents::queries::document_text::document_text;
use sorcerer_ide::documents::{
    BlockNow, BlockNumber, BlockState, BlockTextEdit, DocumentEvent, DocumentName,
    DocumentsRefusal, FindingNumber, InGroup, Place,
};
use sorcerer_ide::kernel::hex_start::HexStart;
use sorcerer_ide::workspace::commands::create_file::{CreateFileRequest, create_file};
use sorcerer_ide::workspace::commands::rename_file::{RenameFileRequest, rename_file};
use sorcerer_ide::workspace::commands::replace_node::{ReplaceNodeRequest, replace_node};
use sorcerer_ide::workspace::commands::save_file::{SaveFileRequest, save_file};
use sorcerer_ide::workspace::commands::settle::settle;
use sorcerer_ide::workspace::commands::take_in_from_disk::{MoreWaits, take_in_from_disk};
use sorcerer_ide::workspace::main::{Announced, TestDisk, Workspace};
use sorcerer_ide::workspace::queries::file_text::file_text;
use sorcerer_ide::workspace::{Author, FilePath, HeldNode, LastChange, Refusal, SessionNumber};
use support::lines_of_nodes::{NodesRequest, nodes};
use support::{A_PATH, VERSION_A, after_edits, held, told_after};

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
            node,
            place: Place::Bottom,
        };
        add_block(&self.documents, &request)
    }

    /// The id of the outermost node whose first line is `first_line`.
    fn node(&self, path: &str, first_line: &str) -> HeldNode {
        self.nth_node(path, first_line, 1)
    }

    /// The same for the `nth` of the functions that begin so, from 1.
    fn nth_node(&self, path: &str, first_line: &str, nth: usize) -> HeldNode {
        let request = NodesRequest {
            file: file(path),
            kind: None,
            lines: None,
        };
        let nodes = nodes(&self.workspace, &request).unwrap();
        let mut alike = nodes
            .iter()
            .filter(|node| !["file", "source_file"].contains(&node.kind.as_str()))
            .filter(|node| node.first_line == first_line);
        held(alike.nth(nth - 1).unwrap().id)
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
        document_text(&self.documents, &DocumentName::main())
            .unwrap()
            .blocks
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
    ) -> Result<(), DocumentsRefusal> {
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
        type_in_blocks(&self.documents, &request).map(drop)
    }

    fn undo(&self) {
        undo(&self.documents, &DocumentName::main(), Author::Person).unwrap();
    }

    /// An agent puts `text` in place of the outermost node whose first line is `first_line`.
    fn agent_replaces(&self, path: &str, first_line: &str, text: &str) {
        let request = ReplaceNodeRequest {
            file: file(path),
            node: self.node(path, first_line),
            text: text.to_string(),
            author: AGENT,
        };
        replace_node(&self.workspace, &request).unwrap();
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
        told_after(&self.documents, &self.announced.take())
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
        let request = CreateFileRequest {
            file: file(path),
            text: text.to_string(),
            author: AGENT,
        };
        create_file(&self.workspace, &request).unwrap();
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
    }
}

/// The list of `main` changed to `order`, with `blocks` in full.
fn changed(order: &[u64], blocks: &[BlockNow]) -> DocumentEvent {
    DocumentEvent::BlocksChanged {
        document: DocumentName::main(),
        order: order.iter().copied().map(BlockNumber).collect(),
        blocks: blocks.to_vec(),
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
            assert_eq!(typed, Ok(()), "{to:?} with {typed_below:?}");
            assert_eq!(core.text(OTHER_PATH), changed.replace("one", "onXe"));
        }
    }
}

/// The byte before the key was kept, and those after it were replaced by the end of `a` and a new function.
/// The key itself takes that in.
#[test]
fn a_key_where_a_guess_begins_to_replace_stays_beside_the_byte_before_it() {
    let core = Core::over(OTHER_PATH, "fn a() {\n    one();\n}\n");
    let a = core.add(OTHER_PATH, "fn a() {");
    // The `n` of `one` is kept as that of the new `fn`.
    let changed = "fn a() {\n    1 + 2;\n    3;\n}\n\nfn k() {\n    4;\n}\n";
    core.disk.write(OTHER_PATH, changed);

    let place = a.text.find("one").unwrap();
    core.type_in(&a, place..place, "X");

    assert_eq!(core.text(OTHER_PATH), changed.replace("1 + 2", "X1 + 2"));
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
fn a_lost_block_cannot_be_typed_in_and_is_in_the_way_of_nothing_but_the_whole_file() {
    let (core, now) = Core::with_now();
    core.checkout(A_PATH, &without_now());

    let typed = core.try_to_type(&[(&now, 0..0, "x")]);
    let whole = core.whole_of(A_PATH);
    let of_the_whole = core.try_to_add(A_PATH, whole);
    let at = core.add(A_PATH, FN_AT);

    let block = now.number;
    assert_eq!(typed, Err(DocumentsRefusal::BlockNotShown { block }));
    assert!(matches!(
        of_the_whole,
        Err(DocumentsRefusal::BlockOverlaps { .. })
    ));
    assert_eq!(at.number, BlockNumber(2));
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

// Whoever watches

/// The text that is on the disk at first, and with it the three others that a checkout may put there.
const THREE_FUNCTIONS: &str = "fn a() {\n    1\n}\n\nfn b() {\n    2\n}\nfn c() {\n    3\n}\n";
const TWO_SWAPPED: &str = "// top\nfn c() {\n    3\n}\nfn a() {\n    1\n}\n";
const ONE_CHANGED: &str = "fn a() {\n    1\n}\n\nfn b() {\n    2 + 2\n}\n";
const HALF_WRITTEN: &str = "fn a() {\n    1\n}\n\nfn b() {\n";

#[derive(Clone, Debug)]
enum Step {
    /// `text` in place of up to `taken` bytes, in one of the blocks shown.
    Type {
        block: Index,
        at: Index,
        taken: usize,
        text: &'static str,
    },
    Follow,
    Settle,
    Save,
    Checkout(&'static str),
    Gone,
}

fn step() -> impl Strategy<Value = Step> {
    let texts = ["", "x", "\n", "}", "fn d() {}\n", "\nfn a() {\n    1\n}\n"];
    let typed = (
        any::<Index>(),
        any::<Index>(),
        0..30_usize,
        select(texts.to_vec()),
    )
        .prop_map(|(block, at, taken, text)| Step::Type {
            block,
            at,
            taken: taken.saturating_sub(10),
            text,
        });
    let on_the_disk = [THREE_FUNCTIONS, TWO_SWAPPED, ONE_CHANGED, HALF_WRITTEN];
    prop_oneof![
        4 => typed,
        1 => Just(Step::Follow),
        3 => Just(Step::Settle),
        2 => Just(Step::Save),
        2 => select(on_the_disk.to_vec()).prop_map(Step::Checkout),
        1 => Just(Step::Gone),
    ]
}

/// Does `step`, and gives what is told then.
fn told_of(core: &Core, step: &Step) -> Vec<DocumentEvent> {
    match step {
        Step::Type {
            block,
            at,
            taken,
            text,
        } => {
            let mut shown = core.blocks();
            shown.retain(|block| block.state == BlockState::Shown);
            if !shown.is_empty() {
                let block = block.get(&shown);
                let start = at.index(block.text.len() + 1);
                let end = block.text.len().min(start + taken);
                // A key is refused where the disk has changed under unsaved edits.
                let _ = core.try_to_type(&[(block, start..end, text)]);
            }
            Vec::new()
        }
        Step::Follow => core.follow(),
        Step::Settle => {
            // Refused while the file is gone.
            let _ = settle(&core.workspace, &file(A_PATH));
            core.follow()
        }
        Step::Save => {
            core.save();
            core.follow()
        }
        Step::Checkout(text) => core.checkout(A_PATH, text),
        Step::Gone => core.gone(A_PATH),
    }
}

/// The blocks as a window has them that read the document once and was told all since.
struct Watching(Vec<BlockNow>);

impl Watching {
    fn take(&mut self, event: DocumentEvent) {
        match event {
            DocumentEvent::BlockChanged { change, .. } => {
                let mut blocks = self.0.iter_mut();
                let block = blocks.find(|block| block.number == change.block).unwrap();
                if !block.last_change.holds(change.number) {
                    assert_eq!(block.state, BlockState::Shown);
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

/// Whether two shown blocks have a line in common that is not the last of the one and the first of the
/// other. Two blocks joined on one line share that one, and no byte of it.
fn lie_over_each_other(blocks: &[BlockNow]) -> bool {
    let shown = |block: &&BlockNow| block.state == BlockState::Shown;
    let shown: Vec<(usize, usize)> = blocks.iter().filter(shown).map(|one| one.lines).collect();
    let mut pairs = shown
        .iter()
        .enumerate()
        .flat_map(|(at, one)| shown[at + 1..].iter().map(move |other| (one, other)));
    pairs.any(|(one, other)| one.0 < other.1 && other.0 < one.1)
}

proptest! {
    #![proptest_config(Config {
        rng_seed: RngSeed::Fixed(20_261_228),
        failure_persistence: None,
        ..Config::default()
    })]

    /// A person types in the blocks, the file is settled and saved, and other programs change it and take
    /// it away. Whoever is told of it all, and reads nothing, has the document. No two blocks lie over each
    /// other.
    #[test]
    fn what_is_told_makes_a_copy_the_document(steps in prop::collection::vec(step(), 1..24)) {
        let core = Core::over(A_PATH, THREE_FUNCTIONS);
        for first_line in ["fn a() {", "fn b() {", "fn c() {"] {
            core.add(A_PATH, first_line);
        }
        core.follow();
        let mut watching = Watching(core.blocks());
        for step in steps.iter().chain([&Step::Follow]) {
            for event in told_of(&core, step) {
                watching.take(event);
            }
            if matches!(step, Step::Type { .. }) {
                continue;
            }
            let blocks = core.blocks();
            let told: Vec<_> = watching.0.iter().map(as_told).collect();
            let read: Vec<_> = blocks.iter().map(as_told).collect();
            prop_assert_eq!(told, read, "after {:?}", step);
            prop_assert!(!lie_over_each_other(&blocks), "after {:?}: {:?}", step, blocks);
        }
    }
}
