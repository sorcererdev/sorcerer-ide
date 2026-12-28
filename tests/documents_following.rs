//! `follow_changes` (§5.4 and §5.5 of the window design): the blocks of every document moved
//! through the changes that the workspace announced, and what it gives to be told.

mod support;

use std::ops::Range;
use std::sync::Arc;

use proptest::prelude::*;
use proptest::sample::{Index, select};
use proptest::test_runner::{Config, RngSeed};
use sorcerer_ide::documents::commands::add_block::{AddBlockRequest, add_block};
use sorcerer_ide::documents::commands::catch_up::catch_up;
use sorcerer_ide::documents::commands::follow_changes::follow_changes;
use sorcerer_ide::documents::commands::open_document::open_document;
use sorcerer_ide::documents::main::Documents;
use sorcerer_ide::documents::queries::document_text::document_text;
use sorcerer_ide::documents::{
    BlockChange, BlockEdit, BlockNow, BlockNumber, BlockState, DocumentEvent, DocumentName,
    DocumentsRefusal, Place,
};
use sorcerer_ide::kernel::hex_start::HexStart;
use sorcerer_ide::workspace::commands::create_file::{CreateFileRequest, create_file};
use sorcerer_ide::workspace::commands::delete_file::{DeleteFileRequest, delete_file};
use sorcerer_ide::workspace::commands::edit_text::{EditTextRequest, edit_text};
use sorcerer_ide::workspace::commands::insert_node::{InsertNodeRequest, insert_node};
use sorcerer_ide::workspace::commands::rename_file::{RenameFileRequest, rename_file};
use sorcerer_ide::workspace::commands::replace_node::{ReplaceNodeRequest, Replaced, replace_node};
use sorcerer_ide::workspace::commands::save_file::{SaveFileRequest, save_file};
use sorcerer_ide::workspace::commands::take_back::{TakeBackRequest, TypedEdit, take_back};
use sorcerer_ide::workspace::commands::take_in_from_disk::{MoreWaits, take_in_from_disk};
use sorcerer_ide::workspace::main::{Announced, TestDisk, Workspace};
use sorcerer_ide::workspace::queries::file_text::file_text;
use sorcerer_ide::workspace::{
    Author, Beside, ChangeNumber, FilePath, HeldNode, Refusal, SessionNumber, TextEdit,
    TimeOfTheVersion,
};
use support::lines_of_nodes::{NodesRequest, nodes};
use support::{
    A_PATH, AT_RENAMED, NOW_COMMENTED, VERSION_A, VERSION_D, after_edits, held, one_above_the_other,
};

/// Nodes of version A, by their position.
const WHOLE_FILE: u32 = 0;
const AT: u32 = 88;
const NOW: u32 = 106;

/// The bytes of `now`'s lines in version A.
const LINES_OF_NOW: Range<usize> = 986..1044;

const PERSON: Author = Author::Person;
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

    /// Opens `document` and adds the node at `position` of the file to it, at the bottom.
    fn add(&self, document: &str, path: &str, position: u32) -> BlockNow {
        open_document(&self.documents, &name(document)).unwrap();
        let request = AddBlockRequest {
            document: name(document),
            file: file(path),
            node: self.held_at(path, position),
            place: Place::Bottom,
        };
        add_block(&self.documents, &request).unwrap()
    }

    /// The blocks of `document` as they are now.
    fn blocks(&self, document: &str) -> Vec<BlockNow> {
        let document = document_text(&self.documents, &name(document));
        document.unwrap().blocks
    }

    /// The one block of `main` as it is now.
    fn block(&self) -> BlockNow {
        let mut blocks = self.blocks("main");
        assert_eq!(blocks.len(), 1);
        blocks.remove(0)
    }

    /// Follows all that was announced since the last time.
    fn follow(&self) -> Vec<DocumentEvent> {
        follow_changes(&self.documents, &self.announced.take())
    }

    /// Follows what was announced, and gives the changes told of the blocks of `main`.
    fn follow_in_main(&self) -> Vec<BlockChange> {
        changes_in(&self.follow(), "main")
    }

    /// The id of the node at `position` in the file as it is now.
    fn held_at(&self, path: &str, position: u32) -> HeldNode {
        let request = NodesRequest {
            file: file(path),
            kind: None,
            lines: None,
        };
        held(nodes(&self.workspace, &request).unwrap()[position as usize].id)
    }

    fn try_to_replace(&self, node: HeldNode, text: &str) -> Result<Replaced, Refusal> {
        let request = ReplaceNodeRequest {
            file: file(A_PATH),
            node,
            text: text.to_string(),
            author: AGENT,
        };
        replace_node(&self.workspace, &request)
    }

    /// An agent replaces the node at `position` of the example file.
    fn replace(&self, position: u32, text: &str) {
        let node = self.held_at(A_PATH, position);
        self.try_to_replace(node, text).unwrap();
    }

    /// The person types `edits`, each a range of the file as it is now and a text, in one call.
    fn type_in(&self, path: &str, edits: &[(Range<usize>, &str)]) -> ChangeNumber {
        let now = file_text(&self.workspace, &file(path)).unwrap();
        let version = HexStart::parse(&now.version.to_string()).unwrap();
        let edits = edits.iter().map(|(range, text)| TextEdit {
            file: file(path),
            version: version.clone(),
            range: range.clone(),
            time: TimeOfTheVersion::Latest,
            text: text.to_string(),
        });
        let request = EditTextRequest {
            edits: edits.collect(),
            author: PERSON,
        };
        edit_text(&self.workspace, &request).unwrap().files[0].number
    }

    fn save(&self, path: &str) {
        let request = SaveFileRequest {
            file: Some(file(path)),
            author: PERSON,
        };
        save_file(&self.workspace, &request).unwrap();
    }

    /// An agent deletes the example file.
    fn delete(&self) {
        let request = DeleteFileRequest {
            file: file(A_PATH),
            node: self.held_at(A_PATH, WHOLE_FILE),
            author: AGENT,
        };
        delete_file(&self.workspace, &request).unwrap();
    }

    /// An agent deletes the example file and renames another one, with `text`, to its path. That is no
    /// change of the first one's text.
    fn put_another_there(&self, text: &str) {
        self.delete();
        let another = file("src/another.rs");
        let made = CreateFileRequest {
            file: another.clone(),
            text: text.to_string(),
            author: AGENT,
        };
        create_file(&self.workspace, &made).unwrap();
        let renamed = RenameFileRequest {
            file: another,
            to: file(A_PATH),
            author: AGENT,
        };
        rename_file(&self.workspace, &renamed).unwrap();
    }

    /// The example file goes from the disk, the core is told and takes that in. Gives what is then
    /// told of the blocks.
    fn gone(&self) -> Vec<DocumentEvent> {
        self.disk.delete(A_PATH);
        self.take_in_and_follow()
    }

    /// The same once another program puts `text` at the example file's path.
    fn back_with(&self, text: &str) -> Vec<DocumentEvent> {
        self.disk.write(A_PATH, text);
        self.take_in_and_follow()
    }

    fn take_in_and_follow(&self) -> Vec<DocumentEvent> {
        self.look_without_following();
        self.follow()
    }

    /// The core is told that something changed, and looks at each file it holds. What it finds waits.
    fn look_without_following(&self) {
        self.disk.tell_something_changed();
        while take_in_from_disk(&self.workspace) == Ok(MoreWaits::Yes) {}
    }

    /// The whole text of the example file as the workspace holds it.
    fn text(&self) -> String {
        file_text(&self.workspace, &file(A_PATH)).unwrap().text
    }
}

