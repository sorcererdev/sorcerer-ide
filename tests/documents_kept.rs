//! The documents are kept (§5.3 and §5.4 of the pieces design): what one core held of its blocks is
//! written, and the next core finds the blocks again. A test of the store itself is on a real disk, in a
//! temporary folder.

mod support;

use std::fs;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, SystemTime};

use serde_json::{Value, json};
use sorcerer_ide::agents::ConversationId;
use sorcerer_ide::documents::Offered;
use sorcerer_ide::documents::commands::add_block::{AddBlockRequest, add_block};
use sorcerer_ide::documents::commands::add_blocks::{AddBlocksRequest, AddedOrNot, add_blocks};
use sorcerer_ide::documents::commands::catch_up::catch_up;
use sorcerer_ide::documents::commands::close_block::{CloseBlockRequest, close_block};
use sorcerer_ide::documents::commands::follow_changes::follow_changes;
use sorcerer_ide::documents::commands::keep_documents::keep_documents;
use sorcerer_ide::documents::commands::make_block::{MadeBy, MakeBlockRequest, make_block};
use sorcerer_ide::documents::commands::open_document::open_document;
use sorcerer_ide::documents::commands::redo::redo;
use sorcerer_ide::documents::commands::remove_all_blocks::remove_all_blocks;
use sorcerer_ide::documents::commands::remove_block::remove_block;
use sorcerer_ide::documents::commands::remove_blocks::{RemoveBlocksRequest, remove_blocks};
use sorcerer_ide::documents::commands::restore_documents::restore_documents;
use sorcerer_ide::documents::commands::save_document::save_document;
use sorcerer_ide::documents::commands::set_role::{SetRoleRequest, set_role};
use sorcerer_ide::documents::commands::type_in_blocks::{TypeInBlocksRequest, type_in_blocks};
use sorcerer_ide::documents::commands::undo::undo;
use sorcerer_ide::documents::main::{Documents, TestStore};
use sorcerer_ide::documents::queries::document_text::document_text;
use sorcerer_ide::documents::{
    Asking, AskingState, Begins, BlockNow, BlockNumber, BlockState, BlockTextEdit, BlocksInside,
    Brought, DocumentEvent, DocumentName, DocumentsRefusal, InGroup, Place, PlaceAsked, Role,
    RoleKind, Sent, Shut, Why,
};
use sorcerer_ide::kernel::hash::Hash;
use sorcerer_ide::kernel::hex_start::HexStart;
use sorcerer_ide::workspace::commands::close_workspace::{
    CloseWorkspaceRequest, Unsaved, close_workspace,
};
use sorcerer_ide::workspace::commands::rename_file::{RenameFileRequest, rename_file};
use sorcerer_ide::workspace::commands::settle::settle;
use sorcerer_ide::workspace::commands::take_in_from_disk::{MoreWaits, take_in_from_disk};
use sorcerer_ide::workspace::main::{Announced, TestDisk, Workspace};
use sorcerer_ide::workspace::queries::file_text::file_text;
use sorcerer_ide::workspace::{Author, FilePath, NodeMark, Rank, Refusal};
use support::document_core::{block_to_add, first_agent};
use support::flat_core::{asking, in_short, offered, role_of};
use support::lines_of_nodes::{NodesRequest, nodes};
use support::{A_PATH, VERSION_A, held, told, told_after};
use tempfile::TempDir;

const FN_NOW: &str = "fn now(&self) -> SystemTime {";
const FN_AT: &str = "pub fn at(time: SystemTime) -> Self {";

/// What a person types below `now`: a blank line and the function `later`, 24 bytes.
const LATER: &str = "\n    fn later(&self) {}\n";

/// The documents over a workspace, and what that announces.
struct Core {
    documents: Documents,
    workspace: Arc<Workspace>,
    announced: Announced,
}

impl Core {
    /// A core that has read `store` and serves a disk in memory that holds `files`.
    fn started(store: &TestStore, files: &[(&str, &str)]) -> (Core, TestDisk) {
        let (core, disk) = Core::not_started(store, files);
        restore_documents(&core.documents).unwrap();
        (core, disk)
    }

    /// The same before it has read the store.
    fn not_started(store: &TestStore, files: &[(&str, &str)]) -> (Core, TestDisk) {
        let (workspace, disk, announced) = Workspace::in_memory_announcing();
        for (path, text) in files {
            disk.write(path, text);
        }
        let workspace = Arc::new(workspace);
        let core = Core {
            documents: Documents::in_memory_with(Arc::clone(&workspace), store),
            workspace,
            announced,
        };
        (core, disk)
    }

    /// A core that serves the repository at `root` on the real disk, and has read its store.
    fn serving(root: &Path) -> Core {
        let (workspace, announced) = Workspace::real(root.to_path_buf());
        let workspace = Arc::new(workspace);
        let documents = Documents::real(Arc::clone(&workspace), root);
        restore_documents(&documents).unwrap();
        Core {
            documents,
            workspace,
            announced,
        }
    }

    /// Adds the function whose first line is `first_line` to `main`, at the bottom.
    fn add(&self, path: &str, first_line: &str) -> BlockNow {
        self.add_nth(path, first_line, 1)
    }

    /// The same for the `nth` of the functions that begin so, from 1.
    fn add_nth(&self, path: &str, first_line: &str, nth: usize) -> BlockNow {
        self.add_node(path, "function_item", |line| line == first_line, nth)
    }

    fn add_whole(&self, path: &str) -> BlockNow {
        self.add_node(path, "file", |_| true, 1)
    }

    fn add_node(
        &self,
        path: &str,
        kind: &str,
        begins: impl Fn(&str) -> bool,
        nth: usize,
    ) -> BlockNow {
        let request = NodesRequest {
            file: file(path),
            kind: Some(kind.to_string()),
            lines: None,
        };
        let nodes = nodes(&self.workspace, &request).unwrap();
        let mut alike = nodes.iter().filter(|node| begins(&node.first_line));
        let request = AddBlockRequest {
            document: DocumentName::main(),
            file: file(path),
            node: Some(held(alike.nth(nth - 1).unwrap().id)),
            at: None,
            place: Place::Bottom,
        };
        add_block(&self.documents, &request).unwrap().block
    }

    /// Makes the whole of `path` a block with `role`.
    fn make_whole(&self, path: &str, role: Role) {
        let add = AddBlockRequest {
            document: DocumentName::main(),
            file: file(path),
            node: None,
            at: None,
            place: Place::Bottom,
        };
        let made_by = MadeBy::ThePerson;
        make_block(
            &self.documents,
            &MakeBlockRequest {
                add,
                role,
                made_by,
                inside: BlocksInside::GoAway,
            },
        )
        .unwrap();
    }

    fn set_role(&self, block: u64, role: Role) {
        let request = SetRoleRequest {
            document: DocumentName::main(),
            block: BlockNumber(block),
            kind: role.kind,
        };
        set_role(&self.documents, &request).unwrap();
    }

    fn shuts(&self, block: u64, shut: Shut) {
        let request = CloseBlockRequest {
            document: DocumentName::main(),
            block: BlockNumber(block),
            shut,
        };
        close_block(&self.documents, &request).unwrap();
    }

