//! The `documents` feature: named, ordered lists of blocks, each a stretch of one file. Every
//! test builds it in memory over a workspace holding version A of `fixed_clock.rs`.

mod support;

use std::panic::{AssertUnwindSafe, catch_unwind, resume_unwind};
use std::sync::Arc;
use std::thread;

use sorcerer_ide::documents::commands::add_block::{AddBlockRequest, add_block};
use sorcerer_ide::documents::commands::follow_changes::follow_changes;
use sorcerer_ide::documents::commands::open_document::open_document;
use sorcerer_ide::documents::commands::redo::redo;
use sorcerer_ide::documents::commands::remove_block::remove_block;
use sorcerer_ide::documents::commands::restore_documents::restore_documents;
use sorcerer_ide::documents::commands::save_document::save_document;
use sorcerer_ide::documents::commands::tell::tell;
use sorcerer_ide::documents::commands::type_in_blocks::{TypeInBlocksRequest, type_in_blocks};
use sorcerer_ide::documents::commands::undo::undo;
use sorcerer_ide::documents::main::{Documents, TestStore};
use sorcerer_ide::documents::queries::document_text::document_text;
use sorcerer_ide::documents::queries::nodes_to_add::{NodeToAdd, nodes_to_add};
use sorcerer_ide::documents::{
    BlockNow, BlockNumber, BlockState, DocumentEvent, DocumentName, DocumentNow, DocumentsRefusal,
    ListNumber, Place,
};
use sorcerer_ide::documents::{BlockTextEdit, GroupNumber, InGroup};
use sorcerer_ide::kernel::hex_start::HexStart;
use sorcerer_ide::workspace::commands::discard_edits::{DiscardEditsRequest, discard_edits};
use sorcerer_ide::workspace::commands::rename_file::{RenameFileRequest, rename_file};
use sorcerer_ide::workspace::commands::replace_node::{ReplaceNodeRequest, replace_node};
use sorcerer_ide::workspace::commands::take_in_from_disk::{MoreWaits, take_in_from_disk};
use sorcerer_ide::workspace::main::{Announced, TestDisk, Workspace};
use sorcerer_ide::workspace::queries::unsaved_files::unsaved_files;
use sorcerer_ide::workspace::queries::whole_lines::{WholeLinesRequest, whole_lines};
use sorcerer_ide::workspace::{Author, FilePath, HeldNode, Refusal, SessionNumber};
use support::lines_of_nodes::{NodesRequest, nodes};
use support::told_after;
use support::{
    A_PATH, AT_RENAMED, NOW_COMMENTED, SYSTEM_CLOCK, SYSTEM_CLOCK_PATH, VERSION_A, held, told,
};

const AT: u32 = 88;
const NOW: u32 = 106;

/// The feature over a workspace holding version A, and the disk behind the workspace.
fn documents_over_version_a() -> (Documents, Arc<Workspace>, TestDisk) {
    let (documents, workspace, disk, _announced) = documents_and_announced();
    (documents, workspace, disk)
}

/// The same, with what the workspace announces, for a test that follows it.
fn documents_and_announced() -> (Documents, Arc<Workspace>, TestDisk, Announced) {
    let (workspace, disk, announced) = Workspace::in_memory_announcing();
    disk.write(A_PATH, VERSION_A);
    disk.write(SYSTEM_CLOCK_PATH, SYSTEM_CLOCK);
    let workspace = Arc::new(workspace);
    let documents = Documents::in_memory(Arc::clone(&workspace));
    (documents, workspace, disk, announced)
}

fn name(name: &str) -> DocumentName {
    DocumentName::new(name).unwrap()
}

fn file(path: &str) -> FilePath {
    FilePath::new(path).unwrap()
}

/// The id of the node at `position`, as an author holds it after reading it.
fn held_at(workspace: &Workspace, path: &str, position: u32) -> HeldNode {
    let request = NodesRequest {
        file: file(path),
        kind: None,
        lines: None,
    };
    let lines = nodes(workspace, &request).unwrap();
    let line = lines.iter().find(|line| line.id.position == position);
    held(line.unwrap().id)
}

fn add(
    documents: &Documents,
    document: &str,
    path: &str,
    node: HeldNode,
    place: Place,
) -> Result<BlockNow, DocumentsRefusal> {
    let request = AddBlockRequest {
        document: name(document),
        file: file(path),
        node,
        place,
    };
    add_block(documents, &request)
}

/// Opens `document` and adds the node at `position` of version A to it, at the bottom.
fn opened_with(
    documents: &Documents,
    workspace: &Workspace,
    document: &str,
    position: u32,
) -> BlockNow {
    open_document(documents, &name(document)).unwrap();
    let node = held_at(workspace, A_PATH, position);
    add(documents, document, A_PATH, node, Place::Bottom).unwrap()
}

fn replace(workspace: &Workspace, path: &str, node: HeldNode, text: &str) -> HeldNode {
    let request = ReplaceNodeRequest {
        file: file(path),
        node,
        text: text.to_string(),
        author: Author::Session(SessionNumber::FIRST),
    };
    held(replace_node(workspace, &request).unwrap().node.unwrap().id)
}

fn numbers(document: &DocumentNow) -> Vec<u64> {
    document.blocks.iter().map(|block| block.number.0).collect()
}

/// The core is told that something changed on the disk, and takes it in.
fn look(workspace: &Workspace, disk: &TestDisk) {
    disk.tell_something_changed();
    while take_in_from_disk(workspace) == Ok(MoreWaits::Yes) {}
}