fn name(name: &str) -> DocumentName {
    DocumentName::new(name).unwrap()
}

fn file(path: &str) -> FilePath {
    FilePath::new(path).unwrap()
}

fn lost(document: &str, block: u64) -> DocumentEvent {
    DocumentEvent::BlockLost {
        document: name(document),
        block,
    }
}

/// The changes that `events` tell of the blocks of `document`.
fn changes_in(events: &[DocumentEvent], document: &str) -> Vec<BlockChange> {
    let told = events.iter().filter_map(|event| match event {
        DocumentEvent::BlockChanged {
            document: told_of,
            change,
        } if *told_of == name(document) => Some(change.clone()),
        _ => None,
    });
    told.collect()
}

fn block_edit(range: Range<usize>, text: &str) -> BlockEdit {
    BlockEdit {
        range,
        text: text.to_string(),
    }
}

#[test]
fn a_whole_file_block_follows_two_keys() {
    let core = Core::over_version_a();
    core.add("main", A_PATH, WHOLE_FILE);

    core.type_in(A_PATH, &[(1037..1037, "(")]);
    core.type_in(A_PATH, &[(1038..1038, ")")]);
    let changes = core.follow_in_main();

    assert_eq!(changes.len(), 2);
    assert_eq!(changes[0].edits, [block_edit(1037..1037, "(")]);
    assert_eq!(changes[1].edits, [block_edit(1038..1038, ")")]);
    assert_eq!(changes[0].number, ChangeNumber::FIRST);
    assert_eq!(changes[1].number, ChangeNumber::FIRST.next());
    assert!(changes[0].old.to_string().starts_with("5613ed51"));
    assert!(changes[0].new.to_string().starts_with("769010e9"));
    assert_eq!(changes[1].old, changes[0].new);
    assert_eq!(changes[1].lines, (1, 38));
    assert_eq!(changes[1].author, PERSON);
    let block = core.block();
    assert_eq!(block.text.len(), 1048);
    assert!(block.version.to_string().starts_with("f7dc094e"));
    assert_eq!(block.version, changes[1].new);
}

#[test]
fn text_put_at_either_end_of_the_file_is_in_a_whole_file_block() {
    let core = Core::over_version_a();
    core.add("main", A_PATH, WHOLE_FILE);

    core.type_in(A_PATH, &[(0..0, "// a\n"), (1046..1046, "// b\n")]);
    let changes = core.follow_in_main();

    let text = core.text();
    assert_eq!(changes.len(), 1);
    assert_eq!(after_edits(VERSION_A, &changes[0].edits), text);
    assert_eq!(changes[0].lines, (1, 40));
    assert_eq!(core.block().text, text);
}