    /// An agent shows the whole of `path` at the bottom of `main`.
    fn agent_shows(&self, path: &str, why: &str) {
        let request = AddBlocksRequest {
            document: DocumentName::main(),
            agent: first_agent(),
            blocks: vec![block_to_add(path, None, why)],
            place: Place::Bottom,
        };
        let answers = add_blocks(&self.documents, &request).unwrap();
        assert!(matches!(answers[..], [AddedOrNot::Added(_)]));
    }

    fn remove(&self, block: u64) {
        remove_block(&self.documents, &DocumentName::main(), BlockNumber(block)).unwrap();
    }

    fn blocks(&self) -> Vec<BlockNow> {
        document_text(&self.documents, &DocumentName::main())
            .unwrap()
            .blocks
    }

    /// The person types `text` at byte `at` of the block as it is now.
    fn type_in(&self, block: u64, at: usize, text: &str) {
        let blocks = self.blocks();
        let block = blocks.iter().find(|it| it.number.0 == block).unwrap();
        let edit = BlockTextEdit {
            block: block.number,
            version: HexStart::parse(&block.version.to_string()).unwrap(),
            last_change: block.last_change,
            finding: block.finding,
            range: at..at,
            text: text.to_string(),
        };
        let request = TypeInBlocksRequest {
            document: DocumentName::main(),
            edits: vec![edit],
            group: InGroup::New,
            author: Author::Person,
        };
        type_in_blocks(&self.documents, &request).unwrap();
    }

    fn follow(&self) -> Vec<DocumentEvent> {
        told_after(&self.documents, &self.announced.take())
    }

    fn settle(&self, path: &str) {
        settle(&self.workspace, &file(path)).unwrap();
        self.follow();
    }

    /// Saves the files of the document, and follows that.
    fn save(&self) {
        save_document(&self.documents, &DocumentName::main(), Author::Person).unwrap();
        self.follow();
    }

    /// Looks at every held file, as after a hint of the watcher, and follows that.
    fn look(&self, disk: &TestDisk) -> Vec<DocumentEvent> {
        disk.tell_something_changed();
        while take_in_from_disk(&self.workspace) == Ok(MoreWaits::Yes) {}
        self.follow()
    }

    /// Types `later` below `now`, which is block 1 and alone, and has it become block 2.
    fn type_later(&self) {
        self.type_in(1, 58, LATER);
        self.follow();
        self.settle(A_PATH);
        assert_eq!(numbers(&self.blocks()), [1, 2]);
    }

    fn text(&self, path: &str) -> String {
        file_text(&self.workspace, &file(path)).unwrap().text
    }
}

fn file(path: &str) -> FilePath {
    FilePath::new(path).unwrap()
}

fn at(seconds: u64) -> SystemTime {
    SystemTime::UNIX_EPOCH + Duration::from_secs(seconds)
}

/// Done, and nobody knows the conversation.
fn done(at: Option<SystemTime>) -> AskingState {
    let conversation = None;
    AskingState::Done { at, conversation }
}

/// A question below another block, asked at `now` of version A.
fn a_question(state: AskingState) -> Role {
    let place = PlaceAsked {
        file: file(A_PATH),
        lines: (35, 37),
    };
    Role {
        kind: RoleKind::Question(Asking {
            place: Some(place),
            ..asking(state)
        }),
    }
}

fn numbers(blocks: &[BlockNow]) -> Vec<u64> {
    blocks.iter().map(|block| block.number.0).collect()
}

fn lines(blocks: &[BlockNow]) -> Vec<(usize, usize)> {
    blocks.iter().map(|block| block.lines).collect()
}

fn states(blocks: &[BlockNow]) -> Vec<BlockState> {
    blocks.iter().map(|block| block.state.clone()).collect()
}

/// A store that a core has kept the block of `now` in, block 1 of version A.
fn store_with_now() -> TestStore {
    let store = TestStore::default();
    let (core, _disk) = Core::started(&store, &[(A_PATH, VERSION_A)]);
    core.add(A_PATH, FN_NOW);
    store
}

// The blocks are found again

#[test]
fn a_second_core_shows_the_same_blocks() {
    let store = store_with_now();
    let (first, _disk) = Core::started(&store, &[(A_PATH, VERSION_A)]);
    first.type_later();
    let text = first.text(A_PATH);

    let (second, _disk) = Core::started(&store, &[(A_PATH, &text)]);

    let blocks = second.blocks();
    assert_eq!(numbers(&blocks), [1, 2]);
    assert_eq!(states(&blocks), [BlockState::Shown, BlockState::Shown]);
    // The blank line between the two is of no node, and is not found again.
    assert_eq!(lines(&blocks), [(35, 37), (39, 39)]);
    assert_eq!(blocks[0].first_line, FN_NOW);
    assert_eq!(blocks[1].text, "    fn later(&self) {}\n");
    assert_eq!(second.add(A_PATH, FN_AT).number, BlockNumber(3));
}

#[test]
fn the_order_of_the_document_is_kept() {
    let store = TestStore::default();
    let (first, _disk) = Core::started(&store, &[(A_PATH, VERSION_A)]);
    first.add(A_PATH, FN_NOW);
    first.add(A_PATH, FN_AT);

    let (second, _disk) = Core::started(&store, &[(A_PATH, VERSION_A)]);

    let blocks = second.blocks();
    assert_eq!(numbers(&blocks), [1, 2]);
    assert_eq!(lines(&blocks)[0], (35, 37));
}

#[test]
fn a_restored_block_can_be_typed_in_and_divided() {
    let store = store_with_now();
    let (core, _disk) = Core::started(&store, &[(A_PATH, VERSION_A)]);

    core.type_later();

    assert_eq!(lines(&core.blocks()), [(35, 38), (39, 39)]);
}

#[test]
fn two_alike_are_found_by_rank() {
    let alike = "fn a() {}\nfn b() {}\nfn a() {}\n";
    let store = TestStore::default();
    let (first, _disk) = Core::started(&store, &[("a.rs", alike)]);
    first.add_nth("a.rs", "fn a() {}", 2);
    let moved = format!("// moved\n\n{alike}");

    let (second, _disk) = Core::started(&store, &[("a.rs", &moved)]);

    assert_eq!(lines(&second.blocks()), [(5, 5)]);
}

#[test]
fn a_node_changed_while_no_core_ran_is_found_by_its_label() {
    let store = store_with_now();
    let writes = store.writes();
    let text = VERSION_A.replacen("self.time\n", "SystemTime::now()\n", 1);

    let (core, _disk) = Core::started(&store, &[(A_PATH, &text)]);

    let blocks = core.blocks();
    assert_eq!(states(&blocks), [BlockState::Shown]);
    assert!(blocks[0].text.contains("SystemTime::now()"));
    assert_eq!(store.writes(), writes + 1, "its hash is another");
}

#[test]
fn a_block_of_a_whole_file_is_found() {
    let store = TestStore::default();
    let (first, _disk) = Core::started(&store, &[("a.rs", "fn a() {}\n")]);
    first.add_whole("a.rs");
    let broken = "fn b( {}\nfn c() {}\n";

    let (second, _disk) = Core::started(&store, &[("a.rs", broken)]);

    let blocks = second.blocks();
    assert_eq!(states(&blocks), [BlockState::Shown]);
    assert_eq!(blocks[0].text, broken);
    assert_eq!(lines(&blocks), [(1, 2)]);
}