#[test]
fn a_new_document_has_no_blocks() {
    let (documents, _, _) = documents_over_version_a();

    let opened = open_document(&documents, &name("main")).unwrap();
    let read = document_text(&documents, &name("main")).unwrap();

    assert_eq!(opened.name, name("main"));
    assert!(opened.blocks.is_empty());
    assert_eq!(read, opened);
}

#[test]
fn a_document_never_opened_is_not_there() {
    let (documents, _, _) = documents_over_version_a();
    open_document(&documents, &name("main")).unwrap();

    let refused = document_text(&documents, &name("other"));

    assert_eq!(
        refused.unwrap_err(),
        DocumentsRefusal::NoSuchDocument {
            name: name("other")
        }
    );
}

#[test]
fn a_name_with_capitals_or_signs_is_refused() {
    let refused = DocumentName::new("Main!");

    assert_eq!(
        refused.unwrap_err(),
        DocumentsRefusal::BadName {
            name: "Main!".to_string()
        }
    );
}

#[test]
fn a_name_is_1_to_64_of_letters_digits_and_two_signs() {
    assert!(DocumentName::new("main_2-b").is_ok());
    assert!(DocumentName::new(&"a".repeat(64)).is_ok());
    assert!(DocumentName::new(&"a".repeat(65)).is_err());
    assert!(DocumentName::new("").is_err());
    assert_eq!(name("main").as_str(), "main");
}

#[test]
fn the_files_own_node_is_the_whole_file() {
    let (documents, workspace, _) = documents_over_version_a();

    let block = opened_with(&documents, &workspace, "main", 0);

    assert_eq!(block.number, BlockNumber(1));
    assert_eq!(block.file, file(A_PATH));
    assert_eq!(block.kind, "file");
    assert_eq!(block.lines, (1, 38));
    assert_eq!(block.text, VERSION_A);
    assert_eq!(block.state, BlockState::Shown);
    assert!(block.version.to_string().starts_with("5613ed51"));
    assert!(!block.unsaved);
}

#[test]
fn a_function_is_its_whole_lines() {
    let (documents, workspace, _) = documents_over_version_a();

    let block = opened_with(&documents, &workspace, "main", NOW);

    assert_eq!(block.lines, (35, 37));
    assert_eq!(block.text, &VERSION_A[986..1044]);
    assert_eq!(block.text.len(), 58);
    assert_eq!(block.kind, "function_item");
    assert_eq!(block.first_line, "fn now(&self) -> SystemTime {");
    assert_eq!(block.state, BlockState::Shown);
}

#[test]
fn a_block_goes_at_the_top_or_at_the_bottom() {
    let (documents, workspace, _) = documents_over_version_a();
    open_document(&documents, &name("main")).unwrap();
    let now = held_at(&workspace, A_PATH, NOW);
    let at = held_at(&workspace, A_PATH, AT);
    let system_clock = held_at(&workspace, SYSTEM_CLOCK_PATH, 0);

    add(&documents, "main", A_PATH, now, Place::Top).unwrap();
    add(&documents, "main", A_PATH, at, Place::Bottom).unwrap();
    add(
        &documents,
        "main",
        SYSTEM_CLOCK_PATH,
        system_clock,
        Place::Top,
    )
    .unwrap();

    let read = document_text(&documents, &name("main")).unwrap();
    assert_eq!(numbers(&read), vec![3, 1, 2]);
    assert_eq!(read.blocks[0].text, SYSTEM_CLOCK);
}

#[test]
fn an_added_block_is_told_with_the_order_of_its_document() {
    let (documents, workspace, _) = documents_over_version_a();
    open_document(&documents, &name("notes")).unwrap();
    let now = held_at(&workspace, A_PATH, NOW);
    let system_clock = held_at(&workspace, SYSTEM_CLOCK_PATH, 0);

    let first = add(&documents, "main", A_PATH, now.clone(), Place::Top).unwrap();
    let elsewhere = add(&documents, "notes", A_PATH, now.clone(), Place::Top).unwrap();
    add(&documents, "main", A_PATH, now, Place::Top).unwrap_err();
    let above = Place::Top;
    let second = add(&documents, "main", SYSTEM_CLOCK_PATH, system_clock, above).unwrap();

    let changed =
        |document: &str, list: u64, order: &[u64], block: BlockNow| DocumentEvent::BlocksChanged {
            document: name(document),
            list: ListNumber(list),
            order: order.iter().copied().map(BlockNumber).collect(),
            blocks: vec![block],
        };
    let expected = [
        changed("main", 1, &[1], first),
        changed("notes", 1, &[1], elsewhere),
        changed("main", 2, &[2, 1], second),
    ];
    assert_eq!(told(&documents), expected);
    assert_eq!(told(&documents), [], "each is told once");
}

/// Whoever is told may take long. A block can be added all the while, and is told of in its own turn.
#[test]
fn a_block_is_added_while_somebody_is_told_of_another() {
    let (documents, workspace, _) = documents_over_version_a();
    opened_with(&documents, &workspace, "main", AT);

    let mut told_first = Vec::new();
    tell(&documents, |events| {
        opened_with(&documents, &workspace, "main", NOW);
        told_first = events;
    });

    assert_eq!(orders_in(&told_first), [vec![1]]);
    assert_eq!(orders_in(&told(&documents)), [vec![1, 2]]);
}