#[test]
fn a_block_of_now_follows_a_change_above_it() {
    let core = Core::over_version_a();
    let before = core.add("main", A_PATH, NOW);

    core.replace(AT, AT_RENAMED);
    let changes = core.follow_in_main();

    let block = core.block();
    assert_eq!(block.state, BlockState::Shown);
    assert_eq!(block.text, before.text);
    assert_eq!(block.lines, (35, 37));
    assert_eq!(changes.len(), 1);
    assert_eq!(changes[0].block, before.number);
    assert_eq!(changes[0].edits, []);
    assert_eq!(changes[0].old, before.version);
    assert_eq!(changes[0].new, block.version);
    assert_ne!(changes[0].new, before.version);
    assert_eq!(changes[0].author, AGENT);
}

#[test]
fn lines_put_above_a_block_move_its_lines() {
    let core = Core::over_version_a();
    let before = core.add("main", A_PATH, NOW);

    core.type_in(A_PATH, &[(0..0, "// one\n// two\n")]);
    let changes = core.follow_in_main();

    assert_eq!(changes[0].lines, (37, 39));
    assert_eq!(core.block().lines, (37, 39));
    assert_eq!(core.block().text, before.text);
}

#[test]
fn an_agents_function_below_now_is_outside_the_block() {
    let core = Core::over_version_a();
    let before = core.add("main", A_PATH, NOW);
    let request = InsertNodeRequest {
        file: file(A_PATH),
        beside: Beside::After(core.held_at(A_PATH, NOW)),
        text: "fn later(&self) {}".to_string(),
        author: AGENT,
    };

    insert_node(&core.workspace, &request).unwrap();
    let changes = core.follow_in_main();

    assert!(core.text().contains("fn later(&self) {}"));
    assert_eq!(core.block().text, before.text);
    assert_eq!(core.block().lines, (35, 37));
    assert_eq!(changes[0].edits, []);
}

#[test]
fn text_somebody_else_puts_at_either_edge_of_a_block_is_outside_it() {
    let core = Core::over_version_a();
    let before = core.add("main", A_PATH, NOW);
    let edges = [LINES_OF_NOW.start, LINES_OF_NOW.end].map(|edge| (edge..edge, "// x\n"));

    core.type_in(A_PATH, &edges);
    let changes = core.follow_in_main();

    let block = core.block();
    assert_eq!(block.state, BlockState::Shown);
    assert_eq!(block.text, before.text);
    assert_eq!(block.lines, (36, 38));
    assert_eq!(changes[0].edits, []);
}

#[test]
fn an_agents_edit_inside_now_is_in_its_block() {
    let core = Core::over_version_a();
    let before = core.add("main", A_PATH, NOW);

    core.replace(NOW, NOW_COMMENTED);
    let changes = core.follow_in_main();

    let block = core.block();
    assert_eq!(block.text, format!("    {NOW_COMMENTED}\n"));
    assert_eq!(block.lines, (35, 38));
    assert_eq!(changes.len(), 1);
    assert_eq!(changes[0].lines, (35, 38));
    assert!(!changes[0].edits.is_empty());
    let ends = changes[0].edits.iter().map(|edit| edit.range.end);
    assert!(ends.max() <= Some(before.text.len()));
    assert_eq!(after_edits(&before.text, &changes[0].edits), block.text);
}

#[test]
fn an_edit_across_a_blocks_edge_takes_out_the_part_inside() {
    let core = Core::over_version_a();
    let before = core.add("main", A_PATH, NOW);
    let across_the_end = (1042..1046, "// end\n");
    let across_the_start = (980..990, "// start\n");

    core.type_in(A_PATH, &[across_the_start, across_the_end]);
    let changes = core.follow_in_main();

    let block = core.block();
    assert_eq!(block.text, VERSION_A[990..1042]);
    assert_eq!(after_edits(&before.text, &changes[0].edits), block.text);
    assert!(changes[0].edits.iter().all(|edit| edit.text.is_empty()));
}

#[test]
fn a_block_whose_text_is_all_deleted_keeps_its_place_and_its_label() {
    let core = Core::over_version_a();
    core.add("main", A_PATH, NOW);

    core.type_in(A_PATH, &[(LINES_OF_NOW, "")]);
    let changes = core.follow_in_main();
    let empty = core.block();
    core.type_in(A_PATH, &[(0..0, "// one\n")]);
    core.follow();

    assert_eq!(changes[0].edits, [block_edit(0..58, "")]);
    assert_eq!(empty.state, BlockState::Shown);
    assert_eq!(empty.text, "");
    assert_eq!(empty.kind, "function_item");
    assert_eq!(empty.first_line, "fn now(&self) -> SystemTime {");
    assert_eq!(empty.lines, (35, 35));
    assert_eq!(core.block().state, BlockState::Shown);
    assert_eq!(core.block().lines, (36, 36));
}

#[test]
fn a_block_inside_what_an_edit_took_out_is_empty() {
    let core = Core::over_version_a();
    core.add("main", A_PATH, NOW);

    core.type_in(A_PATH, &[(980..1045, "// gone\n")]);
    let changes = core.follow_in_main();

    assert_eq!(changes[0].edits, [block_edit(0..58, "")]);
    assert_eq!(core.block().state, BlockState::Shown);
    assert_eq!(core.block().text, "");
}