#[test]
fn a_block_whose_file_is_missing_is_shown_once_it_is_back() {
    let store = store_with_now();
    let (core, disk) = Core::started(&store, &[]);
    let blocks = core.blocks();
    assert_eq!(states(&blocks), [BlockState::Lost]);
    assert_eq!(lines(&blocks), [(35, 37)]);
    assert_eq!(blocks[0].first_line, FN_NOW);

    disk.write(A_PATH, VERSION_A);
    let told = core.look(&disk);

    assert_shown_with_58_bytes(&told);
}

#[test]
fn a_block_whose_file_is_not_text_is_shown_once_it_is() {
    let store = store_with_now();
    let (core, disk) = Core::not_started(&store, &[]);
    disk.write_bytes(A_PATH, b"\xff\xfe");
    restore_documents(&core.documents).unwrap();
    let reason = Refusal::NotUtf8 { file: file(A_PATH) };
    assert_eq!(states(&core.blocks()), [BlockState::Unreadable { reason }]);

    disk.write(A_PATH, VERSION_A);
    let told = core.look(&disk);

    assert_shown_with_58_bytes(&told);
}

/// Checks that `told` is one change of the list, with the block of `now` in full.
fn assert_shown_with_58_bytes(told: &[DocumentEvent]) {
    let [DocumentEvent::BlocksChanged { order, blocks, .. }] = told else {
        panic!("not one change of the list: {told:?}");
    };
    assert_eq!(order, &[BlockNumber(1)]);
    assert_eq!(blocks.len(), 1);
    assert_eq!(blocks[0].state, BlockState::Shown);
    assert_eq!(blocks[0].text.len(), 58);
}

#[test]
fn a_block_that_is_not_there_stays_in_the_store() {
    let store = store_with_now();
    let other = ("src/other.rs", "fn other() {}\n");
    // Its file is missing in the second core, and its node in the third.
    let (second, _disk) = Core::started(&store, &[other]);
    second.add("src/other.rs", "fn other() {}");
    let (third, _disk) = Core::started(&store, &[other, (A_PATH, "fn another() {}\n")]);
    third.remove(2);
    assert_eq!(states(&third.blocks()), [BlockState::Lost]);

    let (fourth, _disk) = Core::started(&store, &[(A_PATH, VERSION_A)]);

    assert_eq!(numbers(&fourth.blocks()), [1]);
    assert_eq!(lines(&fourth.blocks()), [(35, 37)]);
}

#[test]
fn the_number_of_a_block_that_was_removed_is_not_used_again() {
    let store = store_with_now();
    let (first, _disk) = Core::started(&store, &[(A_PATH, VERSION_A)]);
    first.remove(1);

    let (second, _disk) = Core::started(&store, &[(A_PATH, VERSION_A)]);

    assert_eq!(second.blocks(), []);
    assert_eq!(second.add(A_PATH, FN_NOW).number, BlockNumber(2));
}

#[test]
fn nothing_is_told_of_what_was_restored() {
    let store = store_with_now();

    let (core, _disk) = Core::started(&store, &[(A_PATH, VERSION_A)]);

    assert_eq!(told(&core.documents), []);
}

// When it is written

#[test]
fn a_key_that_changes_no_mark_writes_nothing() {
    let store = store_with_now();
    let (core, _disk) = Core::started(&store, &[(A_PATH, VERSION_A)]);
    let writes = store.writes();

    // Broken by `(`, the file has no new nodes, so no mark is another.
    core.type_in(1, 51, "(");
    core.follow();
    core.settle(A_PATH);

    assert_eq!(store.writes(), writes);
}

#[test]
fn letters_typed_in_a_body_are_written_once_when_they_are_saved() {
    let store = store_with_now();
    let (core, _disk) = Core::started(&store, &[(A_PATH, VERSION_A)]);
    let writes = store.writes();

    // Behind `self.time`, and the nodes are found again after each.

    for typed in 0..10 {
        core.type_in(1, 51 + typed, "x");
        core.follow();
        core.settle(A_PATH);
    }
    assert!(core.blocks()[0].text.contains("xxxxxxxxxx"));
    assert_eq!(store.writes(), writes);

    core.save();
    assert_eq!(store.writes(), writes + 1);
    core.follow();
    assert_eq!(store.writes(), writes + 1);
}

/// Two functions have one label, and only the hash says which of them is the block after the text above it
/// changed while no core ran.
#[test]
fn a_block_that_was_typed_in_and_saved_is_found_by_its_hash() {
    let store = TestStore::default();
    let (first, _disk) = Core::started(&store, &[("b.rs", "fn b() {\n    1;\n}\n")]);
    first.add("b.rs", "fn b() {");
    first.type_in(1, 14, "0");
    first.follow();
    first.settle("b.rs");
    first.save();

    let with_another_above = "fn b() {\n    2;\n}\n\nfn b() {\n    10;\n}\n";
    let (second, _disk) = Core::started(&store, &[("b.rs", with_another_above)]);

    assert_eq!(second.blocks()[0].text, "fn b() {\n    10;\n}\n");
}

/// Another program writes the very text that is held. That saves the file, and the look which finds it announces
/// nothing: the documents are kept after each look for that.
#[test]
fn a_text_written_by_another_program_as_it_is_held_is_kept_as_saved() {
    let store = TestStore::default();
    let (first, disk) = Core::started(&store, &[("b.rs", "fn b() {\n    1;\n}\n")]);
    first.add("b.rs", "fn b() {");
    first.type_in(1, 14, "0");
    first.follow();
    first.settle("b.rs");
    let writes = store.writes();

    disk.write("b.rs", &first.text("b.rs"));
    disk.tell_something_changed();
    take_in_from_disk(&first.workspace).unwrap();
    assert!(first.announced.take().is_empty());
    keep_documents(&first.documents);
    assert_eq!(store.writes(), writes + 1);
    keep_documents(&first.documents);
    assert_eq!(store.writes(), writes + 1, "nothing is left to write");

    let with_another_above = "fn b() {\n    2;\n}\n\nfn b() {\n    10;\n}\n";
    let (second, _disk) = Core::started(&store, &[("b.rs", with_another_above)]);
    assert_eq!(second.blocks()[0].text, "fn b() {\n    10;\n}\n");
}

/// A block added while the file has unsaved edits is written at once, as is one that went.
#[test]
fn a_changed_list_is_written_also_with_unsaved_edits() {
    let store = store_with_now();
    let (core, _disk) = Core::started(&store, &[(A_PATH, VERSION_A)]);
    core.type_in(1, 51, "x");
    core.follow();
    let writes = store.writes();

    core.add(A_PATH, FN_AT);
    assert_eq!(store.writes(), writes + 1);
    core.remove(2);
    assert_eq!(store.writes(), writes + 2);
}

#[test]
fn other_lines_alone_write_nothing() {
    let store = store_with_now();
    let (core, disk) = Core::started(&store, &[(A_PATH, VERSION_A)]);
    let writes = store.writes();

    disk.write(A_PATH, &format!("//! Another line.\n{VERSION_A}"));
    core.look(&disk);

    assert_eq!(lines(&core.blocks()), [(36, 38)]);
    assert_eq!(store.writes(), writes);
}