#[test]
fn after_a_panic_while_something_is_told_the_next_is_told() {
    let (documents, workspace, _) = documents_over_version_a();
    opened_with(&documents, &workspace, "main", AT);

    // This panics without a word on the error output.
    let telling = || tell(&documents, |_| resume_unwind(Box::new("a panic")));
    let ended = catch_unwind(AssertUnwindSafe(telling));
    opened_with(&documents, &workspace, "main", NOW);

    assert!(ended.is_err());
    assert_eq!(orders_in(&told(&documents)), [vec![1, 2]]);
}

/// The order of the blocks that each of `events` tells.
fn orders_in(events: &[DocumentEvent]) -> Vec<Vec<u64>> {
    let order_of = |event: &DocumentEvent| match event {
        DocumentEvent::BlocksChanged { order, .. } => order.iter().map(|block| block.0).collect(),
        other => panic!("expected a changed list, got {other:?}"),
    };
    events.iter().map(order_of).collect()
}

#[test]
fn a_function_inside_the_files_block_overlaps_it() {
    let (documents, workspace, _) = documents_over_version_a();
    opened_with(&documents, &workspace, "main", 0);
    let now = held_at(&workspace, A_PATH, NOW);

    let refused = add(&documents, "main", A_PATH, now, Place::Bottom);

    let Err(DocumentsRefusal::BlockOverlaps { block, kind, .. }) = refused else {
        panic!("expected BlockOverlaps, got {refused:?}");
    };
    assert_eq!(block, BlockNumber(1));
    assert_eq!(kind, "file");
}

#[test]
fn the_whole_file_overlaps_a_function_in_it() {
    let (documents, workspace, _) = documents_over_version_a();
    let now = opened_with(&documents, &workspace, "main", NOW);
    let whole_file = held_at(&workspace, A_PATH, 0);

    let refused = add(&documents, "main", A_PATH, whole_file, Place::Bottom);

    assert_eq!(
        refused.unwrap_err(),
        DocumentsRefusal::BlockOverlaps {
            block: now.number,
            kind: "function_item".to_string(),
            first_line: "fn now(&self) -> SystemTime {".to_string(),
        }
    );
}

#[test]
fn a_function_added_twice_overlaps_itself() {
    let (documents, workspace, _) = documents_over_version_a();
    opened_with(&documents, &workspace, "main", NOW);
    let now = held_at(&workspace, A_PATH, NOW);

    let refused = add(&documents, "main", A_PATH, now, Place::Top);

    assert!(matches!(
        refused,
        Err(DocumentsRefusal::BlockOverlaps {
            block: BlockNumber(1),
            ..
        })
    ));
    let read = document_text(&documents, &name("main")).unwrap();
    assert_eq!(read.blocks.len(), 1);
}

#[test]
fn two_functions_side_by_side_do_not_overlap() {
    let (documents, workspace, _) = documents_over_version_a();
    opened_with(&documents, &workspace, "main", NOW);
    let at = held_at(&workspace, A_PATH, AT);

    let added = add(&documents, "main", A_PATH, at, Place::Bottom).unwrap();

    assert_eq!(added.number, BlockNumber(2));
}

#[test]
fn after_a_change_both_a_whole_file_and_a_function_are_shown() {
    let (documents, workspace, _, announced) = documents_and_announced();
    opened_with(&documents, &workspace, "main", 0);
    opened_with(&documents, &workspace, "beside", NOW);
    let at = held_at(&workspace, A_PATH, AT);

    let at_now = replace(&workspace, A_PATH, at, AT_RENAMED);

    let main = document_text(&documents, &name("main")).unwrap();
    let whole = &main.blocks[0];
    assert_eq!(whole.state, BlockState::Shown);
    assert!(whole.text.contains("instant: SystemTime"));
    assert!(whole.unsaved);
    assert_eq!(whole.lines, (1, 38));
    assert!(!whole.version.to_string().starts_with("5613ed51"));
    let beside = document_text(&documents, &name("beside")).unwrap();
    let now = &beside.blocks[0];
    assert_eq!(now.state, BlockState::Shown);
    assert_eq!(now.text, &VERSION_A[986..1044]);
    assert_eq!(now.lines, (35, 37));
    assert_eq!(now.first_line, "fn now(&self) -> SystemTime {");
    assert_eq!(now.version, whole.version);
    assert_eq!(now.last_change, whole.last_change);
    assert!(now.unsaved);

    follow_changes(&documents, &announced.take());

    let followed = document_text(&documents, &name("beside")).unwrap();
    assert_eq!(followed, beside);
    add(&documents, "beside", A_PATH, at_now, Place::Bottom).unwrap();
}

#[test]
fn after_the_file_is_deleted_its_block_is_lost() {
    let (documents, workspace, disk) = documents_over_version_a();
    opened_with(&documents, &workspace, "main", 0);

    disk.delete(A_PATH);
    let not_looked_at = document_text(&documents, &name("main")).unwrap();
    look(&workspace, &disk);

    assert_eq!(not_looked_at.blocks[0].state, BlockState::Shown);
    let read = document_text(&documents, &name("main")).unwrap();
    let lost = &read.blocks[0];
    assert_eq!(lost.state, BlockState::Lost);
    assert_eq!(lost.text, "");
    assert_eq!(lost.kind, "file");
    assert!(lost.version.to_string().starts_with("5613ed51"));
}

#[test]
fn a_folder_at_the_files_path_makes_its_block_lost() {
    let (documents, workspace, disk) = documents_over_version_a();
    opened_with(&documents, &workspace, "main", 0);

    disk.delete(A_PATH);
    disk.write(&format!("{A_PATH}/inner.rs"), "fn a() {}\n");
    look(&workspace, &disk);

    let read = document_text(&documents, &name("main")).unwrap();
    assert_eq!(read.blocks[0].state, BlockState::Lost);
    assert_eq!(read.blocks[0].text, "");
}