#[test]
fn an_outside_change_is_followed() {
    let core = Core::over_version_a();
    let read_in_a = core.held_at(A_PATH, NOW);
    let before = core.add("main", A_PATH, NOW);

    core.disk.write(A_PATH, &VERSION_D);
    let refused = core.try_to_replace(read_in_a, "fn now() {}");
    let changes = core.follow_in_main();

    assert!(refused.is_err());
    let block = core.block();
    assert_eq!(block.state, BlockState::Shown);
    assert_eq!(block.text, before.text);
    assert_eq!(block.lines, (35, 37));
    assert_eq!(changes.len(), 1);
    assert_eq!(changes[0].old, before.version);
    assert_eq!(changes[0].author, Author::Disk);
    assert_eq!(changes[0].edits, []);
}

/// The disk changes before the blocks are added, and again before a command looks at it.
#[test]
fn a_block_added_just_after_an_outside_change_follows_the_next_one() {
    let core = Core::over_version_a();
    core.add("open", A_PATH, AT);
    core.disk.write(A_PATH, &VERSION_D);
    let now_in_d = position_of(&core, A_PATH, "fn now(&self) -> SystemTime {");
    let of_now = core.add("main", A_PATH, now_in_d);
    let of_the_whole = core.add("whole", A_PATH, WHOLE_FILE);
    core.disk.write(A_PATH, &format!("// e\n{}", *VERSION_D));

    core.type_in(A_PATH, &[(0..0, "// f\n")]);
    let events = core.follow();

    for (document, before) in [("main", &of_now), ("whole", &of_the_whole)] {
        let changes = changes_in(&events, document);
        let after = &core.blocks(document)[0];
        assert_eq!(changes.len(), 2, "{document}");
        assert_eq!(changes[0].old, before.version);
        assert_eq!(changes[0].author, Author::Disk);
        assert_eq!(changes[1].old, changes[0].new);
        assert_eq!(after.state, BlockState::Shown);
        assert_eq!(after.version, changes[1].new);
        let edits = [changes[0].edits.clone(), changes[1].edits.clone()].concat();
        assert_eq!(after_edits(&before.text, &edits), after.text);
    }
    assert_eq!(changes_in(&events, "open").len(), 3);
    assert_eq!(core.block().lines, (37, 39));
}

/// The first `add` takes the disk's change in, so the block in its way can follow it.
#[test]
fn an_add_refused_for_an_outside_change_is_done_once_that_is_followed() {
    let core = Core::over_version_a();
    core.add("main", A_PATH, NOW);
    core.disk.write(A_PATH, &VERSION_D);
    let request = AddBlockRequest {
        document: name("main"),
        file: file(A_PATH),
        node: core.held_at(A_PATH, AT),
        place: Place::Bottom,
    };

    let refused = add_block(&core.documents, &request);
    core.follow();
    let added = add_block(&core.documents, &request);

    let block = BlockNumber(1);
    assert_eq!(refused, Err(DocumentsRefusal::BlockBehind { block }));
    assert_eq!(added.unwrap().number, BlockNumber(2));
}

#[test]
fn a_save_is_passed_on() {
    let core = Core::over_version_a();
    core.add("main", A_PATH, NOW);
    core.add("beside", A_PATH, WHOLE_FILE);
    open_document(&core.documents, &name("empty")).unwrap();
    core.type_in(A_PATH, &[(0..0, "\n")]);
    core.follow();
    assert!(core.block().unsaved);

    core.save(A_PATH);
    let events = core.follow();

    let version = core.block().version;
    let saved = |document: &str| DocumentEvent::FileSaved {
        document: name(document),
        file: file(A_PATH),
        version,
        author: PERSON,
    };
    assert_eq!(events, [saved("beside"), saved("main")]);
    assert!(!core.block().unsaved);
}

#[test]
fn a_change_already_passed_is_skipped() {
    let core = Core::over_version_a();
    core.add("main", A_PATH, NOW);
    core.type_in(A_PATH, &[(0..0, "\n")]);
    core.replace(AT, AT_RENAMED);
    let events = core.announced.take();

    let first = follow_changes(&core.documents, &events);
    let after_the_first = core.block();
    let second = follow_changes(&core.documents, &events);

    assert_eq!(first.len(), 2);
    assert_eq!(second, []);
    assert_eq!(core.block(), after_the_first);
}

#[test]
fn a_block_added_while_changes_wait_does_not_go_through_them() {
    let core = Core::over_version_a();
    core.type_in(A_PATH, &[(0..0, "\n")]);
    core.add("main", A_PATH, NOW);
    core.add("whole", A_PATH, WHOLE_FILE);

    let waited = core.follow();
    let of_now = core.block();
    core.type_in(A_PATH, &[(0..0, "// two\n")]);
    let next = core.follow();

    assert_eq!(waited, []);
    assert_eq!(of_now.lines, (36, 38));
    assert_eq!(next.len(), 2);
    assert_eq!(core.block().lines, (37, 39));
    assert_eq!(core.block().text, VERSION_A[LINES_OF_NOW]);
}

#[test]
fn each_document_with_a_block_of_the_file_is_told() {
    let core = Core::over_version_a();
    core.add("main", A_PATH, NOW);
    core.add("main", A_PATH, AT);
    core.add("beside", A_PATH, NOW);

    core.type_in(A_PATH, &[(0..0, "\n")]);
    let events = core.follow();

    let blocks_told = |document: &str| -> Vec<BlockNumber> {
        let changes = changes_in(&events, document);
        changes.iter().map(|change| change.block).collect()
    };
    assert_eq!(blocks_told("main"), [BlockNumber(1), BlockNumber(2)]);
    assert_eq!(blocks_told("beside"), [BlockNumber(1)]);
}