/// Following nothing keeps what is held. So it writes only when the command before it left something out.
#[test]
fn no_command_leaves_a_change_out_of_the_store() {
    let store = TestStore::default();
    let files = [(A_PATH, VERSION_A), ("b.rs", "fn b() {}\n")];
    let (core, disk) = Core::started(&store, &files);
    let main = DocumentName::main();
    let kept_by = |command: &str| {
        let writes = store.writes();
        follow_changes(&core.documents, &[]);
        assert_eq!(store.writes(), writes, "{command} left something out");
    };

    core.add(A_PATH, FN_NOW);
    kept_by("add_block");
    core.type_in(1, 58, LATER);
    kept_by("type_in_blocks");
    core.follow();
    kept_by("follow_changes of a change");
    core.settle(A_PATH);
    kept_by("follow_changes of a settled file");
    undo(&core.documents, &main, Author::Person).unwrap();
    kept_by("undo");
    redo(&core.documents, &main, Author::Person).unwrap();
    kept_by("redo");
    settle(&core.workspace, &file(A_PATH)).unwrap();
    catch_up(&core.documents);
    kept_by("catch_up");
    save_document(&core.documents, &main, Author::Person).unwrap();
    core.follow();
    kept_by("follow_changes of a save");
    core.add("b.rs", "fn b() {}");
    disk.write("b.rs", "fn c() {}\n");
    core.look(&disk);
    kept_by("follow_changes of the disk");
    let rename = RenameFileRequest {
        file: file("b.rs"),
        to: file("c.rs"),
        author: Author::Person,
    };
    rename_file(&core.workspace, &rename).unwrap();
    core.follow();
    kept_by("follow_changes of a rename");
    core.remove(1);
    kept_by("remove_block");
    remove_all_blocks(&core.documents, &main).unwrap();
    kept_by("remove_all_blocks");
    core.agent_shows(A_PATH, "says the time");
    kept_by("add_blocks");
    let brought = core.blocks()[0].number;
    let remove = RemoveBlocksRequest {
        document: main.clone(),
        agent: first_agent(),
        blocks: vec![brought],
    };
    remove_blocks(&core.documents, &remove).unwrap();
    kept_by("remove_blocks");
    core.make_whole(A_PATH, a_question(AskingState::Open));
    kept_by("make_block");
    let made = core.blocks()[0].number.0;
    core.set_role(made, a_question(done(Some(at(120)))));
    kept_by("set_role");
    open_document(&core.documents, &DocumentName::new("notes").unwrap()).unwrap();
    kept_by("open_document");
}

#[test]
fn a_core_that_did_not_read_the_store_writes_nothing() {
    let store = store_with_now();
    let writes = store.writes();

    let (client, _disk) = Core::not_started(&store, &[(A_PATH, VERSION_A)]);
    client.add(A_PATH, FN_AT);
    client.follow();

    assert_eq!(store.writes(), writes);
}

#[test]
fn a_start_that_finds_all_as_it_was_writes_nothing() {
    let empty = TestStore::default();
    let store = store_with_now();
    let writes = store.writes();

    Core::started(&empty, &[]);
    Core::started(&store, &[(A_PATH, VERSION_A)]);

    assert_eq!(empty.writes(), 0);
    assert_eq!(store.writes(), writes);
}

#[test]
fn a_workspace_that_is_closed_restores_nothing_and_loses_nothing() {
    let store = store_with_now();
    let writes = store.writes();
    let (core, _disk) = Core::not_started(&store, &[]);
    let request = CloseWorkspaceRequest {
        unsaved: Unsaved::Refuse,
    };
    close_workspace(&core.workspace, &request).unwrap();

    let refused = restore_documents(&core.documents);
    follow_changes(&core.documents, &[]);

    assert_eq!(refused, Err(DocumentsRefusal::Workspace(Refusal::Closed)));
    assert_eq!(store.writes(), writes);
}

// The store on the disk

/// A repository with version A in it.
fn repository() -> TempDir {
    let dir = TempDir::new().unwrap();
    fs::create_dir(dir.path().join(".git")).unwrap();
    put_version_a_in(dir.path());
    dir
}

fn put_version_a_in(root: &Path) {
    let file = root.join(A_PATH);
    fs::create_dir_all(file.parent().unwrap()).unwrap();
    fs::write(file, VERSION_A).unwrap();
}

fn store_in(git_folder: &Path) -> PathBuf {
    git_folder.join("sorcerer-ide").join("documents.json")
}

fn store_of(dir: &TempDir) -> PathBuf {
    store_in(&dir.path().join(".git"))
}

fn set_aside_of(dir: &TempDir) -> PathBuf {
    store_of(dir).with_file_name("documents.json.unreadable")
}

/// Puts `bytes` where the store of `dir` is.
fn put_a_store(dir: &TempDir, bytes: &[u8]) {
    fs::create_dir_all(store_of(dir).parent().unwrap()).unwrap();
    fs::write(store_of(dir), bytes).unwrap();
}

#[test]
fn the_store_is_one_json_file() {
    let dir = repository();

    Core::serving(dir.path()).add(A_PATH, FN_NOW);

    let written: Value = serde_json::from_slice(&fs::read(store_of(&dir)).unwrap()).unwrap();
    let hash = written["documents"][0]["blocks"][0]["hash"].clone();
    assert!(hash.as_str().unwrap().starts_with("76887934"), "{hash}");
    assert_eq!(hash.as_str().unwrap().len(), 32);
    let block = json!({
        "number": 1, "file": A_PATH, "lines": [35, 37],
        "kind": "function_item", "first_line": FN_NOW,
        "hash": hash, "rank_of_the_hash": 1, "rank_of_the_label": 1
    });
    let expected = json!({"format": 9, "documents": [
        {"name": "main", "next_number": 2, "blocks": [block]}
    ]});
    assert_eq!(written, expected);
    let folder = fs::read_dir(store_of(&dir).parent().unwrap()).unwrap();
    let mut names: Vec<_> = folder.map(|entry| entry.unwrap().file_name()).collect();
    names.sort();
    assert_eq!(names, ["documents.json", "documents.lock"]);
}

#[test]
fn a_second_core_reads_what_the_first_wrote() {
    let dir = repository();
    let first = Core::serving(dir.path());
    first.add(A_PATH, FN_NOW);
    first.add(A_PATH, FN_AT);
    first.remove(1);
    drop(first);

    let second = Core::serving(dir.path());

    assert_eq!(numbers(&second.blocks()), [2]);
    assert_eq!(second.add(A_PATH, FN_NOW).number, BlockNumber(3));
}

#[test]
fn documents_that_are_only_built_touch_no_file() {
    let dir = repository();
    let (workspace, _) = Workspace::real(dir.path().to_path_buf());
    let documents = Documents::real(Arc::new(workspace), dir.path());

    follow_changes(&documents, &[]);
    open_document(&documents, &DocumentName::new("notes").unwrap()).unwrap();

    assert!(!store_of(&dir).parent().unwrap().exists());
}