#[test]
fn a_block_whose_file_is_not_utf8_is_unreadable_and_says_why() {
    let (documents, workspace, disk) = documents_over_version_a();
    opened_with(&documents, &workspace, "main", 0);

    disk.write_bytes(A_PATH, &[0x66, 0xff, 0x0a]);
    look(&workspace, &disk);

    let read = document_text(&documents, &name("main")).unwrap();
    let unreadable = &read.blocks[0];
    assert_eq!(
        unreadable.state,
        BlockState::Unreadable {
            reason: Refusal::NotUtf8 { file: file(A_PATH) }
        }
    );
    assert_eq!(unreadable.text, "");
    assert_eq!(unreadable.lines, (1, 38));
    assert_eq!(unreadable.kind, "file");
    assert!(unreadable.version.to_string().starts_with("5613ed51"));
    assert!(!unreadable.unsaved);
}

#[test]
fn a_file_with_an_unreadable_block_takes_no_new_block() {
    let (documents, workspace, disk) = documents_over_version_a();
    opened_with(&documents, &workspace, "main", NOW);
    let at = held_at(&workspace, A_PATH, AT);

    disk.write_bytes(A_PATH, &[0x66, 0xff, 0x0a]);

    let refused = add(&documents, "main", A_PATH, at, Place::Bottom);
    assert_eq!(
        refused.unwrap_err(),
        DocumentsRefusal::Workspace(Refusal::NotUtf8 { file: file(A_PATH) })
    );
}

#[test]
fn a_whole_file_blocks_lines_are_the_workspaces() {
    let texts = [
        "fn a() {}\n\n\n",
        "fn a() {}",
        "fn a() {}\n// end",
        "fn a() {}\r\n\r\n",
        "\n",
        "",
    ];
    for text in texts {
        let (workspace, disk) = Workspace::in_memory();
        disk.write("src/edge.rs", text);
        let workspace = Arc::new(workspace);
        let documents = Documents::in_memory(Arc::clone(&workspace));
        let whole_file = held_at(&workspace, "src/edge.rs", 0);
        let request = WholeLinesRequest {
            file: file("src/edge.rs"),
            node: whole_file.clone(),
        };
        let measured = whole_lines(&workspace, &request).unwrap();
        open_document(&documents, &name("main")).unwrap();

        let added = add(&documents, "main", "src/edge.rs", whole_file, Place::Top).unwrap();

        let read = document_text(&documents, &name("main")).unwrap();
        assert_eq!(added.lines, measured.lines, "for {text:?}");
        assert_eq!(read.blocks[0].lines, measured.lines, "for {text:?}");
    }
}

#[test]
fn a_node_that_changed_since_it_was_read_is_refused_and_adds_nothing() {
    let (documents, workspace, _) = documents_over_version_a();
    open_document(&documents, &name("main")).unwrap();
    let now = held_at(&workspace, A_PATH, NOW);
    replace(&workspace, A_PATH, now.clone(), NOW_COMMENTED);

    let refused = add(&documents, "main", A_PATH, now, Place::Bottom);

    assert!(matches!(
        refused,
        Err(DocumentsRefusal::Workspace(Refusal::NodeChanged { .. }))
    ));
    let read = document_text(&documents, &name("main")).unwrap();
    assert!(read.blocks.is_empty());
}

#[test]
fn a_node_that_shares_its_line_is_refused_and_adds_nothing() {
    let (documents, workspace, _) = documents_over_version_a();
    open_document(&documents, &name("main")).unwrap();
    let request = NodesRequest {
        file: file(A_PATH),
        kind: Some("identifier".to_string()),
        lines: Some((35, 35)),
    };
    let name_of_now = held(nodes(&workspace, &request).unwrap().remove(0).id);

    let refused = add(&documents, "main", A_PATH, name_of_now, Place::Bottom);

    assert!(matches!(
        refused,
        Err(DocumentsRefusal::Workspace(Refusal::SharesALine { .. }))
    ));
    let read = document_text(&documents, &name("main")).unwrap();
    assert!(read.blocks.is_empty());
}

#[test]
fn a_block_added_to_a_document_never_opened_is_refused() {
    let (documents, workspace, _) = documents_over_version_a();
    let now = held_at(&workspace, A_PATH, NOW);

    let refused = add(&documents, "notes", A_PATH, now, Place::Bottom);

    assert_eq!(
        refused.unwrap_err(),
        DocumentsRefusal::NoSuchDocument {
            name: name("notes")
        }
    );
}

#[test]
fn main_is_held_from_the_start_with_no_blocks() {
    let (documents, _, _) = documents_over_version_a();

    let read = document_text(&documents, &name("main")).unwrap();

    assert_eq!(read.name, name("main"));
    assert!(read.blocks.is_empty());
}

#[test]
fn opening_a_document_again_keeps_its_blocks() {
    let (documents, workspace, _) = documents_over_version_a();
    opened_with(&documents, &workspace, "main", NOW);

    let opened = open_document(&documents, &name("main")).unwrap();

    assert_eq!(numbers(&opened), vec![1]);
}