#[test]
fn a_change_to_another_file_moves_nothing() {
    let core = Core::over_version_a();
    core.disk.write("notes.txt", "one\n");
    let before = core.add("main", A_PATH, NOW);

    core.type_in("notes.txt", &[(0..0, "\n")]);
    core.save("notes.txt");

    assert_eq!(core.follow(), []);
    assert_eq!(core.block(), before);
}

/// Another file with another text is renamed to the path. That is no change of the first one's text, so
/// there is none that leads the block of a part from the one to the other.
#[test]
fn a_block_at_another_version_is_left_behind_and_a_whole_file_is_not() {
    let core = Core::over_version_a();
    core.add("main", A_PATH, NOW);
    core.add("whole", A_PATH, WHOLE_FILE);
    core.put_another_there(&VERSION_D);

    core.type_in(A_PATH, &[(0..0, "\n")]);
    let before_the_event = core.block();
    let events = core.follow();

    assert_eq!(changes_in(&events, "main"), []);
    assert_eq!(before_the_event.state, BlockState::Behind);
    assert_eq!(before_the_event.text, "");
    assert_eq!(core.block(), before_the_event);
    let of_the_whole = changes_in(&events, "whole");
    assert_eq!(of_the_whole.len(), 1);
    assert_eq!(of_the_whole[0].edits, [block_edit(0..0, "\n")]);
    assert_eq!(core.blocks("whole")[0].state, BlockState::Shown);
    assert_eq!(core.blocks("whole")[0].lines, (1, 39));
}

/// A second window opens the document while the event thread is busy. It gets the block with its
/// text, and all that goes with it is of one moment.
#[test]
fn a_document_opened_before_a_change_is_followed_has_its_blocks_caught_up() {
    let core = Core::over_version_a();
    let before = core.add("main", A_PATH, NOW);
    core.type_in(A_PATH, &[(0..0, "// one\n// two\n")]);
    core.replace(
        position_of(&core, A_PATH, "fn now(&self) -> SystemTime {"),
        NOW_COMMENTED,
    );

    let opened = open_document(&core.documents, &name("main")).unwrap();
    let block = &opened.blocks[0];

    let now = file_text(&core.workspace, &file(A_PATH)).unwrap();
    assert_eq!(block.state, BlockState::Shown);
    assert_eq!(block.text, format!("    {NOW_COMMENTED}\n"));
    assert_ne!(block.text, before.text);
    assert_eq!(block.lines, (37, 40));
    assert_eq!(block.version, now.version);
    assert_eq!(block.last_change, now.last_change);
    assert_eq!(block.last_change.number_or_zero(), 2);
    assert!(block.unsaved);
    assert_eq!(core.block(), *block);
}

/// Reading keeps nothing, so each change is still told, once. A window that read the text has had the
/// numbers up to the block's last change, and skips them.
#[test]
fn a_change_read_before_it_is_followed_is_still_told_once() {
    let core = Core::over_version_a();
    let before = core.add("main", A_PATH, NOW);
    core.type_in(
        A_PATH,
        &[(LINES_OF_NOW.start + 4..LINES_OF_NOW.start + 4, "pub ")],
    );

    let read = core.block();
    let events = core.announced.take();
    let told = changes_in(&follow_changes(&core.documents, &events), "main");
    let told_again = follow_changes(&core.documents, &events);

    assert_eq!(told.len(), 1);
    assert!(read.last_change.holds(told[0].number));
    assert_eq!(after_edits(&before.text, &told[0].edits), read.text);
    assert_eq!((told[0].new, told[0].lines), (read.version, read.lines));
    assert_eq!(told_again, []);
    assert_eq!(core.block(), read);

    core.type_in(A_PATH, &[(0..0, "\n")]);
    let next = core.follow_in_main();
    assert_eq!(next.len(), 1);
    assert!(!read.last_change.holds(next[0].number));
    assert_eq!(next[0].old, read.version);
}

/// The event of the rename is lost, as when the thread that follows panics on it.
#[test]
fn blocks_catch_up_with_what_was_never_followed() {
    let core = Core::over_version_a();
    let before = core.add("main", A_PATH, NOW);
    core.replace(AT, AT_RENAMED);
    core.announced.take();

    catch_up(&core.documents);
    let moved_by = core.text().len() - VERSION_A.len();
    core.type_in(A_PATH, &[(1037 + moved_by..1037 + moved_by, "(")]);
    let changes = core.follow_in_main();

    assert_eq!(changes.len(), 1);
    assert_eq!(changes[0].edits, [block_edit(51..51, "(")]);
    assert_eq!(changes[0].number, ChangeNumber::FIRST.next());
    let block = core.block();
    assert_eq!(after_edits(&before.text, &changes[0].edits), block.text);
    assert_eq!(block.version, changes[0].new);
}

#[test]
fn what_was_caught_up_with_is_not_told_later() {
    let core = Core::over_version_a();
    core.add("main", A_PATH, NOW);
    core.add("whole", A_PATH, WHOLE_FILE);
    core.replace(AT, AT_RENAMED);
    let lost = core.announced.take();

    catch_up(&core.documents);
    let told = follow_changes(&core.documents, &lost);

    assert!(!lost.is_empty());
    assert_eq!(told, []);
}