/// Has a core start beside a store that holds `bytes`, and checks that it starts empty, that the bytes are
/// set aside whole, and that what it then keeps is read by the next core.
fn an_unreadable_store_is_set_aside(bytes: &[u8]) {
    let dir = repository();
    put_a_store(&dir, bytes);

    let core = Core::serving(dir.path());

    assert_eq!(core.blocks(), []);
    assert_eq!(fs::read(set_aside_of(&dir)).unwrap(), bytes);
    assert!(!store_of(&dir).exists());
    core.add(A_PATH, FN_NOW);
    drop(core);
    assert_eq!(numbers(&Core::serving(dir.path()).blocks()), [1]);
    assert_eq!(fs::read(set_aside_of(&dir)).unwrap(), bytes);
}

/// A store with `blocks` in the document `name`, whose next block is number 3.
fn a_store_with(name: &str, blocks: &[Value]) -> Vec<u8> {
    let store = json!({"format": 9, "documents": [
        {"name": name, "next_number": 3, "blocks": blocks}
    ]});
    store.to_string().into_bytes()
}

fn a_kept_block(number: u64, file: &str) -> Value {
    json!({
        "number": number, "file": file, "lines": [35, 37],
        "kind": "function_item", "first_line": FN_NOW,
        "hash": "76887934".repeat(4), "rank_of_the_hash": 1, "rank_of_the_label": 1
    })
}

#[test]
fn a_store_as_the_tests_make_it_is_read() {
    let dir = repository();
    put_a_store(&dir, &a_store_with("main", &[a_kept_block(1, A_PATH)]));

    let core = Core::serving(dir.path());

    assert_eq!(lines(&core.blocks()), [(35, 37)]);
    assert!(!set_aside_of(&dir).exists());
}

#[test]
fn a_store_that_is_half_written_is_set_aside() {
    let whole = a_store_with("main", &[a_kept_block(1, A_PATH)]);
    an_unreadable_store_is_set_aside(&whole[..whole.len() / 2]);
    an_unreadable_store_is_set_aside(b"");
}