#[test]
fn two_threads_adding_50_blocks_each_number_them_1_to_100() {
    let (workspace, disk) = Workspace::in_memory();
    let paths: Vec<String> = (0..100).map(|n| format!("src/file_{n}.rs")).collect();
    for path in &paths {
        disk.write(path, "fn a() {}\n");
    }
    let workspace = Arc::new(workspace);
    let documents = Arc::new(Documents::in_memory(Arc::clone(&workspace)));
    open_document(&documents, &name("main")).unwrap();

    let threads: Vec<_> = paths
        .chunks(50)
        .map(|half| {
            let documents = Arc::clone(&documents);
            let workspace = Arc::clone(&workspace);
            let half = half.to_vec();
            thread::spawn(move || {
                for path in &half {
                    let node = held_at(&workspace, path, 0);
                    add(&documents, "main", path, node, Place::Bottom).unwrap();
                }
            })
        })
        .collect();
    for thread in threads {
        thread.join().unwrap();
    }

    let read = document_text(&documents, &name("main")).unwrap();
    let mut numbers = numbers(&read);
    numbers.sort_unstable();
    assert_eq!(numbers, (1..=100).collect::<Vec<u64>>());
}

#[test]
fn each_refusal_has_its_text() {
    let refusals = [
        DocumentsRefusal::BadName {
            name: "Main!".to_string(),
        },
        DocumentsRefusal::NoSuchDocument {
            name: name("other"),
        },
        DocumentsRefusal::BlockOverlaps {
            block: BlockNumber(1),
            kind: "file".to_string(),
            first_line: "//! A clock.".to_string(),
        },
        DocumentsRefusal::NoSuchBlock {
            block: BlockNumber(2),
        },
        DocumentsRefusal::Workspace(Refusal::NoSuchFile {
            file: file("src/nothing.rs"),
        }),
    ];

    let texts: Vec<String> = refusals.iter().map(DocumentsRefusal::text).collect();

    assert!(texts[0].contains("Main!"));
    assert!(texts[1].contains("other"));
    assert!(texts[2].contains("block 1"));
    assert!(texts[3].contains("block 2"));
    assert_eq!(texts[4], "no such file: src/nothing.rs.");
}

// Removing a block, and the nodes a person may add

/// `main` holding one block, that of `now` in version A.
struct WithNow {
    documents: Documents,
    workspace: Arc<Workspace>,
    disk: TestDisk,
    announced: Announced,
    now: BlockNow,
}

impl WithNow {
    fn new() -> WithNow {
        let (documents, workspace, disk, announced) = documents_and_announced();
        let now = opened_with(&documents, &workspace, "main", NOW);
        WithNow {
            documents,
            workspace,
            disk,
            announced,
            now,
        }
    }

    fn follow(&self) {
        told_after(&self.documents, &self.announced.take());
    }
}

/// The person types `text` at `at` in `block`, as it was read.
fn type_at(documents: &Documents, block: &BlockNow, at: usize, text: &str) {
    try_to_type(documents, &[(block, at, text)]).unwrap();
}

fn try_to_type(
    documents: &Documents,
    typed: &[(&BlockNow, usize, &str)],
) -> Result<(), DocumentsRefusal> {
    let edits = typed.iter().map(|(block, at, text)| BlockTextEdit {
        block: block.number,
        version: HexStart::parse(&block.version.to_string()).unwrap(),
        last_change: block.last_change,
        finding: block.finding,
        range: *at..*at,
        text: text.to_string(),
    });
    let request = TypeInBlocksRequest {
        document: name("main"),
        edits: edits.collect(),
        group: InGroup::New,
        author: Author::Person,
    };
    type_in_blocks(documents, &request).map(drop)
}

fn remove(documents: &Documents, block: u64) -> Result<(), DocumentsRefusal> {
    remove_block(documents, &name("main"), BlockNumber(block))
}

fn save(documents: &Documents) {
    save_document(documents, &name("main"), Author::Person).unwrap();
}

fn blocks_of_main(documents: &Documents) -> Vec<BlockNow> {
    document_text(documents, &name("main")).unwrap().blocks
}

fn unsaved_edits(path: &str) -> Result<(), DocumentsRefusal> {
    Err(DocumentsRefusal::UnsavedEdits { file: file(path) })
}

#[test]
fn the_last_block_of_a_file_with_unsaved_edits_stays() {
    let typed = WithNow::new();
    type_at(&typed.documents, &typed.now, 51, "(");

    let changed_by_an_agent = WithNow::new();
    let at = held_at(&changed_by_an_agent.workspace, A_PATH, AT);
    replace(&changed_by_an_agent.workspace, A_PATH, at, AT_RENAMED);

    let lost_by_an_agent = WithNow::new();
    an_agent_takes_now_out(&lost_by_an_agent);

    for core in [typed, changed_by_an_agent, lost_by_an_agent] {
        assert_eq!(remove(&core.documents, 1), unsaved_edits(A_PATH));
        assert_eq!(blocks_of_main(&core.documents).len(), 1);
        save(&core.documents);
        assert_eq!(remove(&core.documents, 1), Ok(()));
        assert!(blocks_of_main(&core.documents).is_empty());
    }
}

/// An agent puts another item in place of the `impl` around `now`, and does not save: the block is lost.
fn an_agent_takes_now_out(core: &WithNow) {
    let nodes = nodes_to_add(&core.documents, &name("main"), &file(A_PATH)).unwrap();
    let around_now = nodes
        .iter()
        .find(|it| it.node.first_line == "impl Clock for FixedClock {")
        .unwrap();
    let node = held(around_now.node.id);
    let request = ReplaceNodeRequest {
        file: file(A_PATH),
        node,
        text: "struct Other;".to_string(),
        author: Author::Session(SessionNumber::FIRST),
    };
    replace_node(&core.workspace, &request).unwrap();
    core.follow();
    assert_eq!(blocks_of_main(&core.documents)[0].state, BlockState::Lost);
}