/// Each change puts one line above the blocks, so a block's lines say how many its text has had. An
/// agent makes them all the while, and nobody follows.
#[test]
fn what_a_read_gives_is_of_one_moment_while_an_agent_types() {
    let core = Core::over(SMALL_PATH, SMALL_TEXT);
    let b = core.add(
        "main",
        SMALL_PATH,
        position_of(&core, SMALL_PATH, "fn b() {"),
    );
    let c = core.add(
        "main",
        SMALL_PATH,
        position_of(&core, SMALL_PATH, "fn c() {}"),
    );
    let lines_above = |block: &BlockNow, before: &BlockNow| {
        assert_eq!(block.state, BlockState::Shown);
        assert_eq!(block.text, before.text);
        (block.lines.0 - before.lines.0) as u64
    };

    std::thread::scope(|scope| {
        scope.spawn(|| {
            (0..200).for_each(|_| {
                core.type_in(SMALL_PATH, &[(0..0, "// a\n")]);
            });
        });
        for _ in 0..200 {
            let [now_b, now_c] = &core.blocks("main")[..] else {
                panic!("two blocks")
            };
            assert_eq!(lines_above(now_b, &b), now_b.last_change.number_or_zero());
            assert_eq!(lines_above(now_c, &c), now_b.last_change.number_or_zero());
            assert_eq!(now_b.version, now_c.version);
            assert_eq!(now_b.last_change, now_c.last_change);
        }
    });
}

/// The file changed on the disk, and no command has looked. The change is nobody's yet, so a block of
/// a part of the file cannot go through it; the first command that looks makes it one to follow.
#[test]
fn a_block_is_behind_a_change_of_the_disk_that_no_command_took_in() {
    let core = Core::over_version_a();
    let read_in_a = core.held_at(A_PATH, NOW);
    let before = core.add("main", A_PATH, NOW);
    core.disk.write(A_PATH, &VERSION_D);

    let not_taken_in = core.block();
    core.try_to_replace(read_in_a, "fn now() {}").unwrap_err();
    let taken_in = core.block();

    assert_eq!(not_taken_in.state, BlockState::Behind);
    assert_eq!(not_taken_in.text, "");
    assert_eq!(not_taken_in.version, before.version);
    assert_eq!(taken_in.state, BlockState::Shown);
    assert_eq!(taken_in.text, before.text);
    assert_eq!(core.follow_in_main().len(), 1);
}

/// A path's numbers go on after its file is deleted, so the block needs to forget nothing.
#[test]
fn a_file_deleted_and_there_again_is_followed_once_more() {
    let core = Core::over_version_a();
    core.add("main", A_PATH, NOW);
    core.type_in(A_PATH, &[(0..0, "\n")]);
    core.type_in(A_PATH, &[(0..1, "")]);
    core.follow();

    core.delete();
    let told_of_the_delete = core.follow();
    let while_gone = core.block();
    core.disk.write(A_PATH, VERSION_A);
    core.type_in(A_PATH, &[(0..0, "// one\n")]);
    let changes = core.follow_in_main();

    assert_eq!(told_of_the_delete, [lost("main", 1)]);
    assert_eq!(while_gone.state, BlockState::Lost);
    let authors: Vec<Author> = changes.iter().map(|change| change.author).collect();
    assert_eq!(authors, [Author::Disk, PERSON], "the return, and the key");
    assert_eq!(changes[0].edits, []);
    assert_eq!(core.block().state, BlockState::Shown);
    assert_eq!(core.block().text, VERSION_A[LINES_OF_NOW]);
}

// A file that comes back

#[test]
fn a_lost_block_is_shown_by_the_change_that_brings_its_file_back() {
    let core = Core::over_version_a();
    let before = core.add("main", A_PATH, NOW);

    assert_eq!(core.gone(), [lost("main", 1)]);
    assert_eq!(core.block().state, BlockState::Lost);
    let changes = changes_in(&core.back_with(VERSION_A), "main");

    let [back] = &changes[..] else {
        panic!("not one change: {changes:?}");
    };
    assert_eq!(
        (back.number, back.author),
        (ChangeNumber::FIRST, Author::Disk)
    );
    assert_eq!((back.old, back.new), (before.version, before.version));
    assert_eq!(back.edits, []);
    let shown = core.block();
    assert_eq!(shown.state, BlockState::Shown);
    assert_eq!((shown.text, shown.lines), (before.text, before.lines));
}