#[test]
fn a_store_of_a_format_that_never_was_is_set_aside() {
    an_unreadable_store_is_set_aside(br#"{"format":0,"documents":[]}"#);
}

/// A newer core wrote it, and it is whole. This one may be an older window's, started for a moment.
#[test]
fn a_store_of_a_later_format_is_left_where_it_is() {
    for bytes in [
        &br#"{"format":10,"documents":[]}"#[..],
        &br#"{"format":10,"pages":{}}"#[..],
    ] {
        let dir = repository();
        put_a_store(&dir, bytes);

        let core = Core::serving(dir.path());
        assert_eq!(core.blocks(), []);
        core.add(A_PATH, FN_NOW);
        core.type_later();
        drop(core);

        assert_eq!(fs::read(store_of(&dir)).unwrap(), bytes);
        assert!(!set_aside_of(&dir).exists());
    }
}

/// The core before this one wrote it. It has all that a block had then, so nobody loses their document.
#[test]
fn a_store_of_format_1_is_read_and_written_as_9_at_the_next_change() {
    let dir = repository();
    let before = json!({"format": 1, "documents": [
        {"name": "main", "next_number": 3, "blocks": [a_kept_block(1, A_PATH)]}
    ]});
    put_a_store(&dir, before.to_string().as_bytes());

    let core = Core::serving(dir.path());
    assert_eq!(lines(&core.blocks()), [(35, 37)]);
    assert_eq!(core.blocks()[0].brought, None);
    assert!(!set_aside_of(&dir).exists());

    core.remove(1);
    let written: Value = serde_json::from_slice(&fs::read(store_of(&dir)).unwrap()).unwrap();
    assert_eq!(written["format"], 9);
    assert_eq!(written["documents"][0]["next_number"], 3);
}

/// Another run of the core has other sessions under the same numbers.
#[test]
fn who_and_why_are_kept_and_the_session_is_not() {
    let dir = repository();
    let first = Core::serving(dir.path());
    first.agent_shows(A_PATH, "says the time");
    let written: Value = serde_json::from_slice(&fs::read(store_of(&dir)).unwrap()).unwrap();
    let expected = json!({"by": "task 1  show the clock", "why": "says the time"});
    assert_eq!(written["documents"][0]["blocks"][0]["brought"], expected);
    drop(first);

    let second = Core::serving(dir.path());

    let expected = Brought {
        session: None,
        name: "task 1  show the clock".to_string(),
        why: Why::read("says the time").unwrap().0,
    };
    let brought = second.blocks().remove(0).brought;
    assert_eq!(brought, Some(expected));
}

/// The role of a question, asked at `now`, as the store has it with its state.
fn a_kept_question(state: &Value) -> Value {
    let place = json!({"file": A_PATH, "lines": [35, 37]});
    json!({"kind": {"question": {"state": state, "place": place}}})
}

/// The store has the block of `now` with `role`.
fn a_store_with_the_role(role: &Value) -> Vec<u8> {
    let mut block = a_kept_block(1, A_PATH);
    block["role"] = role.clone();
    a_store_with("main", &[block])
}

fn written_role(dir: &TempDir) -> Value {
    let written: Value = serde_json::from_slice(&fs::read(store_of(dir)).unwrap()).unwrap();
    written["documents"][0]["blocks"][0]["role"].clone()
}

#[test]
fn a_store_with_roles_reads_as_it_is_written() {
    let failed = AskingState::Failed {
        at: Some(at(180)),
        why: "claude ended with no answer".to_string(),
    };
    let asked_nowhere = asking(AskingState::Open);
    let that_changed_2 = Asking {
        changed: 2,
        ..asked_nowhere.clone()
    };
    let now = NodeMark {
        kind: "function_item".to_string(),
        first_line: FN_NOW.to_string(),
        hash: Hash::from_digits(&"76887934".repeat(4)).unwrap(),
        rank: Rank {
            of_the_hash: 1,
            of_the_label: 2,
        },
    };
    let of_now = Offered {
        mark: Some(now),
        lines: (35, 37),
        ..offered(A_PATH)
    };
    let that_offered_2 = Asking {
        offered: vec![offered(A_PATH), of_now],
        ..asked_nowhere.clone()
    };
    let that_was_sent = Asking {
        sent: Some(Sent {
            bytes: 5_120,
            at: at(60),
        }),
        ..asked_nowhere.clone()
    };
    let of_kind = |kind| Role { kind };
    let roles = [
        (role_of("text"), json!({"kind": "text"})),
        (role_of("answer"), json!({"kind": "answer"})),
        (role_of("answer/2"), json!({"kind": "answer", "of": 2})),
        (role_of("code"), json!({"kind": "code"})),
        (role_of("code/2"), json!({"kind": "code", "of": 2})),
        (
            of_kind(RoleKind::Task(asked_nowhere)),
            json!({"kind": {"task": {"state": "open"}}}),
        ),
        (
            of_kind(RoleKind::Task(that_was_sent)),
            json!({"kind": {"task": {"state": "open", "sent": {"bytes": 5_120, "at": 60}}}}),
        ),
        (
            of_kind(RoleKind::Task(that_offered_2)),
            json!({"kind": {"task": {"state": "open", "offered": [
                {"file": A_PATH, "lines": [1, 38], "by": "task 1  show the clock", "why": "reads the time"},
                {"file": A_PATH, "lines": [35, 37], "by": "task 1  show the clock", "why": "reads the time",
                    "node": {"kind": "function_item", "first_line": FN_NOW,
                        "hash": "76887934".repeat(4), "rank_of_the_hash": 1, "rank_of_the_label": 2}},
            ]}}}),
        ),
        (
            of_kind(RoleKind::Task(that_changed_2)),
            json!({"kind": {"task": {"state": "open", "changed": 2}}}),
        ),
        (
            a_question(AskingState::Open),
            a_kept_question(&json!("open")),
        ),
        (
            a_question(done(Some(at(120)))),
            a_kept_question(&json!({"done": {"at": 120}})),
        ),
        (
            a_question(done(None)),
            a_kept_question(&json!({"done": {}})),
        ),
        (
            a_question(failed),
            a_kept_question(&json!({"failed": {"at": 180, "why": "claude ended with no answer"}})),
        ),
    ];
    for (role, kept) in roles {
        let dir = repository();
        Core::serving(dir.path()).make_whole(A_PATH, role.clone());
        assert_eq!(written_role(&dir), kept);

        let next = Core::serving(dir.path());

        assert_eq!(next.blocks()[0].role, Some(role));
    }
}

/// No program of an agent outlives the core.
#[test]
fn what_was_at_work_is_open_after_a_restart() {
    let dir = repository();
    let at_work = a_question(AskingState::AtWork { since: at(60) });
    Core::serving(dir.path()).make_whole(A_PATH, at_work);
    let kept = a_kept_question(&json!({"at_work": {"since": 60}}));
    assert_eq!(written_role(&dir), kept);

    let next = Core::serving(dir.path());

    let open = a_question(AskingState::Open);
    assert_eq!(next.blocks()[0].role, Some(open));
    assert_eq!(written_role(&dir), a_kept_question(&json!("open")));
}

#[test]
fn another_role_is_worth_a_write_and_the_same_is_not() {
    let store = TestStore::default();
    let (core, _disk) = Core::started(&store, &[(A_PATH, VERSION_A)]);
    core.make_whole(A_PATH, a_question(AskingState::Open));
    let writes = store.writes();

    core.set_role(1, a_question(AskingState::Open));
    assert_eq!(store.writes(), writes);
    core.set_role(1, a_question(AskingState::AtWork { since: at(60) }));
    assert_eq!(store.writes(), writes + 1);

    drop(core);
    let (_next, _disk) = Core::started(&store, &[(A_PATH, VERSION_A)]);
    assert_eq!(store.writes(), writes + 2, "it is open again");
    let (_last, _disk) = Core::started(&store, &[(A_PATH, VERSION_A)]);
    assert_eq!(store.writes(), writes + 2);
}

#[test]
fn a_store_with_a_role_that_is_not_known_is_set_aside() {
    for role in [
        json!({"kind": "poem"}),
        json!({"kind": "text", "color": "red"}),
        json!({"kind": "question"}),
        a_kept_question(&json!("asleep")),
        a_kept_question(&json!({"done": {"at": 120, "by": "claude"}})),
        a_kept_question(&json!({"done": {"at": u64::MAX}})),
    ] {
        an_unreadable_store_is_set_aside(&a_store_with_the_role(&role));
    }
    let mut outside = a_kept_question(&json!("open"));
    outside["kind"]["question"]["place"]["file"] = json!("../x");
    an_unreadable_store_is_set_aside(&a_store_with_the_role(&outside));
}

/// The core before this one wrote it. Every block is there, with who brought it.
#[test]
fn a_store_of_format_2_is_read_and_written_as_9_at_the_next_change() {
    let dir = repository();
    let mut block = a_kept_block(1, A_PATH);
    block["brought"] = json!({"by": "task 1  show the clock", "why": "says the time"});
    let before = json!({"format": 2, "documents": [
        {"name": "main", "next_number": 3, "blocks": [block]}
    ]});
    put_a_store(&dir, before.to_string().as_bytes());

    let core = Core::serving(dir.path());

    let blocks = core.blocks();
    assert_eq!(lines(&blocks), [(35, 37)]);
    assert!(blocks[0].brought.is_some());
    assert_eq!(blocks[0].role, None);
    assert!(!set_aside_of(&dir).exists());
    core.add(A_PATH, FN_AT);
    let written: Value = serde_json::from_slice(&fs::read(store_of(&dir)).unwrap()).unwrap();
    assert_eq!(written["format"], 9);
    let kept = &written["documents"][0]["blocks"][0];
    assert_eq!(kept["brought"], block["brought"]);
}

/// A core of format 3 has a time for each question that is done. One that is done at no known time it cannot read, so the
/// store says another format, and such a core leaves it where it is.
#[test]
fn a_store_of_format_3_to_7_is_read_and_written_as_9_at_the_next_change() {
    for format in [3, 5, 6, 7] {
        let dir = repository();
        let mut role = a_kept_question(&json!({"done": {"at": 120}}));
        role["depth"] = 0.into();
        let mut before: Value = serde_json::from_slice(&a_store_with_the_role(&role)).unwrap();
        before["format"] = format.into();
        put_a_store(&dir, before.to_string().as_bytes());

        let core = Core::serving(dir.path());

        let done = done(Some(at(120)));
        assert_eq!(core.blocks()[0].role, Some(a_question(done)), "{format}");
        core.add(A_PATH, FN_AT);
        let written: Value = serde_json::from_slice(&fs::read(store_of(&dir)).unwrap()).unwrap();
        assert_eq!(written["format"], 9);
    }
}

/// The texts 1 and 2. The file of 2 is not there, so 2 is lost.
fn a_store_with_two_texts() -> Value {
    let text = |number, file| {
        let mut block = a_kept_block(number, file);
        block["role"] = json!({"kind": "text"});
        block
    };
    let blocks = [text(1, A_PATH), text(2, "not/there.rs")];
    serde_json::from_slice(&a_store_with("main", &blocks)).unwrap()
}

/// A core of format 4 knows no fold, and had each block in its lists.
#[test]
fn a_store_of_format_4_is_read_with_every_block_open() {
    let dir = repository();
    let mut before = a_store_with_two_texts();
    before["format"] = 4.into();
    put_a_store(&dir, before.to_string().as_bytes());

    let core = Core::serving(dir.path());

    assert_eq!(in_words(&core), ["1 text", "2 text"]);
}

/// The one that a question goes on from, as the store has its name.
const CONVERSATION: &str = "9f0c4e00-0000-4000-8000-000000000001";

/// `CONVERSATION` is that of a question that is done, and another question goes on from block 1.
#[test]
fn a_conversation_and_what_goes_on_from_it_are_kept() {
    let conversation = ConversationId::read(CONVERSATION);
    let at = Some(at(120));
    let first = a_question(AskingState::Done { at, conversation });
    let kept = json!({"done": {"at": 120, "conversation": CONVERSATION}});
    let second = Role {
        kind: RoleKind::Question(Asking {
            begins: Begins::From(BlockNumber(1)),
            ..asking(AskingState::Open)
        }),
    };
    let goes_on = json!({"kind": {"question": {"state": "open", "begins": {"from": 1}}}});
    for (role, kept) in [(first, a_kept_question(&kept)), (second, goes_on)] {
        let dir = repository();
        Core::serving(dir.path()).make_whole(A_PATH, role.clone());
        assert_eq!(written_role(&dir), kept);

        let next = Core::serving(dir.path());

        assert_eq!(next.blocks()[0].role, Some(role));
    }
}

/// It becomes an argument of a program.
#[test]
fn a_store_with_what_is_no_conversation_is_set_aside() {
    for name in ["", "--help", &CONVERSATION.to_uppercase(), "9f0c4e00"] {
        let role = a_kept_question(&json!({"done": {"at": 120, "conversation": name}}));
        an_unreadable_store_is_set_aside(&a_store_with_the_role(&role));
    }
}

#[test]
fn what_is_closed_is_so_after_a_restart() {
    let dir = repository();
    put_a_store(&dir, a_store_with_two_texts().to_string().as_bytes());
    let first = Core::serving(dir.path());
    first.shuts(1, Shut::Closed);
    let written: Value = serde_json::from_slice(&fs::read(store_of(&dir)).unwrap()).unwrap();
    let blocks = &written["documents"][0]["blocks"];
    assert_eq!(blocks[0]["closed"], true);
    assert_eq!(blocks[1]["closed"], Value::Null);
    drop(first);

    let second = Core::serving(dir.path());

    assert_eq!(in_words(&second), ["1 text -", "2 text"]);
}

// Notes that were nested

/// A block of an older core: its depth, its kind, and whether what was under it was folded away.
struct Nested(usize, Value, bool);

fn nested(depth: usize, kind: &str) -> Nested {
    let kind = match kind.split_once(' ') {
        Some((asks, state)) => {
            let state = match state {
                "done" => json!({"done": {"at": 120}}),
                "failed" => json!({"failed": {"why": "claude ended"}}),
                _ => json!("open"),
            };
            json!({asks: {"state": state}})
        }
        None => json!(kind),
    };
    Nested(depth, kind, false)
}

fn folded(block: Nested) -> Nested {
    Nested(block.0, block.1, true)
}

/// The same, where it goes on from what is above it.
fn from_above(mut block: Nested) -> Nested {
    let asking = block.1.as_object_mut().unwrap().values_mut().next();
    asking.unwrap()["begins"] = json!("from_above");
    block
}

/// A store of format 8 with these blocks, numbered from 1. Their files are not there, so all of them are lost.
fn a_nested_store(blocks: Vec<Nested>) -> Vec<u8> {
    let next = blocks.len() + 1;
    let blocks = blocks.into_iter().zip(1..);
    let blocks = blocks.map(|(Nested(depth, kind, folded), number)| {
        let mut block = a_kept_block(number, &format!("{number}.md"));
        block["role"] = json!({"depth": depth, "kind": kind});
        block["folded"] = folded.into();
        block
    });
    let store = json!({"format": 8, "documents": [
        {"name": "main", "next_number": next, "blocks": blocks.collect::<Vec<_>>()}
    ]});
    store.to_string().into_bytes()
}

fn in_words(core: &Core) -> Vec<String> {
    core.blocks().iter().map(in_short).collect()
}

/// The blocks that the nested ones are read as. Written again they are format 9, which reads the same.
fn flat(blocks: Vec<Nested>) -> Vec<String> {
    let dir = repository();
    put_a_store(&dir, &a_nested_store(blocks));
    let core = Core::serving(dir.path());
    let read = in_words(&core);
    core.add(A_PATH, FN_NOW);
    core.remove(core.blocks().last().unwrap().number.0);
    drop(core);

    let written: Value = serde_json::from_slice(&fs::read(store_of(&dir)).unwrap()).unwrap();
    assert_eq!(written["format"], 9);
    let text = written.to_string();
    for old in ["depth", "folded", "note", "from_above"] {
        assert!(!text.contains(old), "{old} in {text}");
    }
    assert_eq!(in_words(&Core::serving(dir.path())), read);
    read
}

#[test]
fn nested_notes_are_read_as_a_flat_list_with_every_block() {
    let read = flat(vec![
        nested(0, "note"),
        nested(1, "question done"),
        nested(2, "answer"),
        nested(1, "code"),
        nested(0, "task done"),
        nested(1, "answer"),
        nested(2, "code"),
        nested(0, "note"),
    ]);

    let expected = [
        "1 text",
        "2 question",
        "3 answer/2",
        "4 code",
        "5 task",
        "6 answer/5",
        "7 code/5 -",
        "8 text",
    ];
    assert_eq!(read, expected);
}

/// A note under a question stood between it and its answer.
#[test]
fn what_stood_inside_an_exchange_comes_below_it() {
    let read = flat(vec![
        nested(0, "question done"),
        nested(1, "note"),
        nested(1, "answer"),
        nested(0, "note"),
    ]);

    assert_eq!(read, ["1 question", "3 answer/1", "2 text", "4 text"]);
}

#[test]
fn code_is_of_a_task_where_that_was_given_and_of_nothing_else() {
    let read = flat(vec![
        nested(0, "task failed"),
        nested(1, "code"),
        nested(0, "task open"),
        nested(1, "code"),
        nested(0, "question done"),
        nested(1, "code"),
        nested(0, "note"),
        nested(1, "code"),
        nested(2, "code"),
    ]);

    let expected = [
        "1 task",
        "2 code/1 -",
        "3 task",
        "4 code",
        "5 question",
        "6 code",
        "7 text",
        "8 code",
        "9 code",
    ];
    assert_eq!(read, expected);
}

#[test]
fn an_answer_that_was_under_no_question_is_of_none() {
    let read = flat(vec![nested(0, "answer"), nested(0, "note")]);

    assert_eq!(read, ["1 answer", "2 text"]);
}

#[test]
fn what_was_folded_away_is_closed_and_what_it_was_under_is_open() {
    let read = flat(vec![
        folded(nested(0, "note")),
        nested(1, "question done"),
        nested(2, "answer"),
        nested(0, "note"),
    ]);

    assert_eq!(read, ["1 text", "2 question -", "3 answer/2 -", "4 text"]);
}

#[test]
fn what_went_on_from_above_names_it() {
    let dir = repository();
    let nested = a_nested_store(vec![
        nested(0, "question done"),
        nested(1, "answer"),
        nested(1, "question done"),
        from_above(nested(0, "question failed")),
        from_above(nested(0, "task open")),
        nested(0, "note"),
        from_above(nested(1, "question open")),
    ]);
    put_a_store(&dir, &nested);

    let core = Core::serving(dir.path());

    let begins = core.blocks().into_iter().filter_map(|block| {
        let role = block.role.unwrap();
        let asking = role.kind.asking()?;
        Some((block.number.0, asking.begins))
    });
    let begins: Vec<(u64, Begins)> = begins.collect();
    let from = |number| Begins::From(BlockNumber(number));
    assert_eq!(
        begins,
        [
            (1, Begins::Anew),
            (3, Begins::Anew),
            (4, from(1)),
            (5, from(4)),
            (7, Begins::Anew)
        ]
    );
}

#[test]
fn a_store_that_was_set_aside_is_not_replaced_by_the_next() {
    let dir = repository();
    for bytes in ["first", "second", "third"] {
        put_a_store(&dir, bytes.as_bytes());
        drop(Core::serving(dir.path()));
    }

    let beside = |name: &str| fs::read_to_string(store_of(&dir).with_file_name(name)).unwrap();
    assert_eq!(beside("documents.json.unreadable"), "first");
    assert_eq!(beside("documents.json.unreadable-2"), "second");
    assert_eq!(beside("documents.json.unreadable-3"), "third");
}

#[test]
fn a_store_with_a_path_out_of_the_repository_is_set_aside() {
    an_unreadable_store_is_set_aside(&a_store_with("main", &[a_kept_block(1, "../x")]));
}

#[test]
fn a_store_with_a_name_that_is_refused_is_set_aside() {
    an_unreadable_store_is_set_aside(&a_store_with("Main!", &[]));
}

/// Two blocks of one number, or a next number that is taken, would have one number name two blocks.
#[test]
fn a_store_that_uses_a_number_twice_is_set_aside() {
    let twice = [a_kept_block(1, A_PATH), a_kept_block(1, "b.rs")];
    an_unreadable_store_is_set_aside(&a_store_with("main", &twice));
    an_unreadable_store_is_set_aside(&a_store_with("main", &[a_kept_block(3, A_PATH)]));
}

/// A name that this core does not know would be gone after its next write.
#[test]
fn a_store_that_says_more_than_is_known_is_set_aside() {
    an_unreadable_store_is_set_aside(br#"{"format":4,"documents":[],"pages":[]}"#);
}

#[test]
#[cfg(unix)]
fn a_store_that_cannot_be_set_aside_is_never_written_over() {
    use std::os::unix::fs::PermissionsExt;
    let dir = repository();
    put_a_store(&dir, b"half");
    let folder = store_of(&dir).parent().unwrap().to_path_buf();
    // The lock is there to be taken, and nothing in the folder can be renamed.
    fs::write(folder.join("documents.lock"), "").unwrap();
    fs::set_permissions(&folder, fs::Permissions::from_mode(0o555)).unwrap();

    let core = Core::serving(dir.path());
    fs::set_permissions(&folder, fs::Permissions::from_mode(0o755)).unwrap();
    core.add(A_PATH, FN_NOW);
    core.type_later();

    assert_eq!(fs::read(store_of(&dir)).unwrap(), b"half");
}

#[test]
fn a_write_that_was_cut_off_leaves_the_store_as_it_was() {
    let dir = repository();
    Core::serving(dir.path()).add(A_PATH, FN_NOW);
    let temporary = store_of(&dir).with_file_name("documents.json.tmp");
    fs::write(&temporary, "{\"format\":1,\"docu").unwrap();

    let core = Core::serving(dir.path());

    assert_eq!(numbers(&core.blocks()), [1]);
    core.add(A_PATH, FN_AT);
    assert!(!temporary.exists());
    drop(core);
    assert_eq!(numbers(&Core::serving(dir.path()).blocks()), [1, 2]);
}

#[test]
fn a_write_that_failed_is_made_after_the_next_command() {
    let dir = repository();
    let core = Core::serving(dir.path());
    // No file can be renamed over a folder with something in it.
    fs::create_dir_all(store_of(&dir).join("full")).unwrap();
    core.add(A_PATH, FN_NOW);

    fs::remove_dir_all(store_of(&dir)).unwrap();
    follow_changes(&core.documents, &[]);

    drop(core);
    assert_eq!(numbers(&Core::serving(dir.path()).blocks()), [1]);
}

#[test]
fn a_worktree_keeps_its_own() {
    let main = repository();
    let git_folder = main.path().join(".git/worktrees/tree");
    fs::create_dir_all(&git_folder).unwrap();
    let absolute = TempDir::new().unwrap();
    let named = format!("gitdir: {}\n", git_folder.display());
    fs::write(absolute.path().join(".git"), named).unwrap();
    // Below the main folder, so that its path from there is known.
    let relative = main.path().join("tree");
    fs::create_dir(&relative).unwrap();
    fs::write(relative.join(".git"), "gitdir: ../.git/worktrees/tree\n").unwrap();
    put_version_a_in(absolute.path());
    put_version_a_in(&relative);

    Core::serving(absolute.path()).add(A_PATH, FN_NOW);

    assert!(store_in(&git_folder).exists());
    assert!(!store_of(&main).exists());
    assert_eq!(numbers(&Core::serving(&relative).blocks()), [1]);
    assert_eq!(Core::serving(main.path()).blocks(), []);
}

#[test]
fn with_no_git_folder_nothing_is_kept() {
    let dir = TempDir::new().unwrap();
    put_version_a_in(dir.path());
    let core = Core::serving(dir.path());

    core.add(A_PATH, FN_NOW);

    assert_eq!(numbers(&core.blocks()), [1]);
    drop(core);
    assert_eq!(Core::serving(dir.path()).blocks(), []);
    assert!(!dir.path().join(".git").exists());
}

// Two cores on one store

#[test]
fn a_store_that_another_core_has_is_neither_read_nor_written() {
    let dir = repository();
    let first = Core::serving(dir.path());
    first.add(A_PATH, FN_NOW);
    let written = fs::read(store_of(&dir)).unwrap();

    let second = Core::serving(dir.path());

    assert_eq!(second.blocks(), []);
    second.add(A_PATH, FN_AT);
    assert_eq!(fs::read(store_of(&dir)).unwrap(), written);
    drop(first);
    second.add(A_PATH, FN_NOW);
    assert_eq!(fs::read(store_of(&dir)).unwrap(), written);
    let third = Core::serving(dir.path());
    assert_eq!(lines(&third.blocks()), [(35, 37)]);
}

#[test]
fn a_store_that_another_core_has_is_not_set_aside() {
    let dir = repository();
    let _first = Core::serving(dir.path());
    put_a_store(&dir, b"half");

    Core::serving(dir.path()).add(A_PATH, FN_NOW);

    assert_eq!(fs::read(store_of(&dir)).unwrap(), b"half");
    assert!(!set_aside_of(&dir).exists());
}

#[test]
fn a_store_whose_lock_cannot_be_tried_is_left_alone() {
    let dir = repository();
    let whole = a_store_with("main", &[a_kept_block(1, A_PATH)]);
    put_a_store(&dir, &whole);
    // A folder cannot be opened to be written.
    fs::create_dir(store_of(&dir).with_file_name("documents.lock")).unwrap();

    let core = Core::serving(dir.path());

    assert_eq!(core.blocks(), []);
    core.add(A_PATH, FN_AT);
    assert_eq!(fs::read(store_of(&dir)).unwrap(), whole);
}

/// `src/main.rs` goes on after a panic in the restore, as after one in any other piece of work.
#[test]
fn after_a_panic_in_the_restore_nothing_is_written() {
    let store = store_with_now();
    let writes = store.writes();
    let (core, disk) = Core::not_started(&store, &[(A_PATH, VERSION_A), ("b.rs", "fn b() {}\n")]);
    disk.panic_when_read(A_PATH);

    let restored = catch_unwind(AssertUnwindSafe(|| restore_documents(&core.documents)));

    assert!(restored.is_err());
    core.add("b.rs", "fn b() {}");
    follow_changes(&core.documents, &[]);
    assert_eq!(store.writes(), writes);
    let (next, _disk) = Core::started(&store, &[(A_PATH, VERSION_A)]);
    assert_eq!(lines(&next.blocks()), [(35, 37)]);
}