#[test]
fn the_last_block_of_a_file_gone_under_unsaved_edits_stays() {
    let core = WithNow::new();
    type_at(&core.documents, &core.now, 51, "(");
    core.disk.delete(A_PATH);
    look(&core.workspace, &core.disk);
    core.follow();

    let refused = remove(&core.documents, 1);
    let request = DiscardEditsRequest {
        file: file(A_PATH),
        author: Author::Person,
    };
    // A discard of a file that is gone closes it, and says that there is no such file.
    discard_edits(&core.workspace, &request).unwrap_err();
    core.follow();

    assert_eq!(refused, unsaved_edits(A_PATH));
    assert_eq!(remove(&core.documents, 1), Ok(()));
}

#[test]
fn a_block_removed_is_told_with_the_order_that_is_left() {
    let core = WithNow::new();
    let at = held_at(&core.workspace, A_PATH, AT);
    add(&core.documents, "main", A_PATH, at, Place::Top).unwrap();
    told(&core.documents);

    remove(&core.documents, 2).unwrap();

    assert_eq!(
        told(&core.documents),
        [DocumentEvent::BlocksChanged {
            document: name("main"),
            list: ListNumber(3),
            order: vec![BlockNumber(1)],
            blocks: Vec::new(),
        }]
    );
}

// The number of the list

/// The number of the list that `document` is read with, by the query and by the command.
fn list_of(documents: &Documents, document: &str) -> u64 {
    let read = document_text(documents, &name(document)).unwrap();
    let opened = open_document(documents, &name(document)).unwrap();
    assert_eq!(opened.list, read.list);
    read.list.0
}

/// The number that each of `events` that tells of a list has, with its document.
fn lists_in(events: &[DocumentEvent]) -> Vec<(&str, u64)> {
    let told = events.iter().filter_map(|event| match event {
        DocumentEvent::BlockLost { document, list, .. }
        | DocumentEvent::BlocksChanged { document, list, .. } => Some((document.as_str(), list.0)),
        DocumentEvent::BlockChanged { .. } | DocumentEvent::FileSaved { .. } => None,
    });
    told.collect()
}

#[test]
fn the_list_counts_each_time_it_is_told_of() {
    let (documents, workspace, _) = documents_over_version_a();
    assert_eq!(list_of(&documents, "main"), 0);

    let now = opened_with(&documents, &workspace, "main", NOW);
    assert_eq!(lists_in(&told(&documents)), [("main", 1)]);
    assert_eq!(list_of(&documents, "main"), 1);

    type_at(&documents, &now, 51, "(");
    save(&documents);
    assert_eq!(
        list_of(&documents, "main"),
        1,
        "a key does not change the list"
    );

    remove(&documents, 1).unwrap();
    assert_eq!(lists_in(&told(&documents)), [("main", 2)]);
    assert_eq!(list_of(&documents, "main"), 2);
}

#[test]
fn two_blocks_lost_with_their_file_have_two_numbers() {
    let core = WithNow::new();
    opened_with(&core.documents, &core.workspace, "main", AT);
    let when_added = told(&core.documents);

    core.disk.delete(A_PATH);
    look(&core.workspace, &core.disk);
    let when_gone = told_after(&core.documents, &core.announced.take());

    assert_eq!(lists_in(&when_added), [("main", 1), ("main", 2)]);
    let lost = |block: u64, list: u64| DocumentEvent::BlockLost {
        document: name("main"),
        block,
        list: ListNumber(list),
    };
    assert_eq!(when_gone, [lost(1, 3), lost(2, 4)]);
    assert_eq!(list_of(&core.documents, "main"), 4);
}

/// Whoever reads the document before it is told of has the list already, and sees so by its number.
#[test]
fn a_reading_has_the_number_of_what_was_told_last() {
    let (documents, workspace, _) = documents_over_version_a();
    opened_with(&documents, &workspace, "main", NOW);

    let read_before = list_of(&documents, "main");
    let told_later = told(&documents);

    assert_eq!(read_before, 1);
    assert_eq!(lists_in(&told_later), [("main", 1)]);
}

#[test]
fn two_documents_count_apart() {
    let (documents, workspace, _) = documents_over_version_a();
    opened_with(&documents, &workspace, "main", NOW);
    opened_with(&documents, &workspace, "notes", NOW);
    opened_with(&documents, &workspace, "main", AT);

    let told = told(&documents);

    assert_eq!(lists_in(&told), [("main", 1), ("notes", 1), ("main", 2)]);
    assert_eq!(list_of(&documents, "main"), 2);
    assert_eq!(list_of(&documents, "notes"), 1);
}

/// The next core finds the block of `now` again as it starts, which is told to nobody and so not counted.
#[test]
fn a_core_started_again_counts_from_0() {
    let store = TestStore::default();
    let started = || {
        let (workspace, disk, _announced) = Workspace::in_memory_announcing();
        disk.write(A_PATH, VERSION_A);
        let workspace = Arc::new(workspace);
        let documents = Documents::in_memory_with(Arc::clone(&workspace), &store);
        restore_documents(&documents).unwrap();
        (documents, workspace)
    };
    let (first, workspace) = started();
    opened_with(&first, &workspace, "main", NOW);
    assert_eq!(list_of(&first, "main"), 1);

    let (second, workspace) = started();
    let blocks = blocks_of_main(&second);
    let when_started = list_of(&second, "main");
    opened_with(&second, &workspace, "main", AT);

    assert_eq!(blocks[0].state, BlockState::Shown);
    assert_eq!(when_started, 0);
    assert_eq!(lists_in(&told(&second)), [("main", 1)]);
}