/// The text that is back differs in the block's own bytes, in the lines above it, or from inside the
/// function above to inside the block.
#[test]
fn a_block_of_part_of_a_file_follows_a_return_changed_inside_above_and_across_it() {
    let now = &VERSION_A[LINES_OF_NOW];
    let inside = VERSION_A.replacen("self.time\n", "SystemTime::now()\n", 1);
    let above = format!("// one\n{VERSION_A}");
    let (cut_from, cut_to) = (LINES_OF_NOW.start - 20, LINES_OF_NOW.start + 7);
    let across = [&VERSION_A[..cut_from], &VERSION_A[cut_to..]].concat();
    let returns = [
        (inside, now.replacen("self.time", "SystemTime::now()", 1)),
        (above, now.to_string()),
        (across, now[7..].to_string()),
    ];
    for (text, expected) in returns {
        let core = Core::over_version_a();
        let before = core.add("main", A_PATH, NOW);
        core.gone();

        let changes = changes_in(&core.back_with(&text), "main");

        assert_eq!(changes.len(), 1);
        let after = core.block();
        assert_eq!(after.state, BlockState::Shown);
        assert_eq!(after.text, expected);
        assert_eq!(after_edits(&before.text, &changes[0].edits), after.text);
        assert_eq!(
            (changes[0].new, changes[0].lines),
            (after.version, after.lines)
        );
    }
}

#[test]
fn each_block_in_each_document_is_told_of_the_return() {
    let core = Core::over_version_a();
    core.add("main", A_PATH, NOW);
    core.add("main", A_PATH, AT);
    core.add("beside", A_PATH, WHOLE_FILE);

    let gone = core.gone();
    let back = core.back_with(&VERSION_D);

    assert_eq!(gone, [lost("beside", 1), lost("main", 1), lost("main", 2)]);
    let blocks_told = |document: &str| -> Vec<BlockNumber> {
        let changes = changes_in(&back, document);
        changes.iter().map(|change| change.block).collect()
    };
    assert_eq!(back.len(), 3);
    assert_eq!(blocks_told("beside"), [BlockNumber(1)]);
    assert_eq!(blocks_told("main"), [BlockNumber(1), BlockNumber(2)]);
}

/// The file is there again, and nothing has looked. A reading keeps nothing, so it has no change to
/// take the block of a part through; a whole file needs none.
#[test]
fn a_block_of_part_is_behind_only_until_the_return_is_taken_in() {
    let core = Core::over_version_a();
    let before = core.add("main", A_PATH, NOW);
    core.add("whole", A_PATH, WHOLE_FILE);
    core.gone();
    core.disk.write(A_PATH, &VERSION_D);

    let read = [core.block().state, core.blocks("whole")[0].state.clone()];
    core.back_with(&VERSION_D);

    assert_eq!(read, [BlockState::Behind, BlockState::Shown]);
    assert_eq!(core.block().state, BlockState::Shown);
    assert_eq!(core.block().text, before.text);
}

/// The line put in above the block, the loss and the return are not followed yet, but the workspace keeps
/// them. A reading takes the block through them all: also when the same text is back and no command has
/// looked, as the file is then held as it was. Another text is a change that nobody has taken in.
#[test]
fn a_block_of_part_is_read_through_the_changes_that_wait_once_its_file_is_back() {
    let with_a_line = format!("// one\n{VERSION_A}");
    let with_two_lines = format!("// two\n{with_a_line}");
    for (back, read_before_the_look, first_line) in [
        (&with_a_line, BlockState::Shown, 1),
        (&with_two_lines, BlockState::Behind, 2),
    ] {
        let core = Core::over_version_a();
        let before = core.add("main", A_PATH, NOW);
        core.type_in(A_PATH, &[(0..0, "// one\n")]);
        core.save(A_PATH);
        core.disk.delete(A_PATH);
        core.look_without_following();
        core.disk.write(A_PATH, back);

        let not_looked_at = core.block();
        core.look_without_following();
        let not_followed = core.block();
        let told = core.follow();
        let followed = core.block();

        assert_eq!(not_looked_at.state, read_before_the_look);
        if not_looked_at.state == BlockState::Shown {
            assert_eq!(not_looked_at.text, before.text);
            assert_eq!(not_looked_at.lines, moved_down(before.lines, 1));
        }
        assert_eq!(not_followed.state, BlockState::Shown);
        assert_eq!(not_followed.text, before.text);
        assert_eq!(not_followed.lines, moved_down(before.lines, first_line));
        assert_eq!(followed, not_followed);
        let numbers: Vec<u64> = changes_in(&told, "main")
            .iter()
            .map(|change| change.number.get())
            .collect();
        assert_eq!(numbers, [1, 2], "the line, and the return");
        assert!(told.contains(&lost("main", 1)));
    }
}

/// `lines` with `count` lines put in above them.
fn moved_down(lines: (usize, usize), count: usize) -> (usize, usize) {
    (lines.0 + count, lines.1 + count)
}

/// A file deleted, by whoever, loses each of its blocks, in the document's order, and the other
/// file's blocks are not told of.
#[test]
fn a_deleted_file_loses_each_of_its_blocks() {
    let core = Core::over_version_a();
    core.add("main", A_PATH, NOW);
    core.add("main", A_PATH, AT);
    core.add("beside", A_PATH, WHOLE_FILE);
    core.follow();

    core.delete();
    let events = core.follow();

    assert_eq!(
        events,
        [lost("beside", 1), lost("main", 1), lost("main", 2)]
    );
}

/// A block left behind (another file with another text was renamed to its path) is lost with
/// the rest.
#[test]
fn a_block_left_behind_is_lost_when_its_file_is_deleted() {
    let core = Core::over_version_a();
    core.add("main", A_PATH, NOW);
    core.put_another_there(&VERSION_D);
    core.type_in(A_PATH, &[(0..0, "\n")]);
    core.follow();
    assert_eq!(core.block().state, BlockState::Behind);

    core.delete();
    let events = core.follow();

    assert_eq!(events, [lost("main", 1)]);
    assert_eq!(core.block().state, BlockState::Lost);
}