#[test]
fn one_of_two_blocks_goes_with_edits_unsaved() {
    let core = WithNow::new();
    let at = held_at(&core.workspace, A_PATH, AT);
    let at = add(&core.documents, "main", A_PATH, at, Place::Top).unwrap();
    type_at(&core.documents, &at, 0, "(");

    assert_eq!(remove(&core.documents, 1), Ok(()));

    let blocks = blocks_of_main(&core.documents);
    assert_eq!(blocks[0].text, format!("({}", at.text));
    assert_eq!(remove(&core.documents, 2), unsaved_edits(A_PATH));
}

/// `now` as block 1, `at` as block 2 and `notes.txt` as block 3. Group 1 typed in `notes.txt`, group 2 in `at`, and
/// group 3 in both `now` and `notes.txt`.
fn with_a_group_in_notes_and_two_in_version_a() -> WithNow {
    let core = WithNow::new();
    core.disk.write("notes.txt", "one\n");
    let at = held_at(&core.workspace, A_PATH, AT);
    let at = add(&core.documents, "main", A_PATH, at, Place::Top).unwrap();
    let whole = held_at(&core.workspace, "notes.txt", 0);
    let notes = add(&core.documents, "main", "notes.txt", whole, Place::Bottom).unwrap();
    type_at(&core.documents, &notes, 0, "1");
    type_at(&core.documents, &at, 0, "2");
    try_to_type(&core.documents, &[(&core.now, 51, "3"), (&notes, 3, "3")]).unwrap();
    core
}

/// Else an undo would change text that nobody sees, also while another block of the file is there.
#[test]
fn a_block_removed_is_shown_again_before_what_was_typed_is_undone() {
    let core = with_a_group_in_notes_and_two_in_version_a();
    let undo_one = || undo(&core.documents, &name("main"), Author::Person).unwrap();

    remove(&core.documents, 1).unwrap();
    let first = undo_one();
    let then = [undo_one(), undo_one(), undo_one()].map(|undone| undone.group);

    assert_eq!(
        (first.group, first.shown),
        (GroupNumber(4), vec![BlockNumber(1)])
    );
    assert_eq!(then, [3, 2, 1].map(GroupNumber));
    let texts = blocks_of_main(&core.documents);
    assert_eq!(texts[1].text, core.now.text);
    assert_eq!(texts[2].text, "one\n");
}

#[test]
fn a_block_removed_takes_the_redo_of_every_file() {
    let core = with_a_group_in_notes_and_two_in_version_a();
    for _ in 0..3 {
        undo(&core.documents, &name("main"), Author::Person).unwrap();
    }

    remove(&core.documents, 1).unwrap();
    let redone = redo(&core.documents, &name("main"), Author::Person);

    assert_eq!(redone, Err(DocumentsRefusal::NothingToRedo));
    assert_eq!(blocks_of_main(&core.documents)[1].text, "one\n");
}

#[test]
fn a_lost_block_goes() {
    let core = WithNow::new();
    core.disk.delete(A_PATH);
    look(&core.workspace, &core.disk);
    core.follow();
    assert_eq!(blocks_of_main(&core.documents)[0].state, BlockState::Lost);

    assert_eq!(remove(&core.documents, 1), Ok(()));
}

#[test]
fn a_block_that_is_not_there_is_not_removed() {
    let core = WithNow::new();

    assert_eq!(
        remove(&core.documents, 2),
        Err(DocumentsRefusal::NoSuchBlock {
            block: BlockNumber(2)
        })
    );
}

#[test]
fn an_undo_after_the_last_block_went_shows_it_again() {
    let core = WithNow::new();
    type_at(&core.documents, &core.now, 58, "\n");
    save(&core.documents);
    remove(&core.documents, 1).unwrap();

    undo(&core.documents, &name("main"), Author::Person).unwrap();
    let with_what_was_typed = blocks_of_main(&core.documents);
    undo(&core.documents, &name("main"), Author::Person).unwrap();

    assert_eq!(with_what_was_typed[0].text, format!("{}\n", core.now.text));
    assert_eq!(blocks_of_main(&core.documents)[0].text, core.now.text);
}

/// Half a group taken back is not one undo, so a group goes whole.
#[test]
fn a_group_that_typed_in_two_files_is_undone_in_both_once_the_removed_block_is_back() {
    let core = WithNow::new();
    core.disk.write("notes.txt", "one\n");
    let whole = held_at(&core.workspace, "notes.txt", 0);
    let notes = add(&core.documents, "main", "notes.txt", whole, Place::Bottom).unwrap();
    try_to_type(&core.documents, &[(&core.now, 58, "\n"), (&notes, 0, "x")]).unwrap();
    save(&core.documents);
    remove(&core.documents, 1).unwrap();

    undo(&core.documents, &name("main"), Author::Person).unwrap();
    assert_eq!(blocks_of_main(&core.documents)[1].text, "xone\n");
    undo(&core.documents, &name("main"), Author::Person).unwrap();

    let texts: Vec<String> = blocks_of_main(&core.documents)
        .into_iter()
        .map(|block| block.text)
        .collect();
    assert_eq!(texts, [core.now.text, "one\n".to_string()]);
}

#[test]
fn a_removed_number_is_not_used_again_and_a_key_that_names_it_is_refused() {
    let core = WithNow::new();
    remove(&core.documents, 1).unwrap();
    let now = held_at(&core.workspace, A_PATH, NOW);

    let again = add(&core.documents, "main", A_PATH, now, Place::Bottom).unwrap();
    let late = try_to_type(&core.documents, &[(&core.now, 0, "x")]);

    assert_eq!(again.number, BlockNumber(2));
    assert_eq!(
        late,
        Err(DocumentsRefusal::NoSuchBlock {
            block: BlockNumber(1)
        })
    );
}

#[test]
fn the_refusal_of_unsaved_edits_names_the_file() {
    let refusal = DocumentsRefusal::UnsavedEdits { file: file(A_PATH) };

    assert_eq!(
        refusal.text(),
        format!("{A_PATH} has unsaved edits, and this is its last block: save it first.")
    );
}

/// The block that the node with this first line is in or around.
fn marked(nodes: &[NodeToAdd], first_line: &str) -> Option<u64> {
    let node = nodes.iter().find(|it| it.node.first_line == first_line);
    node.unwrap().in_block.map(|block| block.0)
}

#[test]
fn nodes_to_add_marks_what_a_block_holds() {
    let core = WithNow::new();

    let nodes = nodes_to_add(&core.documents, &name("main"), &file(A_PATH)).unwrap();

    assert_eq!(nodes[0].node.kind, "file");
    assert_eq!(nodes[0].node.lines, (1, 38));
    assert_eq!(nodes[0].in_block, Some(BlockNumber(1)));
    assert_eq!(marked(&nodes, "impl Clock for FixedClock {"), Some(1));
    assert_eq!(marked(&nodes, "fn now(&self) -> SystemTime {"), Some(1));
    assert_eq!(
        marked(&nodes, "pub fn at(time: SystemTime) -> Self {"),
        None
    );
}

/// The block is still where it was before the change, which nobody followed yet.
#[test]
fn nodes_to_add_marks_after_a_change_that_is_not_followed_yet() {
    let core = WithNow::new();
    let whole_of_at = held_at(&core.workspace, A_PATH, AT);
    let longer = "pub fn at(time: SystemTime) -> Self {\n        // A longer body.\n        Self { time }\n    }";
    replace(&core.workspace, A_PATH, whole_of_at, longer);

    let nodes = nodes_to_add(&core.documents, &name("main"), &file(A_PATH)).unwrap();

    assert_eq!(marked(&nodes, "fn now(&self) -> SystemTime {"), Some(1));
    assert_eq!(
        marked(&nodes, "pub fn at(time: SystemTime) -> Self {"),
        None
    );
}

#[test]
fn a_file_with_no_block_has_no_node_marked() {
    let core = WithNow::new();

    let nodes = nodes_to_add(&core.documents, &name("main"), &file(SYSTEM_CLOCK_PATH)).unwrap();

    assert!(nodes.iter().all(|node| node.in_block.is_none()));
}

/// The block is lost and its file was renamed away. The old path stays held, so catching the blocks up,
/// under the documents' lock, reads nothing: only the listing of the nodes reads the file now there.
#[test]
fn a_lost_block_of_a_file_renamed_away_has_nodes_to_add_read_the_disk_once() {
    let core = WithNow::new();
    let request = RenameFileRequest {
        file: file(A_PATH),
        to: file("src/moved.rs"),
        author: Author::Session(SessionNumber::FIRST),
    };
    rename_file(&core.workspace, &request).unwrap();
    core.follow();
    assert_eq!(blocks_of_main(&core.documents)[0].state, BlockState::Lost);
    core.disk.write(A_PATH, VERSION_A);
    let reads_before = core.disk.reads_of(A_PATH);

    // Refused until a look takes the new file in, as its change has no number yet. The reads count.
    let _ = nodes_to_add(&core.documents, &name("main"), &file(A_PATH));

    assert_eq!(core.disk.reads_of(A_PATH), reads_before + 1);
}

#[test]
fn a_broken_file_can_be_added_whole() {
    let (documents, workspace, disk) = documents_over_version_a();
    disk.write("src/broken.rs", "fn a( {\n");

    let nodes = nodes_to_add(&documents, &name("main"), &file("src/broken.rs")).unwrap();
    let node = held(nodes[0].node.id);
    let added = add(&documents, "main", "src/broken.rs", node, Place::Top);

    assert_eq!(nodes.len(), 1);
    assert_eq!(nodes[0].node.kind, "file");
    assert_eq!(added.unwrap().text, "fn a( {\n");
    assert!(workspace_has_nothing_unsaved(&workspace));
}

fn workspace_has_nothing_unsaved(workspace: &Workspace) -> bool {
    unsaved_files(workspace).unwrap().is_empty()
}

#[test]
fn nodes_to_add_needs_a_document_and_a_file() {
    let (documents, _, _) = documents_over_version_a();

    let no_document = nodes_to_add(&documents, &name("other"), &file(A_PATH));
    let no_file = nodes_to_add(&documents, &name("main"), &file("src/nothing.rs"));

    assert_eq!(
        no_document,
        Err(DocumentsRefusal::NoSuchDocument {
            name: name("other")
        })
    );
    assert_eq!(
        no_file,
        Err(DocumentsRefusal::Workspace(Refusal::NoSuchFile {
            file: file("src/nothing.rs")
        }))
    );
}