/// The file of the property: `b` is the block of its middle lines, and `c` touches it.
const SMALL_PATH: &str = "src/small.rs";
const SMALL_TEXT: &str = "fn a() {}\nfn b() {\n    1;\n}\nfn c() {}\nfn d() {}\n";

/// What the property types: nothing (a delete), plain text, line ends, and a long character.
const PIECES: [&str; 6] = ["", "x", "\n", "one\ntwo", "é", "\n\n"];

/// One step of the property.
#[derive(Clone, Debug)]
enum Step {
    /// The person puts texts in place of ranges of the file, all in one change.
    Type(Vec<(Index, Index, &'static str)>),
    /// The person takes back one of the edits made so far, if it can be.
    TakeBack(Index),
}

fn step() -> impl Strategy<Value = Step> {
    let edit = (any::<Index>(), any::<Index>(), select(&PIECES[..]));
    prop_oneof![
        4 => prop::collection::vec(edit, 1..4).prop_map(Step::Type),
        1 => any::<Index>().prop_map(Step::TakeBack),
    ]
}

/// The edits as ranges of `text` that lie apart, on character boundaries, first to last.
fn apart<'a>(text: &str, edits: &[(Index, Index, &'a str)]) -> Vec<(Range<usize>, &'a str)> {
    let boundaries: Vec<usize> = (0..=text.len())
        .filter(|at| text.is_char_boundary(*at))
        .collect();
    let mut ranges: Vec<(Range<usize>, &str)> = edits
        .iter()
        .map(|(one, other, text)| {
            let (one, other) = (*one.get(&boundaries), *other.get(&boundaries));
            (one.min(other)..one.max(other), *text)
        })
        .collect();
    ranges.sort_by_key(|(range, _)| (range.start, range.end));
    ranges.into_iter().fold(Vec::new(), |mut apart, edit| {
        if apart
            .last()
            .is_none_or(|(before, _)| before.end < edit.0.start)
        {
            apart.push(edit);
        }
        apart
    })
}

/// Makes the step, and gives the number of the typed edit it made, if it made one.
fn make(core: &Core, step: &Step, typed: &[ChangeNumber]) -> Option<ChangeNumber> {
    match step {
        Step::Type(edits) => {
            let text = file_text(&core.workspace, &file(SMALL_PATH)).unwrap().text;
            Some(core.type_in(SMALL_PATH, &apart(&text, edits)))
        }
        Step::TakeBack(_) if typed.is_empty() => None,
        Step::TakeBack(which) => {
            let edit = TypedEdit {
                file: file(SMALL_PATH),
                number: *which.get(typed),
            };
            let request = TakeBackRequest {
                edits: vec![edit],
                author: PERSON,
            };
            // An edit that cannot be taken back is refused, and nothing changes.
            let taken_back = take_back(&core.workspace, &request).ok()?;
            Some(taken_back.made[0].by.number)
        }
    }
}

/// The position of the function of the file at `path` whose first line is `first_line`.
fn position_of(core: &Core, path: &str, first_line: &str) -> u32 {
    let request = NodesRequest {
        file: file(path),
        kind: Some("function_item".to_string()),
        lines: None,
    };
    let functions = nodes(&core.workspace, &request).unwrap();
    let found = functions.iter().find(|line| line.first_line == first_line);
    found.unwrap().id.position
}

proptest! {
    #![proptest_config(Config {
        rng_seed: RngSeed::Fixed(20_261_226),
        failure_persistence: None,
        ..Config::default()
    })]

    /// Every `BlockChanged`'s edits, applied in order to the block's text before, give its text
    /// after, and its lines are the block's. Blocks that touch never come to overlap.
    #[test]
    fn edits_applied_to_the_old_text_give_the_new_text(
        steps in prop::collection::vec(step(), 1..12),
    ) {
        let core = Core::over(SMALL_PATH, SMALL_TEXT);
        core.add("main", SMALL_PATH, position_of(&core, SMALL_PATH, "fn b() {"));
        core.add("main", SMALL_PATH, position_of(&core, SMALL_PATH, "fn c() {}"));
        core.add("whole", SMALL_PATH, WHOLE_FILE);
        let mut typed = Vec::new();
        for step in &steps {
            let before = [core.blocks("main"), core.blocks("whole")].concat();
            let made = make(&core, step, &typed);
            typed.extend(made);
            let events = core.follow();
            let changes = [changes_in(&events, "main"), changes_in(&events, "whole")].concat();
            let after = [core.blocks("main"), core.blocks("whole")].concat();

            prop_assert_eq!(changes.len(), if made.is_some() { 3 } else { 0 });
            for ((change, before), after) in changes.iter().zip(&before).zip(&after) {
                prop_assert_eq!(&after.state, &BlockState::Shown);
                prop_assert_eq!(after_edits(&before.text, &change.edits), after.text.clone());
                prop_assert_eq!(change.lines, after.lines);
                prop_assert_eq!(change.new, after.version);
            }
            let [b, c, whole] = &after[..] else { panic!("three blocks") };
            prop_assert!(one_above_the_other(&whole.text, b, c));
        }
    }
}
