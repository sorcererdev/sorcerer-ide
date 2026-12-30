//! `type_in_blocks`, `undo`, `redo` and `save_document` (§5.4 of the window design): what a window
//! calls for every key, every undo and every save.

mod support;

use std::collections::BTreeSet;
use std::ops::Range;
use std::sync::{Arc, LazyLock};

use proptest::prelude::*;
use proptest::sample::{Index, select};
use proptest::test_runner::{Config, RngSeed};
use sorcerer_ide::documents::commands::add_block::{AddBlockRequest, add_block};
use sorcerer_ide::documents::commands::open_document::open_document;
use sorcerer_ide::documents::commands::redo::redo;
use sorcerer_ide::documents::commands::save_document::{SavedFile, save_document};
use sorcerer_ide::documents::commands::type_in_blocks::{
    TypeInBlocksRequest, Typed, type_in_blocks,
};
use sorcerer_ide::documents::commands::undo::{Undone, undo};
use sorcerer_ide::documents::main::Documents;
use sorcerer_ide::documents::queries::document_text::document_text;
use sorcerer_ide::documents::{
    BlockChange, BlockEdit, BlockNow, BlockNumber, BlockState, BlockTextEdit, DocumentEvent,
    DocumentName, DocumentsRefusal, FindingNumber, GroupNumber, InGroup, Place,
};
use sorcerer_ide::kernel::edit::Edit;
use sorcerer_ide::kernel::hash::Version;
use sorcerer_ide::kernel::hex_start::HexStart;
use sorcerer_ide::workspace::commands::close_workspace::{
    CloseWorkspaceRequest, Unsaved, close_workspace,
};
use sorcerer_ide::workspace::commands::create_file::{CreateFileRequest, create_file};
use sorcerer_ide::workspace::commands::delete_file::{DeleteFileRequest, delete_file};
use sorcerer_ide::workspace::commands::edit_text::{EditTextRequest, edit_text};
use sorcerer_ide::workspace::commands::rename_file::{RenameFileRequest, rename_file};
use sorcerer_ide::workspace::commands::replace_node::{ReplaceNodeRequest, replace_node};
use sorcerer_ide::workspace::commands::settle::settle;
use sorcerer_ide::workspace::commands::take_back::{TakeBackRequest, TypedEdit, take_back};
use sorcerer_ide::workspace::commands::take_in_from_disk::{MoreWaits, take_in_from_disk};
use sorcerer_ide::workspace::main::{Announced, TestDisk, Workspace};
use sorcerer_ide::workspace::queries::changes_after::{ChangesAfterRequest, changes_after};
use sorcerer_ide::workspace::queries::file_text::file_text;
use sorcerer_ide::workspace::{
    Author, ChangeMade, ChangeNumber, FilePath, FileText, HeldNode, LastChange, Refusal,
    SessionNumber, TextEdit, TimeOfTheVersion,
};
use support::lines_of_nodes::{NodesRequest, nodes};
use support::{
    A_PATH, AT_RENAMED, VERSION_A, VERSION_D, after_edits, held, one_above_the_other, places_of,
    told_after,
};

/// Nodes of version A, by their position.
const WHOLE_FILE: u32 = 0;
const AT: u32 = 88;
const NOW: u32 = 106;

/// The bytes of `now`'s lines in version A.
const LINES_OF_NOW: Range<usize> = 986..1044;

/// `now` as it is in version A, and as an agent rewrites it.
const NOW_AS_IT_WAS: &str = "fn now(&self) -> SystemTime {\n        self.time\n    }";
const NOW_REWRITTEN: &str = "fn now(&self) -> SystemTime {\n        SystemTime::now()\n    }";

/// The versions of the design's example.
const A: &str = "5613ed51";
const B: &str = "769010e9";
const C: &str = "f7dc094e";

/// A second file, of a kind with no grammar, and its text.
const NOTES: &str = "notes.txt";
const NOTES_TEXT: &str = "one\ntwo\n";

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

    /// Version A, and `notes.txt` beside it.
    fn over_version_a() -> Core {
        let core = Core::over(A_PATH, VERSION_A);
        core.disk.write(NOTES, NOTES_TEXT);
        core
    }

    /// Adds the node at `position` of the file to `main`, at the bottom.
    fn add(&self, path: &str, position: u32) -> BlockNow {
        self.add_to("main", path, position)
    }

    fn add_to(&self, document: &str, path: &str, position: u32) -> BlockNow {
        open_document(&self.documents, &name(document)).unwrap();
        let request = AddBlockRequest {
            document: name(document),
            file: file(path),
            node: Some(self.held_at(path, position)),
            at: None,
            place: Place::Bottom,
        };
        add_block(&self.documents, &request).unwrap().block
    }

    /// Adds the first function of the file whose first line is `first_line` to `main`.
    fn add_function(&self, path: &str, first_line: &str) -> BlockNow {
        let request = NodesRequest {
            file: file(path),
            kind: Some("function_item".to_string()),
            lines: None,
        };
        let functions = nodes(&self.workspace, &request).unwrap();
        let found = functions.iter().find(|node| node.first_line == first_line);
        self.add(path, found.unwrap().id.position)
    }

    /// The blocks of `main` as they are now.
    fn blocks(&self) -> Vec<BlockNow> {
        document_text(&self.documents, &name("main"))
            .unwrap()
            .blocks
    }

    /// The texts of the blocks of `main`, top first.
    fn block_texts(&self) -> Vec<String> {
        self.blocks().into_iter().map(|block| block.text).collect()
    }

    fn type_in(
        &self,
        edits: Vec<BlockTextEdit>,
        group: InGroup,
    ) -> Result<Typed, DocumentsRefusal> {
        let request = TypeInBlocksRequest {
            document: name("main"),
            edits,
            group,
            author: PERSON,
        };
        type_in_blocks(&self.documents, &request)
    }

    /// Types one edit in a group of its own.
    fn type_one(&self, edit: BlockTextEdit) -> Typed {
        self.type_in(vec![edit], InGroup::New).unwrap()
    }

    fn undo(&self) -> Result<Undone, DocumentsRefusal> {
        undo(&self.documents, &name("main"), PERSON)
    }

    fn redo(&self) -> Result<Undone, DocumentsRefusal> {
        redo(&self.documents, &name("main"), PERSON)
    }

    fn save(&self) -> Vec<SavedFile> {
        save_document(&self.documents, &name("main"), PERSON).unwrap()
    }

    /// Follows all that was announced since the last time.
    fn follow(&self) -> Vec<DocumentEvent> {
        told_after(&self.documents, &self.announced.take())
    }

    /// Follows what was announced, and gives the changes told of the blocks of `main`.
    fn follow_in_main(&self) -> Vec<BlockChange> {
        let told = self.follow().into_iter().filter_map(|event| match event {
            DocumentEvent::BlockChanged { document, change } if document == name("main") => {
                Some(change)
            }
            _ => None,
        });
        told.collect()
    }

    fn held_at(&self, path: &str, position: u32) -> HeldNode {
        let request = NodesRequest {
            file: file(path),
            kind: None,
            lines: None,
        };
        held(nodes(&self.workspace, &request).unwrap()[position as usize].id)
    }

    /// An agent renames the parameter of `at`.
    fn agent_renames_at(&self) {
        let request = ReplaceNodeRequest {
            file: file(A_PATH),
            node: self.held_at(A_PATH, AT),
            text: AT_RENAMED.to_string(),
            author: AGENT,
        };
        replace_node(&self.workspace, &request).unwrap();
    }

    /// The agent puts texts in place of ranges of the file as it is now, in one change.
    fn agent_types(&self, path: &str, edits: &[(Range<usize>, &str)]) {
        self.types_as(AGENT, path, edits);
    }

    /// The same by any author. Gives the number of the change.
    fn types_as(&self, author: Author, path: &str, edits: &[(Range<usize>, &str)]) -> ChangeNumber {
        let version = version_named(self.now(path).version);
        let edits = edits.iter().map(|(range, text)| TextEdit {
            file: file(path),
            version: version.clone(),
            range: range.clone(),
            time: TimeOfTheVersion::Latest,
            text: text.to_string(),
        });
        let request = EditTextRequest {
            edits: edits.collect(),
            author,
        };
        edit_text(&self.workspace, &request).unwrap().files[0].number
    }

    /// The agent takes the change `number` of its own back.
    fn agent_takes_back(&self, path: &str, number: ChangeNumber) {
        let request = TakeBackRequest {
            edits: vec![TypedEdit {
                file: file(path),
                number,
            }],
            author: AGENT,
        };
        take_back(&self.workspace, &request).unwrap();
    }

    /// An agent puts `text` in place of the whole of `now`.
    fn agent_rewrites_now(&self, text: &str) {
        let request = NodesRequest {
            file: file(A_PATH),
            kind: Some("function_item".to_string()),
            lines: None,
        };
        let functions = nodes(&self.workspace, &request).unwrap();
        let now = functions
            .into_iter()
            .find(|node| node.first_line.starts_with("fn now("));
        let request = ReplaceNodeRequest {
            file: file(A_PATH),
            node: held(now.unwrap().id),
            text: text.to_string(),
            author: AGENT,
        };
        replace_node(&self.workspace, &request).unwrap();
    }

    /// Version A deleted by an agent, and another file with `text` renamed to its path, of which the
    /// workspace knows no edit. The documents have followed neither.
    fn another_file_takes_its_place(&self, text: &str) {
        delete_version_a(self);
        self.make("src/another.rs", text);
        rename(self, "src/another.rs", A_PATH);
    }

    /// An agent makes a file at `path`.
    fn make(&self, path: &str, text: &str) {
        let request = CreateFileRequest {
            file: file(path),
            text: text.to_string(),
            author: AGENT,
        };
        create_file(&self.workspace, &request).unwrap();
    }

    fn now(&self, path: &str) -> FileText {
        file_text(&self.workspace, &file(path)).unwrap()
    }

    /// The whole text of a file as the workspace holds it.
    fn text(&self, path: &str) -> String {
        self.now(path).text
    }

    /// Settles version A's file, and follows that: its blocks are found again when it parses.
    fn settle(&self) -> Vec<DocumentEvent> {
        settle(&self.workspace, &file(A_PATH)).unwrap();
        self.follow()
    }

    /// Saves, and then another program puts `text` in version A's file. The documents follow that.
    fn checkout(&self, text: &str) {
        self.save();
        self.disk.write(A_PATH, text);
        self.disk.tell_something_changed();
        taken_in_and_followed(self);
    }

    /// The numbers of the blocks of `main`, top first.
    fn order(&self) -> Vec<u64> {
        self.blocks().iter().map(|block| block.number.0).collect()
    }
}

fn name(name: &str) -> DocumentName {
    DocumentName::new(name).unwrap()
}

fn file(path: &str) -> FilePath {
    FilePath::new(path).unwrap()
}

fn version_named(version: Version) -> HexStart {
    HexStart::parse(&version.to_string()).unwrap()
}

/// The edit that puts `text` in place of `range` of `block`, measured in the version that starts
/// with `version`, from before the file's first change.
fn edit(block: BlockNumber, version: &str, range: Range<usize>, text: &str) -> BlockTextEdit {
    BlockTextEdit {
        block,
        version: HexStart::parse(version).unwrap(),
        range,
        last_change: LastChange::NoneYet,
        finding: FindingNumber(0),
        text: text.to_string(),
    }
}

/// The edit measured in the text that `block` was given with.
fn edit_of(block: &BlockNow, range: Range<usize>, text: &str) -> BlockTextEdit {
    BlockTextEdit {
        last_change: block.last_change,
        finding: block.finding,
        ..edit(block.number, &block.version.to_string(), range, text)
    }
}

/// `edit`, measured in a text that holds the file's first `count` changes.
fn after_change(count: u64, edit: BlockTextEdit) -> BlockTextEdit {
    BlockTextEdit {
        last_change: LastChange::of_number_or_zero(count),
        ..edit
    }
}

fn text_changed(path: &str) -> DocumentsRefusal {
    DocumentsRefusal::Workspace(Refusal::TextChanged { file: file(path) })
}

fn not_kept(path: &str) -> DocumentsRefusal {
    DocumentsRefusal::Workspace(Refusal::EditNotKept { file: file(path) })
}

fn changed_since(path: &str, author: Author) -> DocumentsRefusal {
    DocumentsRefusal::Workspace(Refusal::ChangedSince {
        file: file(path),
        author,
    })
}

fn version_a_with_now_rewritten() -> String {
    VERSION_A.replace(NOW_AS_IT_WAS, NOW_REWRITTEN)
}

/// The edits told of `block`, one after another.
fn edits_of(changes: &[BlockChange], block: BlockNumber) -> Vec<BlockEdit> {
    let of_the_block = changes.iter().filter(|change| change.block == block);
    of_the_block
        .flat_map(|change| change.edits.clone())
        .collect()
}

// Groups

#[test]
fn two_keys_are_one_group() {
    let core = Core::over_version_a();
    let block = core.add(A_PATH, WHOLE_FILE).number;

    let first = core.type_one(edit(block, A, 1037..1037, "("));
    let second = core.type_in(
        vec![after_change(1, edit(block, B, 1038..1038, ")"))],
        InGroup::Numbered(first.group),
    );
    let after_both = core.blocks().remove(0);
    let undone = core.undo().unwrap();
    let after_the_undo = core.blocks().remove(0);
    let redone = core.redo().unwrap();

    assert_eq!(first.group, GroupNumber(1));
    assert_eq!(second.unwrap().group, GroupNumber(1));
    assert!(after_both.version.to_string().starts_with(C));
    assert_eq!(
        (undone.group, undone.changes.len()),
        (GroupNumber(1), 2),
        "{undone:?}"
    );
    assert_eq!(after_the_undo.text, VERSION_A);
    assert!(!after_the_undo.unsaved);
    assert_eq!(
        after_edits(&after_both.text, &edits_of(&undone.changes, block)),
        VERSION_A
    );
    assert_eq!(redone.group, GroupNumber(1));
    // The block is as it was, by two changes more for the undo and two for the redo.
    let after_the_redo = core.blocks().remove(0);
    assert_eq!(after_both.last_change.number_or_zero(), 2);
    assert_eq!(after_the_redo.last_change.number_or_zero(), 6);
    let but_for_the_number = BlockNow {
        last_change: after_both.last_change,
        ..after_the_redo
    };
    assert_eq!(but_for_the_number, after_both);
}

#[test]
fn undo_with_nothing_typed() {
    let core = Core::over_version_a();
    let block = core.add(A_PATH, WHOLE_FILE).number;

    assert_eq!(core.undo(), Err(DocumentsRefusal::NothingToUndo));
    assert_eq!(core.redo(), Err(DocumentsRefusal::NothingToRedo));

    // A new edit forgets what was undone.
    core.type_one(edit(block, A, 1037..1037, "("));
    core.undo().unwrap();
    core.type_one(edit(block, A, 0..0, "\n"));
    assert_eq!(core.redo(), Err(DocumentsRefusal::NothingToRedo));
}

/// Nothing typed takes nobody's place, and is nothing to undo.
#[test]
fn a_request_with_no_edits_leaves_the_groups_alone() {
    let core = Core::over_version_a();
    let block = core.add(A_PATH, WHOLE_FILE).number;
    let first = core.type_one(edit(block, A, 1037..1037, "("));
    let second = core.type_one(after_change(1, edit(block, B, 1038..1038, ")")));
    core.undo().unwrap();

    let nothing = core.type_in(Vec::new(), InGroup::New).unwrap();
    let nothing_more = core.type_in(Vec::new(), InGroup::Numbered(first.group));

    assert_eq!((nothing.made, nothing.changes), (Vec::new(), Vec::new()));
    assert_eq!(nothing_more.unwrap().group, first.group);
    assert_eq!(core.redo().unwrap().group, second.group);
    assert_eq!(core.undo().unwrap().group, second.group);
    assert_eq!(core.undo().unwrap().group, first.group);
    assert_eq!(core.text(A_PATH), VERSION_A);
}

#[test]
fn an_older_group_is_closed() {
    let core = Core::over_version_a();
    let block = core.add(A_PATH, WHOLE_FILE);
    let one = core.type_one(edit_of(&block, 0..0, "1")).group;
    let two = core.type_one(edit_of(&block, 0..0, "2")).group;

    let in_the_older = core.type_in(vec![edit_of(&block, 0..0, "x")], InGroup::Numbered(one));
    let never_made = core.type_in(
        vec![edit_of(&block, 0..0, "x")],
        InGroup::Numbered(GroupNumber(9)),
    );
    core.undo().unwrap();
    let undone = core.type_in(vec![edit_of(&block, 0..0, "x")], InGroup::Numbered(two));

    let closed = |group| Err(DocumentsRefusal::GroupClosed { group });
    assert_eq!(in_the_older, closed(one));
    assert_eq!(never_made, closed(GroupNumber(9)));
    assert_eq!(undone, closed(two));
    assert_eq!(core.text(A_PATH), format!("1{VERSION_A}"));
}

/// The numbers of groups go on, also after a group was undone and forgotten.
#[test]
fn a_group_number_is_never_used_twice() {
    let core = Core::over_version_a();
    let block = core.add(A_PATH, WHOLE_FILE);
    core.type_one(edit_of(&block, 0..0, "1"));
    core.undo().unwrap();

    let next = core.type_one(edit_of(&block, 0..0, "2"));

    assert_eq!(next.group, GroupNumber(2));
}

#[test]
fn a_document_keeps_its_newest_1024_groups() {
    let core = Core::over(NOTES, "");
    let block = core.add(NOTES, WHOLE_FILE);
    for _ in 0..1025 {
        core.type_one(edit_of(&block, 0..0, "x"));
    }

    let undone = std::iter::from_fn(|| core.undo().ok()).count();

    assert_eq!(undone, 1024);
    assert_eq!(core.text(NOTES), "x");
    assert_eq!(core.undo(), Err(DocumentsRefusal::NothingToUndo));
}

#[test]
fn two_windows_share_the_groups() {
    let core = Core::over_version_a();
    let in_one_window = core.add(A_PATH, WHOLE_FILE);
    let in_the_other = core.blocks().remove(0);

    core.type_one(edit_of(&in_one_window, 0..0, "// one\n"));
    core.type_one(edit_of(&in_the_other, 1046..1046, "// two\n"));
    let first = core.undo().unwrap();
    let after_the_first = core.text(A_PATH);
    let second = core.undo().unwrap();

    assert_eq!(
        (first.group, second.group),
        (GroupNumber(2), GroupNumber(1))
    );
    assert_eq!(after_the_first, format!("// one\n{VERSION_A}"));
    assert_eq!(core.text(A_PATH), VERSION_A);
}

// Where an edit lands

#[test]
fn an_edit_in_a_block_of_now_is_measured_from_the_blocks_start() {
    let core = Core::over_version_a();
    let now = core.add(A_PATH, NOW);

    let typed = core.type_one(edit(now.number, A, 51..51, "("));

    let mut expected = VERSION_A.to_string();
    expected.insert(1037, '(');
    assert_eq!(core.text(A_PATH), expected);
    assert_eq!(typed.changes.len(), 1);
    assert_eq!(typed.changes[0].edits[0].range, 51..51);
}

#[test]
fn text_typed_at_a_blocks_last_byte_belongs_to_it() {
    let core = Core::over_version_a();
    let now = core.add(A_PATH, NOW);

    core.type_one(edit(now.number, A, 58..58, "x"));

    assert_eq!(core.block_texts(), [format!("{}x", now.text)]);
}

#[test]
fn text_typed_at_a_blocks_first_byte_belongs_to_it() {
    let core = Core::over_version_a();
    let now = core.add(A_PATH, NOW);

    core.type_one(edit(now.number, A, 0..0, "x"));

    assert_eq!(core.block_texts(), [format!("x{}", now.text)]);
    assert_eq!(core.blocks()[0].lines, (35, 37));
}

/// `b` ends at the byte `c` starts at. A text put there is in the block it was typed in, whichever
/// block was added first and whichever edit was sent first.
#[test]
fn text_typed_where_two_blocks_touch_is_in_the_block_it_was_typed_in() {
    let core = Core::over(SMALL_PATH, SMALL_TEXT);
    let [b, c] = two_touching_blocks(&core, true);
    let end_of_b = b.text.len();

    core.type_in(
        vec![
            edit_of(&c, 0..0, "// c\n"),
            edit_of(&b, end_of_b..end_of_b, "// b\n"),
        ],
        InGroup::New,
    )
    .unwrap();

    let expected = [format!("{}// b\n", b.text), format!("// c\n{}", c.text)];
    let texts = || as_they_are(&core, &[b.clone(), c.clone()]).map(|block| block.text);
    assert_eq!(texts(), expected);
    let whole = SMALL_TEXT.replace("fn c() {}\n", "// b\n// c\nfn c() {}\n");
    assert_eq!(core.text(SMALL_PATH), whole);

    core.undo().unwrap();
    assert_eq!(texts(), [b.text.clone(), c.text.clone()]);
    core.redo().unwrap();
    assert_eq!(texts(), expected);
}

/// Types `// key` at `at` of `c`, which the window read before the agent put its line where `put`
/// says, and gives `c` before and after. Undo and redo of the key are tried as well.
fn typed_in_c_beside_an_agent(at: usize, put: usize, followed: bool) -> [String; 2] {
    let core = Core::over(SMALL_PATH, SMALL_TEXT);
    let c = core.add_function(SMALL_PATH, "fn c() {}");
    core.agent_types(SMALL_PATH, &[(put..put, "// agent\n")]);
    if followed {
        core.follow();
    }

    let typed = core.type_one(edit_of(&c, at..at, "// key\n"));

    let with_the_key = core.block_texts().remove(0);
    let whole = core.text(SMALL_PATH);
    let copy = after_edits(&c.text, &edits_of(&typed.changes, c.number));
    assert_eq!(copy, with_the_key);
    core.undo().unwrap();
    assert_eq!(core.block_texts().concat(), c.text);
    core.redo().unwrap();
    assert_eq!(core.block_texts().concat(), with_the_key);
    assert_eq!(core.text(SMALL_PATH), whole);
    [with_the_key, whole]
}

/// The agent's line is outside the block, and the key is in it, whichever came first.
#[test]
fn a_key_at_a_blocks_last_byte_stays_in_it_when_an_agent_put_text_there() {
    for followed in [false, true] {
        let [c, whole] = typed_in_c_beside_an_agent(10, 38, followed);

        assert_eq!(c, "fn c() {}\n// key\n", "followed: {followed}");
        assert!(whole.contains("fn c() {}\n// key\n// agent\nfn d() {}\n"));
    }
}

#[test]
fn a_key_at_a_blocks_first_byte_stays_in_it_when_an_agent_put_text_there() {
    for followed in [false, true] {
        let [c, whole] = typed_in_c_beside_an_agent(0, 28, followed);

        assert_eq!(c, "// key\nfn c() {}\n", "followed: {followed}");
        assert!(whole.contains("}\n// agent\n// key\nfn c() {}\n"));
    }
}

#[test]
fn a_key_in_an_empty_block_stays_in_it_when_an_agent_put_text_there() {
    for followed in [false, true] {
        let core = Core::over(SMALL_PATH, SMALL_TEXT);
        let c = core.add_function(SMALL_PATH, "fn c() {}");
        core.type_one(edit_of(&c, 0..10, ""));
        let empty = core.blocks().remove(0);
        core.agent_types(SMALL_PATH, &[(28..28, "// agent\n")]);
        if followed {
            core.follow();
        }

        core.type_one(edit_of(&empty, 0..0, "// key\n"));

        assert_eq!(core.block_texts(), ["// key\n"], "followed: {followed}");
        core.undo().unwrap();
        assert_eq!(core.block_texts(), [""]);
        core.redo().unwrap();
        assert_eq!(core.block_texts(), ["// key\n"]);
    }
}

/// The agent's line is between the two blocks, and each keeps the key typed at the byte they shared.
#[test]
fn keys_where_two_blocks_touched_stay_in_their_blocks_when_an_agent_put_text_there() {
    for followed in [false, true] {
        let core = Core::over(SMALL_PATH, SMALL_TEXT);
        let [b, c] = two_touching_blocks(&core, true);
        core.agent_types(SMALL_PATH, &[(28..28, "// agent\n")]);
        if followed {
            core.follow();
        }

        let end_of_b = b.text.len()..b.text.len();
        let keys = vec![edit_of(&c, 0..0, "// c\n"), edit_of(&b, end_of_b, "// b\n")];
        core.type_in(keys, InGroup::New).unwrap();

        let texts = || as_they_are(&core, &[b.clone(), c.clone()]).map(|block| block.text);
        let expected = [format!("{}// b\n", b.text), format!("// c\n{}", c.text)];
        assert_eq!(texts(), expected, "followed: {followed}");
        let whole = core.text(SMALL_PATH);
        assert!(whole.contains("// b\n// agent\n// c\nfn c() {}\n"));
        core.undo().unwrap();
        assert_eq!(texts(), [b.text.clone(), c.text.clone()]);
        core.redo().unwrap();
        assert_eq!(texts(), expected);
    }
}

/// The place of the key was inside the block when the window read it. The agent took out all that
/// came after it, and then put a line where the block ends now.
#[test]
fn a_key_whose_place_became_the_blocks_end_stays_in_the_block() {
    let core = Core::over(SMALL_PATH, SMALL_TEXT);
    let c = core.add_function(SMALL_PATH, "fn c() {}");
    core.agent_types(SMALL_PATH, &[(32..38, "")]);
    core.agent_types(SMALL_PATH, &[(32..32, "agent")]);

    core.type_one(edit_of(&c, 6..6, "key"));

    assert_eq!(core.block_texts(), ["fn ckey"]);
    assert!(core.text(SMALL_PATH).contains("fn ckeyagentfn d() {}\n"));
}

/// The agent wrote to the disk, and nobody knows of it until the key makes the core look.
#[test]
fn a_key_at_a_blocks_last_byte_stays_in_it_when_the_disk_has_text_there() {
    let core = Core::over(SMALL_PATH, SMALL_TEXT);
    let c = core.add_function(SMALL_PATH, "fn c() {}");
    let changed = SMALL_TEXT.replace("fn d()", "// agent\nfn d()");
    core.disk.write(SMALL_PATH, &changed);

    let typed = core.type_one(edit_of(&c, 10..10, "// key\n"));

    assert_eq!(core.block_texts(), ["fn c() {}\n// key\n"]);
    let authors: Vec<Author> = typed.changes.iter().map(|change| change.author).collect();
    assert_eq!(authors, [Author::Disk, PERSON]);
}

/// Two keys measured in one version come out in the order they were typed in.
#[test]
fn a_later_key_at_a_blocks_last_byte_lands_after_the_one_before() {
    let core = Core::over(SMALL_PATH, SMALL_TEXT);
    let c = core.add_function(SMALL_PATH, "fn c() {}");

    core.type_one(edit_of(&c, 10..10, "one"));
    core.type_one(edit_of(&c, 10..10, "two"));

    assert_eq!(core.block_texts(), ["fn c() {}\nonetwo"]);
}

/// An agent types where the block ends all the while, so that some of its texts come between the look
/// at the block and the key. The texts are the same in whatever order the two come.
#[test]
fn keys_stay_in_their_block_while_an_agent_types_where_it_ends() {
    let core = Core::over(SMALL_PATH, SMALL_TEXT);
    let c = core.add_function(SMALL_PATH, "fn c() {}");
    let agents_text = || {
        let edit = TextEdit {
            file: file(SMALL_PATH),
            version: version_named(c.version),
            range: 38..38,
            time: TimeOfTheVersion::Latest,
            text: "a".to_string(),
        };
        let request = EditTextRequest {
            edits: vec![edit],
            author: AGENT,
        };
        edit_text(&core.workspace, &request).unwrap();
    };

    std::thread::scope(|scope| {
        scope.spawn(|| (0..100).for_each(|_| agents_text()));
        (0..100).for_each(|_| {
            core.type_one(edit_of(&c, 10..10, "k"));
        });
    });

    core.follow();
    assert_eq!(
        core.block_texts(),
        [format!("{}{}", c.text, "k".repeat(100))]
    );
    let after_the_block = format!("k{}fn d() {{}}\n", "a".repeat(100));
    assert!(core.text(SMALL_PATH).ends_with(&after_the_block));
}

#[test]
fn edits_in_blocks_of_one_file_name_one_version() {
    let core = Core::over(SMALL_PATH, SMALL_TEXT);
    let [b, c] = two_touching_blocks(&core, false);
    core.type_one(edit_of(&b, 0..0, "x"));
    let c_now = core.blocks().remove(1);

    let edits = vec![edit_of(&b, 0..0, "y"), edit_of(&c_now, 0..0, "z")];
    let refused = core.type_in(edits, InGroup::New);

    assert_ne!(c.version, c_now.version);
    assert_eq!(refused, Err(text_changed(SMALL_PATH)));
    assert_eq!(core.block_texts(), [format!("x{}", b.text), c.text]);
}

/// The reply starts at the version the key names, also with changes that the block had followed and
/// the window was told of, for every block of the file.
#[test]
fn the_reply_alone_brings_a_window_from_the_version_it_named_to_now() {
    let core = Core::over(SMALL_PATH, SMALL_TEXT);
    let [b, c] = two_touching_blocks(&core, false);
    core.agent_types(SMALL_PATH, &[(13..14, "bee")]);
    core.agent_types(SMALL_PATH, &[(0..0, "// agent\n")]);
    assert_eq!(core.follow_in_main().len(), 4);

    let typed = core.type_one(edit_of(&c, 0..0, "// key\n"));

    assert_eq!(typed.changes.len(), 6);
    for (before, now) in [&b, &c].into_iter().zip(core.blocks()) {
        let of_the_block = typed.changes.iter();
        let of_the_block: Vec<&BlockChange> = of_the_block
            .filter(|change| change.block == before.number)
            .collect();
        let numbers: Vec<u64> = of_the_block
            .iter()
            .map(|change| change.number.get())
            .collect();
        assert_eq!(numbers, [1, 2, 3]);
        assert_eq!(of_the_block[0].old, before.version);
        let edits = edits_of(&typed.changes, before.number);
        assert_eq!(after_edits(&before.text, &edits), now.text);
    }
}

#[test]
fn the_reply_alone_brings_a_window_with_a_whole_file_to_now() {
    let core = Core::over_version_a();
    let block = core.add(A_PATH, WHOLE_FILE);
    core.agent_renames_at();
    core.follow();

    let typed = core.type_one(edit_of(&block, 1037..1037, "("));

    let authors: Vec<Author> = typed.changes.iter().map(|change| change.author).collect();
    assert_eq!(authors, [AGENT, PERSON]);
    let copy = after_edits(&block.text, &edits_of(&typed.changes, block.number));
    assert_eq!(copy, core.text(A_PATH));
}

#[test]
fn an_agents_edit_between_the_read_and_the_key_is_in_the_reply() {
    let core = Core::over_version_a();
    let block = core.add(A_PATH, WHOLE_FILE);
    core.agent_renames_at();

    let typed = core.type_one(edit(block.number, A, 1037..1037, "("));

    let authors: Vec<Author> = typed.changes.iter().map(|change| change.author).collect();
    assert_eq!(authors, [AGENT, PERSON]);
    assert_eq!(typed.made, [(block.number, typed.changes[1].number)]);
    let after = after_edits(&block.text, &edits_of(&typed.changes, block.number));
    assert_eq!(after, core.text(A_PATH));
    assert!(after.contains("self.time("));
}

/// The same in a block of less than the file, which has not followed the change yet: the
/// window holds the text from before.
#[test]
fn a_block_that_waits_for_an_agents_change_can_be_typed_in() {
    let core = Core::over_version_a();
    let now = core.add(A_PATH, NOW);
    core.agent_renames_at();

    let typed = core.type_one(edit(now.number, A, 51..51, "("));

    assert_eq!(typed.changes.len(), 2);
    assert_eq!(core.blocks()[0].state, BlockState::Shown);
    assert_eq!(
        core.block_texts(),
        [now.text.replace("self.time", "self.time(")]
    );
}

/// The window read the document after the agent's change and before it was followed. The key names
/// that text, and the reply has the key alone: the change before it was in what the window read.
#[test]
fn a_key_in_a_block_read_before_the_change_is_followed_lands_where_it_was_seen() {
    let core = Core::over_version_a();
    let now = core.add(A_PATH, NOW);
    core.agent_types(A_PATH, &[(0..0, "// agent\n"), (990..990, "pub ")]);
    let read = core.blocks().remove(0);
    assert_eq!(read.text, now.text.replace("fn now", "pub fn now"));

    let typed = core.type_one(edit_of(&read, 55..55, "("));

    assert_eq!(numbers(&typed.changes), [2]);
    let expected = read.text.replace("self.time", "self.time(");
    assert_eq!(core.block_texts(), [expected.as_str()]);
    assert_eq!(after_edits(&read.text, &typed.changes[0].edits), expected);
    assert_eq!(numbers(&core.follow_in_main()), [1, 2]);
}

/// The disk changed too, and no command has looked.
#[test]
fn a_change_of_the_disk_that_the_key_takes_in_is_in_the_reply() {
    let core = Core::over_version_a();
    let now = core.add(A_PATH, NOW);
    core.disk.write(A_PATH, &VERSION_D);

    let typed = core.type_one(edit(now.number, A, 51..51, "("));

    let authors: Vec<Author> = typed.changes.iter().map(|change| change.author).collect();
    assert_eq!(authors, [Author::Disk, PERSON]);
    assert_eq!(
        core.block_texts(),
        [now.text.replace("self.time", "self.time(")]
    );
}

/// A program put a line above the block on the disk. The diff kept the bytes beside the key.
#[test]
fn a_key_is_made_when_the_disk_has_a_line_above_that_nobody_looked_at() {
    let core = Core::over_version_a();
    let now = core.add(A_PATH, NOW);
    core.disk.write(A_PATH, &format!("// one\n{VERSION_A}"));

    let typed = core.type_one(edit_of(&now, 51..51, "x"));

    let authors: Vec<Author> = typed.changes.iter().map(|change| change.author).collect();
    assert_eq!(authors, [Author::Disk, PERSON]);
    assert_eq!(
        core.block_texts(),
        [now.text.replace("self.time", "self.timex")]
    );
}

/// The text goes away from a version and back to it, so that the block's bytes are elsewhere in a
/// text that is the same. The edit goes where the block is, not where it was. The reply starts
/// after the last change that the edit names, and all are told as ever.
#[test]
fn a_block_that_moved_though_the_version_is_the_same_is_typed_in_where_it_is() {
    let core = Core::over("src/same.rs", "fn a() {}\nfn a() {}\nfn a() {}\n");
    let first = core.add_function("src/same.rs", "fn a() {}");
    assert_eq!(first.lines, (1, 1));
    core.agent_types("src/same.rs", &[(0..0, "fn a() {}\n")]);
    core.agent_types("src/same.rs", &[(30..40, "")]);

    let typed = core.type_one(edit_of(&first, 0..0, "// "));

    let numbers = |changes: &[BlockChange]| -> Vec<u64> {
        changes.iter().map(|change| change.number.get()).collect()
    };
    assert_eq!(numbers(&typed.changes), [1, 2, 3]);
    assert_eq!(numbers(&core.follow_in_main()), [1, 2, 3]);
    assert_eq!(core.block_texts(), ["// fn a() {}\n"]);
    assert_eq!(
        core.text("src/same.rs"),
        "fn a() {}\n// fn a() {}\nfn a() {}\n"
    );
}

/// A file of equal lines, where a version comes back with other bytes in a block.
const SAME: &str = "src/same.rs";

/// The node at `position` of three equal functions, read when the file has had change 1. Then the
/// agent makes the first function two, in change 2, and takes the last one out, in change 3. So the
/// file has the text again that the person read, and what was its first function is now two.
fn read_before_its_version_came_back(position: u32) -> (Core, BlockNow) {
    let core = Core::over(SAME, "fn a() {}\nfn a() {}\n");
    core.agent_types(SAME, &[(0..0, "fn a() {}\n")]);
    let block = core.add(SAME, position);
    core.agent_types(SAME, &[(3..3, "a() {}\nfn ")]);
    core.agent_types(SAME, &[(30..40, "")]);
    assert_eq!(core.now(SAME).version, block.version);
    (core, block)
}

/// The position of the first of the functions of `SAME`.
fn first_function(core: &Core) -> u32 {
    let request = NodesRequest {
        file: file(SAME),
        kind: Some("function_item".to_string()),
        lines: None,
    };
    nodes(&core.workspace, &request).unwrap()[0].id.position
}

/// The numbers of the changes, in order.
fn numbers(changes: &[BlockChange]) -> Vec<u64> {
    changes.iter().map(|change| change.number.get()).collect()
}

/// The person types below the one line they saw in the block. The block has two lines now, and the
/// text belongs below the second, where the end they saw has gone.
#[test]
fn a_key_that_names_its_change_lands_where_the_person_saw_it() {
    let function = first_function(&Core::over(SAME, "fn a() {}\nfn a() {}\n"));
    let below_both = "fn a() {}\nfn a() {}\n// k\n";
    let below_the_first = "fn a() {}\n// k\nfn a() {}\n";

    let (core, block) = read_before_its_version_came_back(function);
    let typed = core.type_one(edit_of(&block, 10..10, "// k\n"));
    assert_eq!(core.block_texts(), [below_both]);
    assert_eq!(core.text(SAME), format!("{below_both}fn a() {{}}\n"));
    assert_eq!(numbers(&typed.changes), [2, 3, 4]);
    let copy = after_edits(&block.text, &edits_of(&typed.changes, block.number));
    assert_eq!(copy, below_both);

    // Read again, the block has the same version and another change, and the same bytes are elsewhere.
    let (core, block) = read_before_its_version_came_back(function);
    core.follow();
    let again = core.blocks().remove(0);
    assert_eq!(again.version, block.version);
    let typed = core.type_one(edit_of(&again, 10..10, "// k\n"));
    assert_eq!(core.block_texts(), [below_the_first]);
    assert_eq!(numbers(&typed.changes), [4]);
}

#[test]
fn a_key_in_a_whole_file_that_names_its_change_is_measured_there_too() {
    let (core, whole) = read_before_its_version_came_back(WHOLE_FILE);

    let typed = core.type_one(edit_of(&whole, 10..10, "// k\n"));

    let expected = "fn a() {}\nfn a() {}\n// k\nfn a() {}\n";
    assert_eq!(core.block_texts(), [expected]);
    assert_eq!(numbers(&typed.changes), [2, 3, 4]);
    let copy = after_edits(&whole.text, &edits_of(&typed.changes, whole.number));
    assert_eq!(copy, expected);
}

/// The node at `position` of `text`, read before the file's first change. Then the agent makes
/// `edits`, one change each, after which the file has its first text again.
fn read_before_the_first_change(
    text: &str,
    position: u32,
    edits: &[(Range<usize>, &str)],
) -> (Core, BlockNow) {
    let core = Core::over(SAME, text);
    let block = core.add(SAME, position);
    for edit in edits {
        core.agent_types(SAME, std::slice::from_ref(edit));
    }
    assert_eq!(core.now(SAME).version, block.version);
    (core, block)
}

/// The person read `fn a() {}` when the file had never been changed. The agent makes it a `b`, puts an
/// `a` above it and takes the next `b` out, so the text is as it was and the block is another line.
/// What the person saw is gone, and the key must not land in the `b`.
#[test]
fn a_key_from_before_the_first_change_never_lands_in_another_text() {
    let text = "fn a() {}\nfn b() {}\nfn a() {}\nfn b() {}\n";
    let edits = [(3..4, "b"), (0..0, "fn a() {}\n"), (20..30, "")];
    let function = first_function(&Core::over(SAME, text));
    let (core, block) = read_before_the_first_change(text, function, &edits);
    assert_eq!(block.text, "fn a() {}\n");

    let refused = core.type_in(vec![edit_of(&block, 3..4, "key")], InGroup::New);

    assert_eq!(refused, Err(text_changed(SAME)));
    assert_eq!(core.text(SAME), text);
}

/// A key that no change is in the way of is followed from there like any other, and its reply has
/// every change since.
#[test]
fn a_key_from_before_the_first_change_is_followed_from_there() {
    let text = "fn a() {}\nfn a() {}\n";
    let edits = [(3..3, "a() {}\nfn "), (20..30, "")];
    let function = first_function(&Core::over(SAME, text));
    let both_then_key = "fn a() {}\nfn a() {}\n// k\n";
    for position in [function, WHOLE_FILE] {
        let (core, block) = read_before_the_first_change(text, position, &edits);

        let typed = core.type_one(edit_of(&block, 10..10, "// k\n"));

        assert_eq!(numbers(&typed.changes), [1, 2, 3], "node {position}");
        let copy = after_edits(&block.text, &edits_of(&typed.changes, block.number));
        assert_eq!([copy], *core.block_texts());
        assert_eq!(core.text(SAME), both_then_key);
    }
}

/// The block was read after change 1. No text had its version together with any of these numbers.
#[test]
fn a_number_and_a_version_that_were_never_together_are_refused() {
    let function = first_function(&Core::over(SAME, "fn a() {}\nfn a() {}\n"));
    for position in [function, WHOLE_FILE] {
        // The texts before change 1 and after change 2 were others, there is no change 99, and none has the

        // highest number there is.
        for never in [2, 0, 99, u64::MAX] {
            let (core, block) = read_before_its_version_came_back(position);
            let not_a_time = after_change(never, edit_of(&block, 0..0, "x"));

            let refused = core.type_in(vec![not_a_time], InGroup::New);

            assert_eq!(refused, Err(text_changed(SAME)), "change {never}");
        }
    }
}

#[test]
fn edits_in_one_file_that_name_two_times_of_one_version_are_refused() {
    let function = first_function(&Core::over(SAME, "fn a() {}\nfn a() {}\n"));
    for position in [function, WHOLE_FILE] {
        let (core, block) = read_before_its_version_came_back(position);
        let of_two_times = vec![
            edit_of(&block, 10..10, "x"),
            after_change(3, edit_of(&block, 0..0, "y")),
        ];

        let refused = core.type_in(of_two_times, InGroup::New);

        assert_eq!(refused, Err(text_changed(SAME)));
    }
}

/// The number goes with the text. A block that waits for changes is given as it is after them, and
/// so is its number: whoever reads it has had changes 2 and 3.
#[test]
fn a_block_says_which_change_its_text_holds() {
    let function = first_function(&Core::over(SAME, "fn a() {}\nfn a() {}\n"));
    let last_change = |core: &Core| core.blocks().remove(0).last_change.number_or_zero();

    let untouched = Core::over_version_a();
    let block = untouched.add(A_PATH, NOW);
    assert_eq!(block.last_change, LastChange::NoneYet);
    assert_eq!(last_change(&untouched), 0);

    for position in [function, WHOLE_FILE] {
        let (core, block) = read_before_its_version_came_back(position);
        assert_eq!(block.last_change.number_or_zero(), 1);
        let while_they_wait = core.blocks().remove(0);
        assert_eq!(while_they_wait.last_change.number_or_zero(), 3);
        core.follow();
        assert_eq!(core.blocks(), [while_they_wait]);
    }
}

/// The block of the first function has two changes to follow, after which the text is the same and
/// the block is the second function. The new block is compared with where it is then.
#[test]
fn a_block_is_not_added_over_one_that_moved_though_the_version_is_the_same() {
    let core = Core::over(SAME, "fn a() {}\nfn a() {}\nfn a() {}\n");
    let first = core.add_function(SAME, "fn a() {}");
    core.agent_types(SAME, &[(0..0, "fn a() {}\n")]);
    core.agent_types(SAME, &[(30..40, "")]);
    let add_on_line = |line: usize| {
        let on_the_line = NodesRequest {
            file: file(SAME),
            kind: Some("function_item".to_string()),
            lines: Some((line, line)),
        };
        let request = AddBlockRequest {
            document: name("main"),
            file: file(SAME),
            node: Some(held(nodes(&core.workspace, &on_the_line).unwrap()[0].id)),
            at: None,
            place: Place::Bottom,
        };
        add_block(&core.documents, &request)
    };

    let over_it = add_on_line(2);
    let above_it = add_on_line(1);
    core.follow();

    let over_it = over_it.unwrap();
    assert!(over_it.was_there);
    assert_eq!(over_it.block.number, first.number);
    assert_eq!(above_it.unwrap().block.lines, (1, 1));
    assert_eq!(core.blocks()[0].lines, (2, 2));
}

#[test]
fn a_selection_across_two_blocks_is_one_edit_for_each() {
    let core = Core::over_version_a();
    let at = core.add(A_PATH, AT);
    let now = core.add(A_PATH, NOW);
    let last_line = at.text.rfind("    }").unwrap();
    let both = |end: usize| {
        vec![
            edit_of(&at, last_line..at.text.len(), ""),
            edit_of(&now, 0..end, ""),
        ]
    };

    let refused = core.type_in(both(59), InGroup::New);
    let after_the_refusal = core.text(A_PATH);
    let typed = core.type_in(both(4), InGroup::New).unwrap();

    assert_eq!(
        refused,
        Err(DocumentsRefusal::OutsideTheBlock { block: now.number })
    );
    assert_eq!(after_the_refusal, VERSION_A);
    let texts = [at.text[..last_line].to_string(), now.text[4..].to_string()];
    assert_eq!(core.block_texts(), texts);
    let first = typed.changes[0].number;
    assert_eq!(typed.made, [(at.number, first), (now.number, first)]);
    core.undo().unwrap();
    assert_eq!(core.text(A_PATH), VERSION_A);
    assert_eq!(core.block_texts(), [at.text, now.text]);
}

#[test]
fn a_range_outside_the_block_is_refused_wherever_it_starts() {
    let core = Core::over_version_a();
    let now = core.add(A_PATH, NOW);

    for range in [59..59, 58..59, 0..usize::MAX, usize::MAX..usize::MAX] {
        let refused = core.type_in(vec![edit_of(&now, range.clone(), "x")], InGroup::New);
        let block = now.number;
        assert_eq!(
            refused,
            Err(DocumentsRefusal::OutsideTheBlock { block }),
            "{range:?}"
        );
    }
    assert_eq!(core.text(A_PATH), VERSION_A);
}

/// 256 keys after the text was read, a key of that text is still followed. One key more, and the
/// block no longer knows where its bytes were.
#[test]
fn an_edit_is_measured_in_one_of_the_last_256_versions_of_a_block() {
    let core = Core::over_version_a();
    let now = core.add(A_PATH, NOW);
    for _ in 0..256 {
        let block = core.blocks().remove(0);
        core.type_one(edit_of(&block, 0..0, "x"));
    }

    let of_the_oldest = core.type_in(vec![edit(now.number, A, 51..51, "(")], InGroup::New);
    let of_the_one_before = core.type_in(vec![edit(now.number, A, 51..51, ")")], InGroup::New);

    // The reply goes all the way back to that version.
    let changes = of_the_oldest.unwrap().changes;
    assert_eq!(changes.len(), 257);
    assert_eq!(of_the_one_before, Err(text_changed(A_PATH)));
    let expected = format!("{}{}", "x".repeat(256), now.text).replace("self.time", "self.time(");
    assert_eq!(
        after_edits(&now.text, &edits_of(&changes, now.number)),
        expected
    );
    assert_eq!(core.block_texts(), [expected]);
}

#[test]
fn a_version_the_file_never_had_is_refused_in_any_block() {
    let core = Core::over_version_a();
    let now = core.add(A_PATH, NOW);
    let notes = core.add(NOTES, WHOLE_FILE);

    let of_a_part = core.type_in(vec![edit(now.number, "00000000", 0..0, "x")], InGroup::New);
    let of_a_whole = core.type_in(
        vec![edit(notes.number, "00000000", 0..0, "x")],
        InGroup::New,
    );

    assert_eq!(of_a_part, Err(text_changed(A_PATH)));
    assert_eq!(of_a_whole, Err(text_changed(NOTES)));
}

#[test]
fn a_block_that_is_not_there_cannot_be_typed_in() {
    let core = Core::over_version_a();
    let block = BlockNumber(7);

    let refused = core.type_in(vec![edit(block, A, 0..0, "x")], InGroup::New);

    assert_eq!(refused, Err(DocumentsRefusal::NoSuchBlock { block }));
}

#[test]
fn a_lost_block_cannot_be_typed_in() {
    let core = Core::over_version_a();
    let now = core.add(A_PATH, NOW);
    let notes = core.add(NOTES, WHOLE_FILE);
    core.disk.delete(A_PATH);
    core.disk.write_bytes(NOTES, &[0xff]);

    let in_the_lost = core.type_in(vec![edit_of(&now, 0..0, "x")], InGroup::New);
    let in_the_unreadable = core.type_in(vec![edit_of(&notes, 0..0, "x")], InGroup::New);

    let not_shown = |block| Err(DocumentsRefusal::BlockNotShown { block });
    assert_eq!(in_the_lost, not_shown(now.number));
    assert_eq!(in_the_unreadable, not_shown(notes.number));
    assert_eq!(core.undo(), Err(DocumentsRefusal::NothingToUndo));
}

/// Another file with another text was renamed to the path through the core, so nobody can say
/// where the block's lines are.
#[test]
fn a_block_left_behind_for_good_cannot_be_typed_in() {
    let core = Core::over_version_a();
    let now = core.add(A_PATH, NOW);
    core.another_file_takes_its_place(&VERSION_D);

    let refused = core.type_in(vec![edit_of(&now, 0..0, "x")], InGroup::New);

    let block = now.number;
    assert_eq!(refused, Err(DocumentsRefusal::BlockNotShown { block }));
    assert_eq!(core.text(A_PATH), *VERSION_D);
}

// Undo and redo

#[test]
fn a_block_emptied_is_refilled_by_undo() {
    let core = Core::over(SMALL_PATH, SMALL_TEXT);
    let c = core.add_function(SMALL_PATH, "fn c() {}");

    core.type_one(edit_of(&c, 0..10, ""));
    let empty = core.blocks().remove(0);
    core.undo().unwrap();

    assert_eq!((empty.state, empty.text.as_str()), (BlockState::Shown, ""));
    assert_eq!(empty.first_line, "fn c() {}");
    assert_eq!(core.block_texts(), [c.text]);
    assert_eq!(core.text(SMALL_PATH), SMALL_TEXT);
}

/// Emptied, the two blocks are at one byte, and the undo brings the text of both back in one piece.
#[test]
fn two_touching_blocks_emptied_in_one_request_are_each_refilled() {
    for the_lower_first in [false, true] {
        let core = Core::over(SMALL_PATH, SMALL_TEXT);
        let blocks = two_touching_blocks(&core, the_lower_first);
        let texts = || as_they_are(&core, &blocks).map(|block| block.text);
        let full = blocks.clone().map(|block| block.text);
        let emptied = blocks
            .iter()
            .map(|block| edit_of(block, 0..block.text.len(), ""));

        core.type_in(emptied.collect(), InGroup::New).unwrap();
        assert_eq!(texts(), ["", ""]);
        core.undo().unwrap();
        assert_eq!(texts(), full);
        assert_eq!(core.text(SMALL_PATH), SMALL_TEXT);
        core.redo().unwrap();
        assert_eq!(texts(), ["", ""]);
        core.undo().unwrap();
        assert_eq!(texts(), full);
        core.redo().unwrap();

        // Both are still empty at one byte, and each takes what is typed in it.
        let [b, c] = as_they_are(&core, &blocks);
        core.type_in(
            vec![edit_of(&c, 0..0, "// c\n"), edit_of(&b, 0..0, "// b\n")],
            InGroup::New,
        )
        .unwrap();
        assert_eq!(texts(), ["// b\n", "// c\n"]);
        assert_eq!(core.text(SMALL_PATH), "fn a() {}\n// b\n// c\nfn d() {}\n");
    }
}

/// Each block is emptied by a request of its own, in one group.
#[test]
fn two_touching_blocks_emptied_one_after_the_other_are_each_refilled() {
    let core = Core::over(SMALL_PATH, SMALL_TEXT);
    let [b, c] = two_touching_blocks(&core, false);
    let empty = |block: &BlockNow| vec![edit_of(block, 0..block.text.len(), "")];
    let group = core.type_in(empty(&b), InGroup::New).unwrap().group;
    core.type_in(empty(&c), InGroup::Numbered(group)).unwrap();

    core.undo().unwrap();

    assert_eq!(core.block_texts(), [b.text, c.text]);
    core.redo().unwrap();
    assert_eq!(core.block_texts(), ["", ""]);
}

#[test]
fn an_undo_leaves_what_an_agent_did_elsewhere() {
    let core = Core::over_version_a();
    let now = core.add(A_PATH, NOW);
    core.type_one(edit_of(&now, 51..51, "("));
    core.agent_types(A_PATH, &[(0..0, "// agent\n")]);

    let undone = core.undo().unwrap();

    assert_eq!(core.text(A_PATH), format!("// agent\n{VERSION_A}"));
    assert_eq!(core.block_texts(), [now.text]);
    let authors: Vec<Author> = undone.changes.iter().map(|change| change.author).collect();
    assert_eq!(authors, [AGENT, PERSON]);
}

/// The agent took the person's `(` out, so there is nothing of theirs to take back. It is refused once
/// and then skipped, as after any change of an agent.
#[test]
fn undo_after_an_agent_mended_the_file_is_refused_not_a_panic() {
    let core = broken_by_the_person_and_mended_with("self.time");

    let first = core.undo();
    let second = core.undo();

    assert_eq!(first, Err(changed_since(A_PATH, AGENT)));
    assert_eq!(second, Err(DocumentsRefusal::NothingToUndo));
    assert_eq!(core.text(A_PATH), VERSION_A);
}

/// An agent that puts `)` beside the `(` leaves the person's own text as it was, so it is taken back as
/// after any change beside it, though the file is broken again.
#[test]
fn undo_after_an_agent_mended_the_file_beside_the_typed_text_takes_it_back() {
    let core = broken_by_the_person_and_mended_with("self.time()");

    core.undo().unwrap();

    assert_eq!(
        core.text(A_PATH),
        VERSION_A.replace("self.time\n", "self.time)\n")
    );
}

/// Version A in which the person typed `(` after `self.time`, which broke it, and an agent then put
/// `mended` in place of `self.time(` by replacing the file whole.
fn broken_by_the_person_and_mended_with(mended: &str) -> Core {
    let core = Core::over_version_a();
    let whole = core.add(A_PATH, WHOLE_FILE);
    core.type_one(edit_of(&whole, 1037..1037, "("));
    let request = ReplaceNodeRequest {
        file: file(A_PATH),
        node: core.held_at(A_PATH, WHOLE_FILE),
        text: core.text(A_PATH).replace("self.time(", mended),
        author: AGENT,
    };
    replace_node(&core.workspace, &request).unwrap();
    core
}

#[test]
fn an_undo_across_two_files_that_one_refuses_changes_neither() {
    let core = Core::over_version_a();
    let whole = core.add(A_PATH, WHOLE_FILE);
    let notes = core.add(NOTES, WHOLE_FILE);
    core.type_in(
        vec![
            edit_of(&whole, 1037..1037, "("),
            edit_of(&notes, 0..0, "ab"),
        ],
        InGroup::New,
    )
    .unwrap();
    core.agent_types(NOTES, &[(1..1, "x")]);
    let before = [core.text(A_PATH), core.text(NOTES)];

    let refused = core.undo();

    assert_eq!(refused, Err(changed_since(NOTES, AGENT)));
    assert_eq!([core.text(A_PATH), core.text(NOTES)], before);

    // The agent's text out of the way, the group is taken back, in both files.
    core.agent_types(NOTES, &[(1..2, "")]);
    core.undo().unwrap();
    assert_eq!(core.text(A_PATH), VERSION_A);
    assert_eq!(core.text(NOTES), NOTES_TEXT);
}

/// Types `// a` at the start of version A as group 1 and `x` after `self.time` as group 2, and then an
/// agent rewrites `now`, so that group 2 is refused.
fn two_groups_and_the_newest_refused() -> Core {
    let core = Core::over_version_a();
    let whole = core.add(A_PATH, WHOLE_FILE);
    core.type_one(edit_of(&whole, 0..0, "// a"));
    core.type_one(edit_of(&whole, 1037..1037, "x"));
    core.agent_rewrites_now(NOW_REWRITTEN);
    core
}

#[test]
fn the_first_undo_says_why_and_the_second_goes_on() {
    let core = two_groups_and_the_newest_refused();
    let before = core.text(A_PATH);

    let first = core.undo();
    let after_the_first = core.text(A_PATH);
    let second = core.undo().unwrap();

    assert_eq!(first, Err(changed_since(A_PATH, AGENT)));
    assert_eq!(after_the_first, before);
    assert_eq!(second.group, GroupNumber(1));
    assert_eq!(core.text(A_PATH), version_a_with_now_rewritten());
    // Group 2 is forgotten: it is neither among those made nor among those undone.
    assert_eq!(core.undo(), Err(DocumentsRefusal::NothingToUndo));
    assert_eq!(core.redo().unwrap().group, GroupNumber(1));
    assert_eq!(core.redo(), Err(DocumentsRefusal::NothingToRedo));
}

#[test]
fn the_first_redo_says_why_and_the_second_goes_on() {
    let core = Core::over_version_a();
    let whole = core.add(A_PATH, WHOLE_FILE);
    core.type_one(edit_of(&whole, 1037..1037, "x"));
    core.type_one(edit_of(&whole, 0..0, "// a"));
    core.undo().unwrap();
    core.undo().unwrap();
    core.agent_rewrites_now(NOW_REWRITTEN);

    let first = core.redo();
    let after_the_first = core.text(A_PATH);
    let second = core.redo().unwrap();

    assert_eq!(first, Err(changed_since(A_PATH, AGENT)));
    assert_eq!(after_the_first, version_a_with_now_rewritten());
    assert_eq!(second.group, GroupNumber(2));
    let with_the_comment = format!("// a{}", version_a_with_now_rewritten());
    assert_eq!(core.text(A_PATH), with_the_comment);
    assert_eq!(core.redo(), Err(DocumentsRefusal::NothingToRedo));
}

#[test]
fn typing_between_the_two_asks_again() {
    let core = two_groups_and_the_newest_refused();
    let refused = Err(changed_since(A_PATH, AGENT));

    assert_eq!(core.undo(), refused);
    let typed = core.type_one(edit_of(&core.blocks()[0], 0..0, "y"));
    assert_eq!(typed.group, GroupNumber(3));
    assert_eq!(core.undo().unwrap().group, GroupNumber(3));
    assert_eq!(core.undo(), refused);
    assert_eq!(core.undo().unwrap().group, GroupNumber(1));
}

/// Even a file that no group is in: asking once more loses nothing.
#[test]
fn a_file_renamed_between_the_two_asks_again() {
    let core = two_groups_and_the_newest_refused();
    let refused = Err(changed_since(A_PATH, AGENT));

    assert_eq!(core.undo(), refused);
    rename(&core, NOTES, "other.txt");
    core.follow();
    assert_eq!(core.undo(), refused);
    assert_eq!(core.undo().unwrap().group, GroupNumber(1));
}

/// The agent takes its own change back. Writing the same text again would not do: the `x` in it would be
/// the agent's.
#[test]
fn a_group_that_can_be_undone_by_then_is_undone() {
    let core = Core::over_version_a();
    let whole = core.add(A_PATH, WHOLE_FILE);
    core.type_one(edit_of(&whole, 0..0, "// a"));
    core.type_one(edit_of(&whole, 1037..1037, "x"));
    let over_self_timex = [(1032..1042, "SystemTime::now()")];
    let by_the_agent = core.types_as(AGENT, A_PATH, &over_self_timex);

    let first = core.undo();
    core.agent_takes_back(A_PATH, by_the_agent);
    let second = core.undo().unwrap();

    assert_eq!(first, Err(changed_since(A_PATH, AGENT)));
    assert_eq!(second.group, GroupNumber(2));
    assert_eq!(core.text(A_PATH), format!("// a{VERSION_A}"));
}

/// Another agent is in the way of each group, so that a refusal tells which group it is of.
#[test]
fn two_refused_groups_take_two_more_undos() {
    let core = two_groups_and_the_newest_refused();
    let another = Author::Session(SessionNumber::FIRST.next());
    core.types_as(another, A_PATH, &[(2..2, "z")]);
    let before = core.text(A_PATH);

    assert_eq!(core.undo(), Err(changed_since(A_PATH, AGENT)));
    assert_eq!(core.undo(), Err(changed_since(A_PATH, another)));
    assert_eq!(core.undo(), Err(DocumentsRefusal::NothingToUndo));
    assert_eq!(core.text(A_PATH), before);
}

/// Group 3 is undone before the agent rewrites `now`, so its redo is refused as the undo of group 2 is.
#[test]
fn a_refused_redo_does_not_forget_the_refused_undo() {
    let core = Core::over_version_a();
    let whole = core.add(A_PATH, WHOLE_FILE);
    core.type_one(edit_of(&whole, 0..0, "// a"));
    core.type_one(edit_of(&whole, 1037..1037, "x"));
    core.type_one(edit_of(&whole, 1033..1033, "y"));
    core.undo().unwrap();
    core.agent_rewrites_now(NOW_REWRITTEN);

    assert_eq!(core.undo(), Err(changed_since(A_PATH, AGENT)));
    assert_eq!(core.redo(), Err(changed_since(A_PATH, AGENT)));
    assert_eq!(core.undo().unwrap().group, GroupNumber(1));
}

/// An agent renames one of the two files all the while the person types in both, so that now and then the
/// file goes just after the key is in it. What is refused typed nothing, and what typed something is
/// not refused; the same for an undo and a redo.
#[test]
fn what_is_refused_changed_nothing_also_when_a_file_goes_meanwhile() {
    let core = Core::over("a.txt", "a\n");
    core.disk.write("b.txt", "b\n");
    core.add("a.txt", WHOLE_FILE);
    core.add("b.txt", WHOLE_FILE);
    let in_both = || -> Vec<BlockTextEdit> {
        let blocks = core.blocks();
        blocks
            .iter()
            .map(|block| edit_of(block, 0..0, "x"))
            .collect()
    };
    let changed_unless_refused = |make: &dyn Fn() -> Result<(), DocumentsRefusal>| {
        let before = core.text("a.txt");
        let outcome = make();
        assert_eq!(outcome.is_ok(), core.text("a.txt") != before, "{outcome:?}");
    };

    std::thread::scope(|scope| {
        let agent = scope.spawn(|| {
            for _ in 0..3_000 {
                rename(&core, "b.txt", "c.txt");
                rename(&core, "c.txt", "b.txt");
            }
        });
        while !agent.is_finished() {
            changed_unless_refused(&|| core.type_in(in_both(), InGroup::New).map(drop));
            changed_unless_refused(&|| core.undo().map(drop));
            changed_unless_refused(&|| core.redo().map(drop));
        }
    });
}

/// The file at the path is another one, which has no such edit, so the group can never be undone.
#[test]
fn an_edit_too_old_to_take_back_is_refused_once_and_its_group_forgotten() {
    let core = Core::over_version_a();
    let notes = core.add(NOTES, WHOLE_FILE);
    let whole = core.add(A_PATH, WHOLE_FILE);
    core.type_one(edit_of(&notes, 0..0, "zero\n"));
    core.type_one(edit_of(&whole, 0..0, "// one\n"));
    core.another_file_takes_its_place(VERSION_A);

    let refused = core.undo();
    let next = core.undo().unwrap();

    assert_eq!(refused, Err(not_kept(A_PATH)));
    assert_eq!(core.text(A_PATH), VERSION_A);
    assert_eq!(next.group, GroupNumber(1));
    assert_eq!(core.text(NOTES), NOTES_TEXT);
    // It is not among those undone either.
    core.redo().unwrap();
    assert_eq!(core.redo(), Err(DocumentsRefusal::NothingToRedo));
}

#[test]
fn a_redo_too_old_is_refused_once_and_its_group_forgotten() {
    let core = Core::over_version_a();
    let whole = core.add(A_PATH, WHOLE_FILE);
    core.type_one(edit_of(&whole, 1037..1037, "("));
    core.undo().unwrap();
    core.another_file_takes_its_place(VERSION_A);

    assert_eq!(core.redo(), Err(not_kept(A_PATH)));
    assert_eq!(core.redo(), Err(DocumentsRefusal::NothingToRedo));
    assert_eq!(core.undo(), Err(DocumentsRefusal::NothingToUndo));
    assert_eq!(core.text(A_PATH), VERSION_A);
}

/// No command has looked since the file went: the undo itself finds it gone.
#[test]
fn a_group_whose_file_is_gone_does_not_stay_in_the_way() {
    let core = Core::over_version_a();
    let notes = core.add(NOTES, WHOLE_FILE);
    let whole = core.add(A_PATH, WHOLE_FILE);
    core.type_one(edit_of(&notes, 0..0, "zero\n"));
    core.type_one(edit_of(&whole, 1037..1037, "("));
    core.save();
    core.disk.delete(A_PATH);

    let refused = core.undo();
    let next = core.undo().unwrap();

    let gone = Refusal::NoSuchFile { file: file(A_PATH) };
    assert_eq!(refused, Err(DocumentsRefusal::Workspace(gone)));
    assert_eq!(next.group, GroupNumber(1));
}

/// All that is typed from `i` to Escape is one group, however long it is.
#[test]
fn a_long_stretch_of_typing_is_undone_and_redone_as_one_group() {
    const KEYS: usize = 1_000;
    let core = Core::over(NOTES, "ab");
    let notes = core.add(NOTES, WHOLE_FILE);
    let mut version = notes.version;
    let mut group = InGroup::New;
    for at in 1..=KEYS {
        let key = edit(notes.number, &version.to_string(), at..at, "x");
        let key = after_change(at as u64 - 1, key);
        let typed = core.type_in(vec![key], group).unwrap();
        version = typed.changes[0].new;
        group = InGroup::Numbered(typed.group);
    }

    let undone = core.undo().unwrap();
    assert_eq!(undone.changes.len(), KEYS);
    assert_eq!(core.text(NOTES), "ab");
    core.redo().unwrap();
    assert_eq!(core.text(NOTES).len(), 2 + KEYS);
    assert_eq!(core.follow().len(), 3 * KEYS);
}

/// Types in the notes and then in version A, lets `happens` do its work, and tells what the first
/// undo after it takes back.
fn undone_first_after(happens: impl FnOnce(&Core)) -> GroupNumber {
    let core = Core::over_version_a();
    let notes = core.add(NOTES, WHOLE_FILE);
    let whole = core.add(A_PATH, WHOLE_FILE);
    core.type_one(edit_of(&notes, 0..0, "zero\n"));
    core.type_one(edit_of(&whole, 0..0, "// one\n"));
    happens(&core);
    core.follow();
    core.undo().unwrap().group
}

fn delete_version_a(core: &Core) {
    let request = DeleteFileRequest {
        file: file(A_PATH),
        node: core.held_at(A_PATH, WHOLE_FILE),
        author: AGENT,
    };
    delete_file(&core.workspace, &request).unwrap();
}

fn rename(core: &Core, from: &str, to: &str) {
    let request = RenameFileRequest {
        file: file(from),
        to: file(to),
        author: AGENT,
    };
    rename_file(&core.workspace, &request).unwrap();
}

#[test]
fn the_groups_of_a_renamed_file_are_forgotten_and_those_of_one_made_again_stay() {
    assert_eq!(undone_first_after(|_| ()), GroupNumber(2));
    let made_again = |core: &Core| {
        let typed = core.text(A_PATH);
        delete_version_a(core);
        core.make(A_PATH, &typed);
    };
    assert_eq!(undone_first_after(made_again), GroupNumber(2));
    let away = |core: &Core| rename(core, A_PATH, "src/other.rs");
    assert_eq!(undone_first_after(away), GroupNumber(1));
}

/// Has the core take in all that it was told of, and the documents follow it.
fn taken_in_and_followed(core: &Core) {
    while take_in_from_disk(&core.workspace) == Ok(MoreWaits::Yes) {}
    core.follow();
}

/// Has version A saved and then taken away by another program, or by an agent. The documents follow that.
fn version_a_goes(core: &Core, by: Author) {
    core.save();
    if by == Author::Disk {
        core.disk.delete(A_PATH);
        core.disk.tell_something_changed();
    } else {
        delete_version_a(core);
    }
    taken_in_and_followed(core);
}

/// The file is back with a line above what was typed. The typed text is found where it is now, both to
/// be undone and to be made again.
#[test]
fn an_undo_outlives_a_file_that_went_and_came_back() {
    for by in [Author::Disk, AGENT] {
        let core = Core::over_version_a();
        let whole = core.add(A_PATH, WHOLE_FILE);
        core.type_one(edit_of(&whole, 1037..1037, "()"));
        let typed = core.text(A_PATH);

        version_a_goes(&core, by);
        core.disk.write(A_PATH, &format!("// one\n{typed}"));
        core.disk.tell_something_changed();
        taken_in_and_followed(&core);

        assert_eq!(core.undo().unwrap().group, GroupNumber(1));
        assert_eq!(core.text(A_PATH), format!("// one\n{VERSION_A}"));
        core.redo().unwrap();
        assert_eq!(core.text(A_PATH), format!("// one\n{typed}"));
    }
}

/// The person is told why once, and the next undo takes back what was typed before, here in another
/// file.
#[test]
fn an_undo_while_the_file_is_gone_is_refused_and_forgotten() {
    let core = Core::over_version_a();
    let notes = core.add(NOTES, WHOLE_FILE);
    let whole = core.add(A_PATH, WHOLE_FILE);
    core.type_one(edit_of(&notes, 0..0, "zero\n"));
    core.type_one(edit_of(&whole, 1037..1037, "("));
    version_a_goes(&core, Author::Disk);

    let refused = core.undo();
    let next = core.undo().unwrap();

    let gone = Refusal::NoSuchFile { file: file(A_PATH) };
    assert_eq!(refused, Err(DocumentsRefusal::Workspace(gone)));
    assert_eq!(next.group, GroupNumber(1));
    assert_eq!(core.undo(), Err(DocumentsRefusal::NothingToUndo));
}

/// Under unsaved edits a file is held also with a folder at its path, and a folder with nothing unsaved is
/// refused in the same words. So the refusal never costs an undo.
#[test]
fn an_undo_and_a_redo_refused_for_a_folder_are_kept_until_the_file_is_back() {
    let core = Core::over_version_a();
    let whole = core.add(A_PATH, WHOLE_FILE);
    let one = core.type_one(edit_of(&whole, 0..0, "// one\n"));
    core.type_one(edit_of(&whole, 1037..1037, "()"));
    let typed = core.text(A_PATH);
    let a_folder = || {
        Err(DocumentsRefusal::Workspace(Refusal::a_folder(&file(
            A_PATH,
        ))))
    };

    a_folder_replaces_version_a(&core);
    assert_eq!(core.undo(), a_folder());
    version_a_replaces_the_folder(&core);
    core.undo().unwrap();
    assert_eq!(core.text(A_PATH), format!("// one\n{VERSION_A}"));

    a_folder_replaces_version_a(&core);
    assert_eq!(core.redo(), a_folder());
    version_a_replaces_the_folder(&core);
    core.redo().unwrap();
    assert_eq!(core.text(A_PATH), typed);
    core.undo().unwrap();
    assert_eq!(core.undo().unwrap().group, one.group);
    assert_eq!(core.text(A_PATH), VERSION_A);
}

fn a_folder_replaces_version_a(core: &Core) {
    core.disk.delete(A_PATH);
    core.disk.write(&format!("{A_PATH}/a.rs"), "");
}

fn version_a_replaces_the_folder(core: &Core) {
    core.disk.delete(&format!("{A_PATH}/a.rs"));
    core.disk.write(A_PATH, VERSION_A);
}

/// Where the file was seen to go its block is lost, and the key is refused until the core has looked at
/// the file that is back and found the block. Where nobody saw it go, the key lands at once: the
/// disk's change is taken in first, and the block goes through it.
#[test]
fn a_key_in_part_of_a_file_lands_once_the_file_is_back_with_another_text() {
    for is_seen_to_go in [true, false] {
        let core = Core::over_version_a();
        let mut now = core.add(A_PATH, NOW);
        core.agent_types(A_PATH, &[(0..0, "")]);
        if is_seen_to_go {
            version_a_goes(&core, Author::Disk);
        } else {
            core.save();
            core.disk.delete(A_PATH);
        }
        core.disk.write(A_PATH, &format!("// one\n{VERSION_A}"));
        if is_seen_to_go {
            let block = now.number;
            let refused = core.type_in(vec![edit_of(&now, 51..51, "(")], InGroup::New);
            assert_eq!(
                refused.unwrap_err(),
                DocumentsRefusal::BlockNotShown { block }
            );
            core.disk.tell_something_changed();
            taken_in_and_followed(&core);
            now = core.blocks().remove(0);
        }

        let typed = core.type_one(edit_of(&now, 51..51, "("));

        let numbers: Vec<u64> = typed.made.iter().map(|(_, number)| number.get()).collect();
        assert_eq!(numbers, [3], "seen to go: {is_seen_to_go}");
        let with_the_key = [&VERSION_A[..1037], "(", &VERSION_A[1037..]].concat();
        assert_eq!(core.text(A_PATH), format!("// one\n{with_the_key}"));
        assert_eq!(core.block_texts(), [&with_the_key[986..1045]]);
    }
}

/// A file made where one went is the next text of it, as one that another program put there.
#[test]
fn the_groups_undone_in_a_file_made_again_stay() {
    let core = Core::over_version_a();
    let whole = core.add(A_PATH, WHOLE_FILE);
    core.type_one(edit_of(&whole, 1037..1037, "()"));
    core.undo().unwrap();
    delete_version_a(&core);
    core.make(A_PATH, &format!("// one\n{VERSION_A}"));
    core.follow();

    core.redo().unwrap();

    let typed = [&VERSION_A[..1037], "()", &VERSION_A[1037..]].concat();
    assert_eq!(core.text(A_PATH), format!("// one\n{typed}"));
}

// Saving

#[test]
fn save_document_saves_each_unsaved_file() {
    let core = Core::over_version_a();
    core.disk.write("saved.txt", "saved\n");
    let whole = core.add(A_PATH, WHOLE_FILE);
    let notes = core.add(NOTES, WHOLE_FILE);
    core.add("saved.txt", WHOLE_FILE);
    core.type_in(
        vec![edit_of(&whole, 1037..1037, "("), edit_of(&notes, 0..0, "x")],
        InGroup::New,
    )
    .unwrap();
    // The path of the notes becomes a folder's.
    core.disk.delete(NOTES);
    core.disk.write("notes.txt/a.txt", "a");

    let saved = core.save();

    let [first, second] = &saved[..] else {
        panic!("not two files: {saved:?}");
    };
    assert_eq!(first.file, file(A_PATH));
    let version = first.outcome.clone().unwrap();
    assert!(version.to_string().starts_with(B));
    assert_eq!(second.file, file(NOTES));
    assert!(second.outcome.is_err());
    assert_eq!(core.disk.read(A_PATH), Some(core.text(A_PATH)));
}

#[test]
fn nothing_is_saved_or_typed_once_the_workspace_is_closed() {
    let core = Core::over_version_a();
    let whole = core.add(A_PATH, WHOLE_FILE);
    core.add(NOTES, WHOLE_FILE);
    core.type_one(edit_of(&whole, 1037..1037, "("));
    let unsaved = Unsaved::Discard;
    close_workspace(&core.workspace, &CloseWorkspaceRequest { unsaved }).unwrap();

    let saved = save_document(&core.documents, &name("main"), PERSON);
    let typed = core.type_in(vec![edit_of(&whole, 0..0, "x")], InGroup::New);

    let closed = DocumentsRefusal::Workspace(Refusal::Closed);
    assert_eq!(saved, Err(closed.clone()));
    assert_eq!(typed, Err(closed.clone()));
    assert_eq!(core.undo(), Err(closed));
    assert_eq!(core.disk.read(A_PATH).as_deref(), Some(VERSION_A));
}

#[test]
fn a_file_with_several_blocks_is_saved_once_and_told_when_it_is_announced() {
    let core = Core::over_version_a();
    let now = core.add(A_PATH, NOW);
    core.add(A_PATH, AT);
    core.type_one(edit_of(&now, 0..0, "\n"));
    core.follow();

    let saved = core.save();
    let told = core.follow();
    let nothing_left = core.save();

    assert_eq!(saved.len(), 1);
    let expected = DocumentEvent::FileSaved {
        document: name("main"),
        file: file(A_PATH),
        version: saved[0].outcome.clone().unwrap(),
        author: PERSON,
    };
    assert_eq!(told, [expected]);
    assert_eq!(nothing_left, []);
}

// What is told

#[test]
fn follow_changes_tells_once_what_type_in_blocks_followed() {
    let core = Core::over_version_a();
    let now = core.add(A_PATH, NOW);
    core.add(A_PATH, AT);
    let typed = core.type_one(edit_of(&now, 58..58, "x"));
    let undone = core.undo().unwrap();
    let redone = core.redo().unwrap();
    let after = core.blocks();
    let events = core.announced.take();

    let first = told_after(&core.documents, &events);
    let second = told_after(&core.documents, &events);

    let replied = [typed.changes, undone.changes, redone.changes].concat();
    let told = replied
        .into_iter()
        .map(|change| DocumentEvent::BlockChanged {
            document: name("main"),
            change,
        });
    assert_eq!(first, told.collect::<Vec<_>>());
    assert_eq!(second, []);
    assert_eq!(core.blocks(), after);
}

/// The window read the whole file after the agent's change and before that was followed. What it
/// typed is measured after the change, and other windows hear of both all the same.
#[test]
fn a_change_the_window_had_read_already_is_told_before_what_it_typed() {
    let core = Core::over_version_a();
    let before = core.add(A_PATH, WHOLE_FILE);
    core.agent_types(A_PATH, &[(0..0, "// agent\n")]);
    let read = core.blocks().remove(0);
    core.type_one(edit_of(&read, 0..0, "// key\n"));

    let told = core.follow_in_main();
    let again = core.follow_in_main();

    let authors: Vec<Author> = told.iter().map(|change| change.author).collect();
    assert_eq!(authors, [AGENT, PERSON]);
    assert_eq!(told[0].old, before.version);
    assert_eq!(told[0].new, read.version);
    assert_eq!(
        after_edits(&before.text, &edits_of(&told, before.number)),
        core.text(A_PATH)
    );
    assert_eq!(again, []);
}

/// Text at the edge of the same lines in another document was typed outside of its block.
#[test]
fn another_document_with_the_same_block_is_told_too() {
    let core = Core::over_version_a();
    let now = core.add(A_PATH, NOW);
    core.add_to("beside", A_PATH, NOW);

    core.type_one(edit_of(&now, 58..58, "x"));
    let told = core.follow();

    let beside = document_text(&core.documents, &name("beside")).unwrap();
    assert_eq!(told.len(), 2);
    assert_eq!(beside.blocks[0].text, VERSION_A[LINES_OF_NOW]);
    assert_eq!(core.block_texts(), [format!("{}x", now.text)]);
}

#[test]
fn each_refusal_has_its_text() {
    let block = BlockNumber(2);
    let group = GroupNumber(3);
    let texts = [
        DocumentsRefusal::NoSuchBlock { block },
        DocumentsRefusal::BlockNotShown { block },
        DocumentsRefusal::OutsideTheBlock { block },
        DocumentsRefusal::GroupClosed { group },
        DocumentsRefusal::NothingToUndo,
        DocumentsRefusal::NothingToRedo,
    ]
    .map(|refusal| refusal.text());

    assert_eq!(
        texts,
        [
            "the document has no block 2.",
            "block 2 is not shown, so nothing can be typed in it.",
            "the edit reaches past the end of block 2.",
            "group 3 is closed: only the newest group can be added to.",
            "nothing to undo.",
            "nothing to redo.",
        ]
    );
}

// Edits measured before a finding

/// What a person types below `now`: a blank line and the function `later`, 24 bytes.
const LATER: &str = "\n    fn later(&self) {}\n";

/// Version A with the block of `now`, `later` typed at its end and divided off as block 2. The block given
/// is 1 as it was before that, with both functions in its 82 bytes.
fn read_before_the_split() -> (Core, BlockNow) {
    let core = Core::over_version_a();
    let now = core.add(A_PATH, NOW);
    core.type_one(edit_of(&now, 58..58, LATER));
    core.follow();
    let undivided = core.blocks().remove(0);
    core.settle();
    assert_eq!(undivided.text.len(), 82);
    assert_eq!(core.order(), [1, 2]);
    (core, undivided)
}

/// Version A with `later` at the end of `now`, and `put` in place of the bytes `range` of that.
fn with_later_and(range: Range<usize>, put: &str) -> String {
    let mut text = format!("{}{LATER}{}", &VERSION_A[..1044], &VERSION_A[1044..]);
    text.replace_range(range, put);
    text
}

#[test]
fn a_key_measured_before_a_split_lands_at_the_same_byte() {
    for (at, byte, block) in [(51, 1037, 0), (70, 1056, 1)] {
        let (core, undivided) = read_before_the_split();

        let typed = core.type_one(edit_of(&undivided, at..at, "x"));

        assert_eq!(core.text(A_PATH), with_later_and(byte..byte, "x"));
        assert!(core.block_texts()[block].contains('x'), "{at}");
        // The reply names the block as the request did.
        assert_eq!(typed.made.len(), 1);
        assert_eq!(typed.made[0].0, undivided.number);
    }
}

/// The byte where the two parts meet is the first of the lower one, and the end is the end of that.
#[test]
fn a_key_where_the_parts_meet_is_in_the_lower_one() {
    for (at, place) in [(59, 0), (82, 23)] {
        let (core, undivided) = read_before_the_split();
        let later = core.blocks().remove(1);

        core.type_one(edit_of(&undivided, at..at, "x"));

        let mut expected = later.text;
        expected.insert(place, 'x');
        assert_eq!(core.block_texts()[1], expected);
    }
}

#[test]
fn a_delete_over_the_cut_is_one_change() {
    let (core, undivided) = read_before_the_split();
    let before = core.blocks();

    let typed = core.type_one(edit_of(&undivided, 50..70, ""));

    assert_eq!(core.text(A_PATH), with_later_and(1036..1056, ""));
    let [(block, number)] = typed.made[..] else {
        panic!("one number: {:?}", typed.made)
    };
    assert_eq!(block, undivided.number);
    let own: Vec<BlockChange> = typed
        .changes
        .into_iter()
        .filter(|change| change.number == number)
        .collect();
    let taken = |range| BlockEdit {
        range,
        text: String::new(),
    };
    assert_eq!(edits_of(&own, BlockNumber(1)), [taken(50..59)]);
    assert_eq!(edits_of(&own, BlockNumber(2)), [taken(0..11)]);

    core.undo().unwrap();
    let texts: Vec<String> = before.into_iter().map(|block| block.text).collect();
    assert_eq!(core.block_texts(), texts);
}

#[test]
fn a_text_put_over_the_cut_goes_in_at_the_first_part() {
    let (core, undivided) = read_before_the_split();

    core.type_one(edit_of(&undivided, 50..70, "x"));

    assert_eq!(core.text(A_PATH), with_later_and(1036..1056, "x"));
    assert!(core.block_texts()[0].ends_with("self.timx"));
}

/// An agent's line where the two parts meet is in neither block. It is inside the range all the same.
#[test]
fn an_edit_over_the_cut_is_refused_once_a_text_was_put_there() {
    let (core, undivided) = read_before_the_split();
    core.agent_types(A_PATH, &[(1045..1045, "    // here\n")]);
    core.follow();
    let text = core.text(A_PATH);

    for put in ["", "x"] {
        let typed = core.type_in(vec![edit_of(&undivided, 50..70, put)], InGroup::New);
        assert_eq!(typed, Err(text_changed(A_PATH)));
    }
    assert_eq!(core.text(A_PATH), text);
}

#[test]
fn a_key_in_a_block_that_went_lands_where_it_was() {
    let (core, _) = read_before_the_split();
    let later = core.blocks().remove(1);
    core.undo().unwrap();
    core.follow();
    core.settle();
    assert_eq!(core.order(), [1]);

    let typed = core.type_one(edit_of(&later, 5..5, "x"));

    let expected = format!("{}x{}", &VERSION_A[..1044], &VERSION_A[1044..]);
    assert_eq!(core.text(A_PATH), expected);
    assert_eq!(core.block_texts(), [format!("{}x", &VERSION_A[986..1044])]);
    assert_eq!(typed.made[0].0, later.number);
}

/// The text of `later` is cleared and its line is left, as `c c` does it. The block goes at once, and its
/// line is one of block 1 from then on. The next key still names it.
#[test]
fn a_key_after_the_text_of_a_block_was_cleared_lands_on_its_line() {
    let (core, _) = read_before_the_split();
    let later = core.blocks().remove(1);
    core.type_one(edit_of(&later, 0..22, ""));
    core.follow();
    let cleared = core.blocks().remove(1);
    core.settle();
    assert_eq!((cleared.text.as_str(), core.order()), ("\n", vec![1]));

    core.type_one(edit_of(&cleared, 0..0, "x"));

    assert_eq!(core.text(A_PATH), with_later_and(1045..1067, "x"));
    assert_eq!(core.block_texts()[0].len(), 61);

    // So does one from before it was cleared, behind what came in the place of its byte.
    core.type_one(edit_of(&later, 4..4, "y"));
    assert_eq!(core.text(A_PATH), with_later_and(1045..1067, "xy"));
}

/// The blank line below `now` is in its block until a checkout, which is a guess: then the block is the
/// lines of its node and no more.
#[test]
fn a_key_in_bytes_no_block_holds_is_refused_as_text_changed() {
    let core = Core::over_version_a();
    let now = core.add(A_PATH, NOW);
    core.type_one(edit_of(&now, 58..58, "\n"));
    core.follow();
    let with_the_line = core.blocks().remove(0);
    core.checkout(&format!("// one\n{}", core.text(A_PATH)));
    let text = core.text(A_PATH);
    assert_eq!(core.block_texts(), [now.text.as_str()]);

    for range in [59..59, 58..59, 50..59] {
        let typed = core.type_in(vec![edit_of(&with_the_line, range, "x")], InGroup::New);
        assert_eq!(typed, Err(text_changed(A_PATH)));
    }
    assert_eq!(core.text(A_PATH), text);

    core.type_one(edit_of(&with_the_line, 51..51, "x"));
    assert_eq!(core.block_texts()[0].find('x'), Some(51));
}

/// 59 is where the two parts meet, and strictly inside `50..70` of the text that both edits name.
#[test]
fn two_edits_that_overlap_as_they_were_typed_are_refused_over_the_cut_too() {
    let (core, undivided) = read_before_the_split();
    let text = core.text(A_PATH);

    let edits = vec![
        edit_of(&undivided, 50..70, "R"),
        edit_of(&undivided, 59..59, "P"),
    ];
    let typed = core.type_in(edits, InGroup::New);

    let overlap = Refusal::EditsOverlap { file: file(A_PATH) };
    assert_eq!(typed, Err(DocumentsRefusal::Workspace(overlap)));
    assert_eq!(core.text(A_PATH), text);
}

/// Two findings and two changes since the text was read: the edit goes through each, in the block that
/// holds it then.
#[test]
fn a_key_goes_through_findings_and_changes_in_turn() {
    let (core, undivided) = read_before_the_split();
    let later = core.blocks().remove(1);
    core.type_one(edit_of(&later, 0..0, "    fn more(&self) {}\n\n"));
    core.follow();
    core.settle();
    // The part with the stored label keeps the number.
    assert_eq!(core.order(), [1, 3, 2]);
    let third = core.blocks().remove(1);
    core.type_one(edit_of(&third, 0..0, "    /// é\n"));
    core.follow();

    // Both name the place after `late`, and the second goes behind the first.
    core.type_one(edit_of(&undivided, 70..70, "x"));
    core.type_one(edit_of(&later, 11..11, "y"));

    let expected = "    fn latexyr(&self) {}\n";
    assert_eq!(core.block_texts()[2], expected);
}

/// A finding is one of the 256 steps too: the change that `later` came with, the finding that divided it
/// off, and 254 keys.
#[test]
fn a_finding_counts_among_the_256_steps() {
    let core = Core::over_version_a();
    let now = core.add(A_PATH, NOW);
    core.type_one(edit_of(&now, 58..58, LATER));
    core.follow();
    core.settle();
    for _ in 0..254 {
        let block = core.blocks().remove(0);
        core.type_one(edit_of(&block, 0..0, " "));
    }

    let key = || vec![edit_of(&now, 51..51, "x")];
    let of_the_oldest = core.type_in(key(), InGroup::New);
    let of_the_one_before = core.type_in(key(), InGroup::New);

    assert!(of_the_oldest.is_ok());
    assert_eq!(of_the_one_before, Err(text_changed(A_PATH)));
}

#[test]
fn redo_brings_the_block_back() {
    for settled_between in [true, false] {
        let (core, _) = read_before_the_split();
        let typed = core.block_texts();

        core.undo().unwrap();
        if settled_between {
            core.follow();
            core.settle();
            assert_eq!(core.order(), [1]);
        }
        core.redo().unwrap();

        let in_the_blocks: String = core.block_texts().concat();
        assert_eq!(in_the_blocks, typed.concat(), "never outside all blocks");
        core.follow();
        core.settle();
        let number = if settled_between { 3 } else { 2 };
        assert_eq!(core.order(), [1, number]);
        assert_eq!(core.block_texts(), typed);
    }
}

/// Block 2 went when its text was cleared, so the text comes back at the end of the block above.
#[test]
fn an_undo_after_a_block_went_puts_its_text_in_the_block_above() {
    let (core, _) = read_before_the_split();
    let typed = core.block_texts();
    core.type_one(edit_of(&core.blocks()[1], 0..22, ""));
    core.follow();
    core.settle();
    assert_eq!(core.order(), [1]);

    core.undo().unwrap();

    assert_eq!(core.block_texts(), [typed.concat()]);
    core.follow();
    core.settle();
    assert_eq!(core.order(), [1, 3]);
    assert_eq!(core.block_texts(), typed);
}

// The properties

/// The file of the properties: `b` is the block of its middle lines, and `c` touches it.
const SMALL_PATH: &str = "src/small.rs";
const SMALL_TEXT: &str = "fn a() {}\nfn b() {\n    1;\n}\nfn c() {}\nfn d() {}\n";

/// What the properties type: nothing (a delete), plain text, line ends, and a long character.
const PIECES: [&str; 6] = ["", "x", "\n", "one\ntwo", "é", "\n\n"];

/// Where in a text an edit is. The edges come up often, as two blocks touch there.
#[derive(Clone, Debug)]
enum Spot {
    Start,
    End,
    All,
    Between(Index, Index),
}

impl Spot {
    /// The spot as a range of `text`, on character boundaries.
    fn in_text(&self, text: &str) -> Range<usize> {
        let boundaries: Vec<usize> = (0..=text.len())
            .filter(|at| text.is_char_boundary(*at))
            .collect();
        match self {
            Spot::Start => 0..0,
            Spot::End => text.len()..text.len(),
            Spot::All => 0..text.len(),
            Spot::Between(one, other) => {
                let (one, other) = (*one.get(&boundaries), *other.get(&boundaries));
                one.min(other)..one.max(other)
            }
        }
    }
}

#[derive(Clone, Copy, Debug)]
enum Edge {
    Start,
    End,
}

fn spot() -> impl Strategy<Value = Spot> {
    prop_oneof![
        1 => Just(Spot::Start),
        1 => Just(Spot::End),
        1 => Just(Spot::All),
        3 => (any::<Index>(), any::<Index>()).prop_map(|(one, other)| Spot::Between(one, other)),
    ]
}

/// An edit in one of the two blocks: 0 is `b`, and 1 is `c`.
type InABlock = (usize, Spot, &'static str);

fn in_a_block() -> impl Strategy<Value = InABlock> {
    (0..2_usize, spot(), select(&PIECES[..]))
}

/// One step of the first property. A window is 0 or 1.
#[derive(Clone, Debug)]
enum Step {
    Type {
        window: usize,
        edits: Vec<InABlock>,
        in_a_new_group: bool,
    },
    Undo(usize),
    Redo(usize),
    /// An agent puts texts in place of ranges of the whole file.
    Agent(Vec<(Spot, &'static str)>),
    /// An agent puts a text exactly where a block starts or ends.
    AgentAtAnEdge {
        block: usize,
        edge: Edge,
        text: &'static str,
    },
    /// What was announced is followed, and told to the watcher. For a window it waits.
    Follow,
    /// The window takes in all that waits for it. Until then it types in an older version.
    Read(usize),
}

fn step() -> impl Strategy<Value = Step> {
    let typing = (
        0..2_usize,
        prop::collection::vec(in_a_block(), 1..4),
        any::<bool>(),
    );
    let agent = prop::collection::vec((spot(), select(&PIECES[..])), 1..3);
    let at_an_edge = (
        0..2_usize,
        select(&[Edge::Start, Edge::End][..]),
        select(&PIECES[1..]),
    );
    prop_oneof![
        6 => typing.prop_map(|(window, edits, in_a_new_group)| Step::Type {
            window,
            edits,
            in_a_new_group,
        }),
        2 => (0..2_usize).prop_map(Step::Undo),
        2 => (0..2_usize).prop_map(Step::Redo),
        1 => agent.prop_map(Step::Agent),
        3 => at_an_edge.prop_map(|(block, edge, text)| Step::AgentAtAnEdge { block, edge, text }),
        4 => Just(Step::Follow),
        3 => (0..2_usize).prop_map(Step::Read),
    ]
}

/// A watcher's own copy of the two blocks, which only what it is told brings up to date.
#[derive(Clone)]
struct Copy {
    blocks: [CopiedBlock; 2],
    /// The group that the window's last typing is in.
    group: InGroup,
    /// What was told and is not taken in yet.
    waiting: Vec<BlockChange>,
}

#[derive(Clone)]
struct CopiedBlock {
    number: BlockNumber,
    text: String,
    version: Version,
    lines: (usize, usize),
    /// The last change that is in the copy, which the window names in what it types.
    last_change: LastChange,
}

impl Copy {
    fn of(blocks: &[BlockNow]) -> Copy {
        let [b, c] = blocks else { panic!("two blocks") };
        Copy {
            blocks: [b, c].map(|block| CopiedBlock {
                number: block.number,
                text: block.text.clone(),
                version: block.version,
                lines: block.lines,
                last_change: block.last_change,
            }),
            group: InGroup::New,
            waiting: Vec::new(),
        }
    }

    /// Takes in all that waits.
    fn read(&mut self) {
        let waiting = std::mem::take(&mut self.waiting);
        self.take(&waiting);
    }

    /// Applies each change that is the next one of its block's copy.
    fn take(&mut self, changes: &[BlockChange]) {
        for change in changes {
            let mut blocks = self.blocks.iter_mut();
            let copied = blocks.find(|block| block.number == change.block).unwrap();
            if change.number == copied.last_change.next() {
                assert_eq!(change.old, copied.version);
                copied.text = after_edits(&copied.text, &change.edits);
                copied.version = change.new;
                copied.lines = change.lines;
                copied.last_change = LastChange::Numbered(change.number);
            }
        }
    }

    /// The edits as ranges of the copy's texts. Those that reach into one before are left out.
    fn edits(&self, edits: &[InABlock]) -> Vec<BlockTextEdit> {
        let measured = edits.iter().map(|(block, spot, text)| {
            let copied = &self.blocks[*block];
            let range = spot.in_text(&copied.text);
            BlockTextEdit {
                last_change: copied.last_change,
                ..edit(copied.number, &copied.version.to_string(), range, text)
            }
        });
        measured.fold(Vec::new(), |mut apart, edit| {
            let in_the_way = apart
                .iter()
                .filter(|before: &&BlockTextEdit| before.block == edit.block)
                .any(|before| reach_into_each_other(&before.range, &edit.range));
            if !in_the_way {
                apart.push(edit);
            }
            apart
        })
    }

    /// The texts of the blocks once `edits`, all measured in the copy, are made.
    fn with(&self, edits: &[BlockTextEdit]) -> [String; 2] {
        self.blocks.clone().map(|copied| {
            let mut of_the_block: Vec<&BlockTextEdit> = edits
                .iter()
                .filter(|edit| edit.block == copied.number)
                .collect();
            of_the_block.sort_by_key(|edit| (edit.range.start, edit.range.end));
            let made = of_the_block.iter().rev();
            made.fold(copied.text, |mut text, edit| {
                text.replace_range(edit.range.clone(), &edit.text);
                text
            })
        })
    }

    fn is_like(&self, blocks: &[BlockNow]) -> bool {
        self.blocks.iter().zip(blocks).all(|(copied, block)| {
            block.state == BlockState::Shown
                && copied.text == block.text
                && copied.version == block.version
                && copied.lines == block.lines
        })
    }
}

/// Whether two ranges share a byte, or a point of one is strictly inside the other.
fn reach_into_each_other(one: &Range<usize>, other: &Range<usize>) -> bool {
    one.start < other.end && other.start < one.end
}

/// The blocks `b` and `c` of the small file in `main`. `c` is added first when `the_lower_first`,
/// and is still the second of the two given.
fn two_touching_blocks(core: &Core, the_lower_first: bool) -> [BlockNow; 2] {
    let add = |first_line| core.add_function(SMALL_PATH, first_line);
    if the_lower_first {
        let c = add("fn c() {}");
        [add("fn b() {"), c]
    } else {
        ["fn b() {", "fn c() {}"].map(add)
    }
}

/// The blocks as they are now, in the order of `blocks`.
fn as_they_are(core: &Core, blocks: &[BlockNow; 2]) -> [BlockNow; 2] {
    let now = core.blocks();
    blocks.clone().map(|wanted| {
        let found = now.iter().find(|block| block.number == wanted.number);
        found.unwrap().clone()
    })
}

/// The agent's edits, those left out that reach into one before.
fn agent_edits(core: &Core, edits: &[(Spot, &'static str)]) {
    let text = core.text(SMALL_PATH);
    let measured = edits.iter().map(|(spot, put)| (spot.in_text(&text), *put));
    let apart = measured.fold(Vec::new(), |mut apart: Vec<(Range<usize>, &str)>, edit| {
        if !apart
            .iter()
            .any(|before| reach_into_each_other(&before.0, &edit.0))
        {
            apart.push(edit);
        }
        apart
    });
    core.agent_types(SMALL_PATH, &apart);
}

/// The agent puts `text` exactly where `block` starts or ends, also when the block has changes to
/// follow.
fn agent_types_at_an_edge(core: &Core, block: &BlockNow, edge: Edge, text: &str) {
    assert_eq!(block.state, BlockState::Shown);
    let whole = core.text(SMALL_PATH);
    let place = places_of(&whole, block).remove(0);
    let at = match edge {
        Edge::Start => place.start,
        Edge::End => place.end,
    };
    core.agent_types(SMALL_PATH, &[(at..at, text)]);
}

/// The person types in `window`. When its copy had every change, the texts are exactly what it
/// asked for: a text at the byte the blocks share is in the block it was typed in.
fn type_in_a_window(core: &Core, window: &mut Copy, edits: &[InABlock], new: bool) {
    let edits = window.edits(edits);
    let expected = window.with(&edits);
    let group = if new { InGroup::New } else { window.group };
    // Refused when a change since is in the way, or the group is closed.
    let Ok(typed) = core.type_in(edits.clone(), group) else {
        return;
    };
    let last_change = window.blocks[0].last_change;
    window.group = InGroup::Numbered(typed.group);
    for copied in &window.blocks {
        assert_eq!(
            texts_put_in(&typed, copied.number),
            texts_of(&edits, copied.number)
        );
    }
    window.take(&typed.changes);
    // The reply starts right after the change that was named, also when the version came back since.
    assert_eq!(typed.changes[0].number, last_change.next());
    assert!(window.is_like(&blocks_in_order(core, window)));
    if typed.changes.len() == 2 {
        assert_eq!(window.blocks.clone().map(|block| block.text), expected);
    }
}

/// The texts that the request's own change put in the block, from the top.
fn texts_put_in(typed: &Typed, block: BlockNumber) -> Vec<String> {
    let Some((_, own)) = typed.made.iter().find(|(made_in, _)| *made_in == block) else {
        return Vec::new();
    };
    let changes = typed.changes.iter();
    let own = changes.filter(|change| change.block == block && change.number == *own);
    own.flat_map(|change| change.edits.iter().map(|edit| edit.text.clone()))
        .collect()
}

/// The texts that `edits` put in the block, from the top.
fn texts_of(edits: &[BlockTextEdit], block: BlockNumber) -> Vec<String> {
    let of_the_block = edits.iter().filter(|edit| edit.block == block);
    let mut of_the_block: Vec<&BlockTextEdit> = of_the_block.collect();
    of_the_block.sort_by_key(|edit| (edit.range.start, edit.range.end));
    of_the_block.iter().map(|edit| edit.text.clone()).collect()
}

/// The blocks as they are now, in the order of the window's.
fn blocks_in_order(core: &Core, window: &Copy) -> Vec<BlockNow> {
    let now = core.blocks();
    let in_order = window.blocks.iter().map(|copied| {
        let mut now = now.iter();
        now.find(|block| block.number == copied.number)
            .unwrap()
            .clone()
    });
    in_order.collect()
}

proptest! {
    #![proptest_config(Config {
        rng_seed: RngSeed::Fixed(20_261_226),
        failure_persistence: None,
        ..Config::default()
    })]

    /// Two windows type, undo and redo in two blocks that touch, often in a version that is no
    /// longer the latest, and an agent types in the file, often where a block starts or ends.
    ///
    /// What is typed is in the block it was typed in, and the reply alone brings the window to now.
    /// A copy that is brought up to date by the changes told, and by nothing else, is the document.
    #[test]
    fn the_changes_told_make_a_copy_the_document(
        steps in prop::collection::vec(step(), 1..24),
        the_lower_first in any::<bool>(),
    ) {
        let core = Core::over(SMALL_PATH, SMALL_TEXT);
        let blocks = two_touching_blocks(&core, the_lower_first);
        let mut watcher = Copy::of(&blocks);
        let mut windows = [watcher.clone(), watcher.clone()];
        let last = [Step::Follow, Step::Read(0), Step::Read(1)];
        for step in steps.iter().chain(&last) {
            match step {
                Step::Type { window, edits, in_a_new_group } => {
                    type_in_a_window(&core, &mut windows[*window], edits, *in_a_new_group);
                }
                Step::Undo(window) => {
                    if let Ok(undone) = core.undo() {
                        windows[*window].take(&undone.changes);
                    }
                }
                Step::Redo(window) => {
                    if let Ok(redone) = core.redo() {
                        windows[*window].take(&redone.changes);
                    }
                }
                Step::Agent(edits) => agent_edits(&core, edits),
                Step::AgentAtAnEdge { block, edge, text } => {
                    let block = &as_they_are(&core, &blocks)[*block];
                    agent_types_at_an_edge(&core, block, *edge, text);
                }
                Step::Follow => {
                    let told = core.follow_in_main();
                    watcher.take(&told);
                    prop_assert!(watcher.is_like(&as_they_are(&core, &blocks)));
                    for window in &mut windows {
                        window.waiting.extend(told.clone());
                    }
                }
                Step::Read(window) => windows[*window].read(),
            }
            let [b, c] = &as_they_are(&core, &blocks);
            if b.state == BlockState::Shown && c.state == BlockState::Shown {
                prop_assert!(one_above_the_other(&core.text(SMALL_PATH), b, c));
            }
        }
        let now = as_they_are(&core, &blocks);
        prop_assert!(windows.iter().all(|window| window.is_like(&now)));
    }

    /// With nobody else at work, undo and redo lead back through the very texts there were, in each
    /// block, however often.
    #[test]
    fn undo_and_redo_go_back_and_forth_through_the_texts_of_each_block(
        requests in prop::collection::vec(
            (prop::collection::vec(in_a_block(), 1..4), any::<bool>()),
            1..8,
        ),
        the_lower_first in any::<bool>(),
    ) {
        let core = Core::over(SMALL_PATH, SMALL_TEXT);
        let blocks = two_touching_blocks(&core, the_lower_first);
        let mut window = Copy::of(&blocks);
        let texts = |core: &Core| as_they_are(core, &blocks).map(|block| block.text);
        // The texts before the first group, and after each.
        let mut after_each = vec![texts(&core)];
        for (edits, in_a_new_group) in &requests {
            if !in_a_new_group && after_each.len() > 1 {
                after_each.pop();
            }
            type_in_a_window(&core, &mut window, edits, *in_a_new_group);
            after_each.push(texts(&core));
        }

        for _ in 0..2 {
            for expected in after_each.iter().rev().skip(1) {
                core.undo().unwrap();
                prop_assert_eq!(&texts(&core), expected);
            }
            prop_assert_eq!(core.undo(), Err(DocumentsRefusal::NothingToUndo));
            for expected in after_each.iter().skip(1) {
                core.redo().unwrap();
                prop_assert_eq!(&texts(&core), expected);
            }
        }
    }
}

// The property of edits measured before findings

/// What is typed in the blocks `at` and `now` of version A. Most of it leaves the file parsed.
const TYPED: [&str; 8] = [
    "",
    " ",
    "\n",
    "x",
    LATER,
    "    /// é\n",
    "    fn more(&self) {}",
    "}\n    fn last(&self) {\n",
];

/// Something that happens to version A and its blocks.
#[derive(Clone, Debug)]
enum Happens {
    /// A person types in blocks as an earlier reading gave them.
    Typed {
        reading: Index,
        edits: Vec<(Index, Spot, &'static str)>,
    },
    Undone,
    Redone,
    /// An agent puts a text in place of a range of the file, exactly.
    PutByAnAgent(Spot, &'static str),
    /// An agent replaces a function, which is a guess.
    Replaced {
        function: &'static str,
        text: &'static str,
    },
    CheckedOut(&'static str),
}

fn happens() -> impl Strategy<Value = Happens> {
    let edit = || (any::<Index>(), spot(), select(&TYPED[..]));
    let typed = (any::<Index>(), prop::collection::vec(edit(), 1..4));
    let with_a_line_above =
        "fn now(&self) -> SystemTime {\n        // Above.\n        self.time\n    }";
    let with_another_body =
        "fn now(&self) {\n        let seen = self.timed(1);\n        seen\n    }";
    let replaced = select(vec![
        ("fn now(", NOW_REWRITTEN),
        ("fn now(", NOW_AS_IT_WAS),
        ("fn now(", "fn now(&self) {}\n\n    fn then(&self) {}"),
        ("fn now(", with_a_line_above),
        ("fn now(", with_another_body),
        ("pub fn at(", AT_RENAMED),
    ]);
    let checked_out: Vec<&'static str> = vec![VERSION_A, &VERSION_D, &SWAPPED];
    prop_oneof![
        8 => typed.prop_map(|(reading, edits)| Happens::Typed { reading, edits }),
        2 => Just(Happens::Undone),
        1 => Just(Happens::Redone),
        2 => (spot(), select(&TYPED[..])).prop_map(|(at, text)| Happens::PutByAnAgent(at, text)),
        1 => replaced.prop_map(|(function, text)| Happens::Replaced { function, text }),
        1 => select(checked_out).prop_map(Happens::CheckedOut),
    ]
}

/// Version A with `at` and `now` each in the place of the other.
static SWAPPED: LazyLock<String> = LazyLock::new(|| {
    let at = "pub fn at(time: SystemTime) -> Self {\n        Self { time }\n    }";
    VERSION_A
        .replacen(at, "AT", 1)
        .replacen(NOW_AS_IT_WAS, at, 1)
        .replacen("AT", NOW_AS_IT_WAS, 1)
});

/// The blocks and their file as they were read at one time.
struct Reading {
    blocks: Vec<BlockNow>,
    text: String,
    /// The file's own last change. That of a lost block is an older one.
    last_change: LastChange,
}

impl Reading {
    fn of(core: &Core) -> Reading {
        let now = core.now(A_PATH);
        Reading {
            blocks: core.blocks(),
            text: now.text,
            last_change: now.last_change,
        }
    }

    /// The edits in the blocks of this reading, each with its range in the file's text then. Those that
    /// reach into one before are left out, and those in a block whose place its text does not tell.
    fn edits(&self, edits: &[(Index, Spot, &'static str)]) -> Vec<(BlockTextEdit, Range<usize>)> {
        let measured = edits.iter().filter_map(|(block, spot, text)| {
            let shown = self.blocks.iter().filter(|block| !block.text.is_empty());
            let shown: Vec<&BlockNow> = shown.collect();
            let block = (!shown.is_empty()).then(|| *block.get(&shown))?;
            let [place] = &places_of(&self.text, block)[..] else {
                return None;
            };
            let range = spot.in_text(&block.text);
            let in_the_file = place.start + range.start..place.start + range.end;
            Some((edit_of(block, range, text), in_the_file))
        });
        measured.fold(Vec::new(), |mut apart, edit| {
            if !apart
                .iter()
                .any(|(_, before)| reach_into_each_other(before, &edit.1) || *before == edit.1)
            {
                apart.push(edit);
            }
            apart
        })
    }

    /// The changes to the file since this reading, as the workspace keeps them.
    fn changes_since(&self, core: &Core) -> Vec<ChangeMade> {
        let request = ChangesAfterRequest {
            file: file(A_PATH),
            after: self.last_change,
        };
        changes_after(&core.workspace, &request).unwrap().changes
    }

    /// The last finding that moved an edge, which every block has the number of. `None` without a block.
    fn finding(&self) -> Option<FindingNumber> {
        self.blocks.first().map(|block| block.finding)
    }

    /// The blocks that hold one of `places` or touch it, with their bytes in the file. `None` when it is not
    /// known where each block shown is, as one has no text or has it twice on a line.
    fn blocks_reaching(
        &self,
        places: &BTreeSet<usize>,
    ) -> Option<Vec<(BlockNumber, Range<usize>)>> {
        let (first, last) = (places.first()?, places.last()?);
        let shown = self.blocks.iter();
        let shown = shown.filter(|block| block.state == BlockState::Shown);
        let located = shown.map(|block| match &places_of(&self.text, block)[..] {
            [place] if !place.is_empty() => Some((block.number, place.clone())),
            _ => None,
        });
        let mut located: Vec<(BlockNumber, Range<usize>)> = located.collect::<Option<_>>()?;
        located.retain(|(_, block)| block.start <= *last && *first <= block.end);
        Some(located)
    }
}

/// Where bytes of an earlier text are, as the workspace's own history has it.
#[derive(Clone)]
struct Traced {
    /// Those of the bytes that are still there.
    bytes: BTreeSet<usize>,
    /// How many there were.
    length: usize,
    /// Where a text put at the first of them may go: before what others put there, or after it.
    places: BTreeSet<usize>,
    /// Whether an edit took one of the bytes or was made between two of them, also one that put nothing
    /// there and one that was undone since. The edit may be refused then.
    touched: bool,
}

impl Traced {
    fn starting_at(range: &Range<usize>) -> Traced {
        Traced {
            bytes: range.clone().collect(),
            length: range.len(),
            places: BTreeSet::from([range.start]),
            touched: false,
        }
    }

    fn through(self, edit: &Edit) -> Traced {
        let (replaced, put) = (edit.replaced(), edit.inserted().len());
        let moved = |at: usize| at - replaced.len() + put;
        let is_there = |at: &usize| !replaced.contains(at);
        let ends = self.bytes.first().zip(self.bytes.last());
        let is_between =
            ends.is_some_and(|(first, last)| *first < replaced.start && replaced.start <= *last);
        let places_after = |at: usize| match at {
            at if at < replaced.start => at..=at,
            at if at <= replaced.end => replaced.start..=replaced.start + put,
            at => moved(at)..=moved(at),
        };
        Traced {
            touched: self.touched || is_between || !self.bytes.iter().all(is_there),
            length: self.length,
            places: self.places.into_iter().flat_map(places_after).collect(),
            bytes: self
                .bytes
                .into_iter()
                .filter(is_there)
                .map(|at| if at < replaced.start { at } else { moved(at) })
                .collect(),
        }
    }

    /// The bytes as a range, or each place that they may be at when there are none.
    fn ranges(&self) -> Vec<Range<usize>> {
        match self.bytes.first().zip(self.bytes.last()) {
            Some((first, last)) => std::iter::once(*first..last + 1).collect(),
            None => self.places.iter().map(|place| *place..*place).collect(),
        }
    }

    /// Whether all the bytes are there, with nothing between them.
    fn is_in_one_piece(&self) -> bool {
        let ends = self.bytes.first().zip(self.bytes.last());
        let spanned = ends.map_or(0, |(first, last)| last + 1 - first);
        self.bytes.len() == self.length && spanned == self.length
    }
}

/// The bytes that `edits`, from the top down, took out, and the texts they put in, all by their places in
/// the text before them.
fn taken_and_put(edits: &[Edit]) -> (BTreeSet<usize>, Vec<(usize, String)>) {
    let mut taken = BTreeSet::new();
    let mut put = Vec::new();
    let (mut put_in, mut taken_out) = (0, 0);
    for edit in edits {
        let (range, text) = (edit.replaced(), edit.inserted());
        let start = range.start + taken_out - put_in;
        taken.extend(start..start + range.len());
        if !text.is_empty() {
            put.push((start, text.to_string()));
        }
        put_in += text.len();
        taken_out += range.len();
    }
    (taken, put)
}

/// Types `edits` in the blocks of `reading`, and holds what that did against the workspace's history: each
/// edit is at the bytes it was measured at, or nothing was typed. It is refused only when one of those was
/// touched since, or a guess came between, after which a block may have let go of them.
fn type_as_read(
    core: &Core,
    readings: &[Reading],
    reading: &Reading,
    edits: &[(Index, Spot, &'static str)],
) {
    let edits = reading.edits(edits);
    if edits.is_empty() {
        return;
    }
    let since = reading.changes_since(core);
    let mut in_between = since.iter().flat_map(|change| &change.edits);
    let followed: Vec<Followed> = edits
        .iter()
        .map(|(_, range)| Followed::since(readings, range, &since))
        .collect();
    let traced = || followed.iter().map(|followed| &followed.traced);
    let was_guessed = in_between.any(|edit| matches!(edit, Edit::Guessed { .. }));
    let before = core.text(A_PATH);
    let asked: Vec<BlockTextEdit> = edits.iter().map(|(edit, _)| edit.clone()).collect();

    let typed = match core.type_in(asked.clone(), InGroup::New) {
        Ok(typed) => typed,
        Err(refusal) => {
            let was_touched = traced().any(|traced| traced.touched);
            assert!(was_guessed || was_touched, "{refusal:?} for {asked:?}");
            let last = readings.last().unwrap();
            let an_edge_moved = last.blocks.iter().any(|it| it.finding != asked[0].finding);
            let may_have_lost_lines = followed.iter().any(|it| it.may_have_lost_them);
            assert!(
                refusal != text_changed(A_PATH)
                    || was_touched
                    || an_edge_moved
                    || may_have_lost_lines,
                "{asked:?} is refused, whose lines were kept"
            );
            assert_eq!(core.text(A_PATH), before);
            return;
        }
    };

    for (edit, followed) in asked.iter().zip(&followed) {
        assert!(!followed.lost_its_lines, "{edit:?} was made after a guess");
    }
    let now = reading.changes_since(core);
    assert_eq!(now.len(), since.len() + 1, "one change");
    let (taken, put) = taken_and_put(&now[since.len()].edits);
    let meant: BTreeSet<usize> = traced().flat_map(|it| it.bytes.clone()).collect();
    assert_eq!(taken, meant);
    assert!(traced().all(Traced::is_in_one_piece));
    let texts: Vec<(&str, &BTreeSet<usize>)> = asked
        .iter()
        .zip(traced())
        .filter(|(edit, _)| !edit.text.is_empty())
        .map(|(edit, traced)| (edit.text.as_str(), &traced.places))
        .collect();
    assert!(
        are_each_at_their_place(&texts, &put),
        "{texts:?} are at {put:?}"
    );
    assert_texts_are_in_blocks(&typed, &asked, &followed, readings.last().unwrap());
}

/// Checks that each text of `asked` was put in a block, and in the one it was typed in when no edge moved
/// between that and `just_before`. After a guess that touched its block it is in that one still.
fn assert_texts_are_in_blocks(
    typed: &Typed,
    asked: &[BlockTextEdit],
    followed: &[Followed],
    just_before: &Reading,
) {
    let own = typed.made[0].1;
    let texts_in_blocks: Vec<(BlockNumber, &str)> = typed
        .changes
        .iter()
        .filter(|change| change.number == own)
        .flat_map(|change| change.edits.iter().map(|edit| (change.block, &*edit.text)))
        .filter(|(_, text)| !text.is_empty())
        .collect();
    let with_a_text = asked.iter().zip(followed);
    let with_a_text: Vec<_> = with_a_text
        .filter(|(edit, _)| !edit.text.is_empty())
        .collect();
    assert_eq!(
        texts_in_blocks.len(),
        with_a_text.len(),
        "each text is in a block"
    );
    for (edit, followed) in with_a_text {
        let is_in_one_of = |blocks: &[BlockNumber]| {
            let mut texts = texts_in_blocks.iter();
            texts.any(|(block, text)| *text == edit.text && blocks.contains(block))
        };
        let no_edge_moved = just_before.finding() == Some(edit.finding);
        assert!(
            !no_edge_moved || is_in_one_of(&[edit.block]),
            "{edit:?} is in {texts_in_blocks:?}"
        );
        for blocks in &followed.in_blocks_at_guesses {
            assert!(
                is_in_one_of(blocks),
                "{edit:?} left {blocks:?} after a guess, and is in {texts_in_blocks:?}"
            );
        }
    }
}

/// Where the bytes of an earlier text are after some changes, as the workspace's own history has it, and what
/// the guesses among the changes did to the edit that named them.
struct Followed {
    traced: Traced,
    /// For each guess that touched the block the bytes were in, the blocks it may have been: two where they
    /// touch each other. The edit may not leave them any more.
    in_blocks_at_guesses: Vec<Vec<BlockNumber>>,
    /// Whether the bytes are not on the same lines after a guess that touched the block. The edit is refused then.
    lost_its_lines: bool,
    /// Whether a guess touched their lines, or it is not known whether one touched the block. The edit may be
    /// refused then.
    may_have_lost_them: bool,
}

impl Followed {
    /// `range` of the file's text through `since`, all the changes after that text.
    fn since(readings: &[Reading], range: &Range<usize>, since: &[ChangeMade]) -> Followed {
        let start = Followed {
            traced: Traced::starting_at(range),
            in_blocks_at_guesses: Vec::new(),
            lost_its_lines: false,
            may_have_lost_them: false,
        };
        since.iter().fold(start, |followed, change| {
            if followed.lost_its_lines {
                return followed;
            }
            let mut earlier = readings.iter().rev();
            let before = earlier.find(|reading| !reading.last_change.holds(change.number));
            let holders = before.unwrap().blocks_reaching(&followed.traced.places);
            followed.through(change, &holders.unwrap_or_default())
        })
    }

    /// The same after `change`, before which `holders` had the first byte or touched it. When it is not known
    /// who did there are none, and nothing is said of a guess but that it may have been in the way.
    fn through(mut self, change: &ChangeMade, holders: &[(BlockNumber, Range<usize>)]) -> Followed {
        let is_touched = |(_, block): &(BlockNumber, Range<usize>)| {
            guessed_in(change).any(|diffed| reach_into_each_other(diffed, block))
        };
        let through_all = |traced: Traced| change.edits.iter().fold(traced, Traced::through);
        if holders.is_empty() || !holders.iter().all(is_touched) {
            self.may_have_lost_them |= guessed_in(change).next().is_some();
            self.traced = through_all(self.traced);
            return self;
        }
        let numbers = holders.iter().map(|(number, _)| *number);
        self.in_blocks_at_guesses.push(numbers.collect());
        let ends: Vec<usize> = holders.iter().map(|(_, block)| block.end).collect();
        let was = self.traced.ranges();
        let on_lines = was.iter().flat_map(|was| {
            bytes_of_its_line(was, &ends)
                .into_iter()
                .map(move |on| (was, on))
        });
        let mut places = BTreeSet::new();
        for (was, on) in on_lines {
            let kept = places_on_the_same_lines(change, was, &on);
            self.may_have_lost_them |= kept.is_empty() || touches_lines_of(change, &on);
            places.extend(kept);
        }
        self.lost_its_lines = places.is_empty();
        self.traced = Traced {
            places,
            ..through_all(self.traced)
        };
        self
    }
}

/// Bytes on the line of `was`: the byte before it when blocks end there, at `ends`, as that place is on a block's last
/// line, just below its line end. Else `was`. It may be either where only some of the blocks end there.
fn bytes_of_its_line(was: &Range<usize>, ends: &[usize]) -> Vec<Range<usize>> {
    let is_an_end = |end: &usize| was.is_empty() && was.start > 0 && was.start == *end;
    let above = ends.iter().any(is_an_end).then(|| was.start - 1..was.start);
    let own = (!ends.iter().all(is_an_end)).then(|| was.clone());
    above.into_iter().chain(own).collect()
}

/// The places after `change` that `was` may begin at, with the lines that have `on` around it as they were, byte
/// for byte. There is none when its bytes or those lines are not there whole. `on` ends where `was` does.
fn places_on_the_same_lines(
    change: &ChangeMade,
    was: &Range<usize>,
    on: &Range<usize>,
) -> Vec<usize> {
    let start = Traced::starting_at(was);
    let after = change.edits.iter().fold(start, Traced::through);
    if !after.is_in_one_piece() {
        return Vec::new();
    }
    let above = was.start - on.start;
    let with_what_is_above =
        |now: &Range<usize>| now.start.checked_sub(above).map(|at| at..now.end);
    let now = after.ranges().into_iter();
    now.filter(|now| {
        with_what_is_above(now).is_some_and(|now| are_on_the_same_lines(change, on, &now))
    })
    .map(|now| now.start)
    .collect()
}

fn guessed_in(change: &ChangeMade) -> impl Iterator<Item = &Range<usize>> {
    change.edits.iter().filter_map(|edit| match edit {
        Edit::Guessed { diffed, .. } => Some(diffed),
        _ => None,
    })
}

/// The bytes of the lines of `text` that have `bytes`, or of the one that their place is on, line ends too.
fn lines_with(text: &str, bytes: &Range<usize>) -> Range<usize> {
    let is_a_line_end = |byte: &u8| *byte == b'\n';
    let above = &text.as_bytes()[..bytes.start];
    let last = bytes.start.max(bytes.end.saturating_sub(1));
    let from_the_last = &text.as_bytes()[last..];
    let start = above.iter().rposition(is_a_line_end);
    let end = from_the_last.iter().position(is_a_line_end);
    start.map_or(0, |at| at + 1)..end.map_or(text.len(), |at| last + at + 1)
}

/// Whether the lines that have `was` in the text before `change` are the lines that have `now` in the text
/// after it, byte for byte, and the two are as far along them.
fn are_on_the_same_lines(change: &ChangeMade, was: &Range<usize>, now: &Range<usize>) -> bool {
    let (before, after) = (change.before.to_string(), change.text.to_string());
    let (lines_before, lines_after) = (lines_with(&before, was), lines_with(&after, now));
    before[lines_before.clone()] == after[lines_after.clone()]
        && was.start - lines_before.start == now.start - lines_after.start
}

/// Whether `change` took a byte of the lines that have `was`, or put a text strictly inside them. A text at the
/// end of the file is on the last line.
fn touches_lines_of(change: &ChangeMade, was: &Range<usize>) -> bool {
    let before = change.before.to_string();
    let lines = lines_with(&before, was);
    let (taken, put) = taken_and_put(&change.edits);
    let is_last = lines.end == before.len();
    let reaches_the_end = put.iter().any(|(at, _)| *at == before.len())
        || (!before.is_empty() && taken.contains(&(before.len() - 1)));
    taken.range(lines.clone()).next().is_some()
        || put
            .iter()
            .any(|(at, _)| lines.start < *at && *at < lines.end)
        || (is_last && reaches_the_end)
}

/// Whether `put` has each of `texts` once, at one of the places it may be at, and nothing else. Of two texts
/// that are alike either may be the one that was put there.
fn are_each_at_their_place(texts: &[(&str, &BTreeSet<usize>)], put: &[(usize, String)]) -> bool {
    let Some(((text, places), others)) = texts.split_first() else {
        return put.is_empty();
    };
    put.iter().enumerate().any(|(which, (at, there))| {
        let the_rest = [&put[..which], &put[which + 1..]].concat();
        there == text && places.contains(at) && are_each_at_their_place(others, &the_rest)
    })
}

/// An agent puts `text` in place of the first function that begins so, if there is one.
fn agent_replaces_function(core: &Core, begins: &str, text: &str) {
    let request = NodesRequest {
        file: file(A_PATH),
        kind: Some("function_item".to_string()),
        lines: None,
    };
    let functions = nodes(&core.workspace, &request).unwrap_or_default();
    let mut found = functions.iter();
    if let Some(node) = found.find(|node| node.first_line.starts_with(begins)) {
        let request = ReplaceNodeRequest {
            file: file(A_PATH),
            node: held(node.id),
            text: text.to_string(),
            author: AGENT,
        };
        // Refused where the text does not parse in its place.
        let _ = replace_node(&core.workspace, &request);
    }
}

proptest! {
    #![proptest_config(Config {
        rng_seed: RngSeed::Fixed(20_261_229),
        failure_persistence: None,
        ..Config::default()
    })]

    /// A person types in the blocks as they were read at any time before, while the file changes and the
    /// nodes of its blocks are found again after each change that parses. Every edit made is at the byte
    /// that the workspace's own history gives for it. It is in the block it was typed in or, as long as no
    /// guess has touched the block it is in, in the one that a finding gave the byte to. After each guess that
    /// did, it is on the lines it was on, byte for byte. An edit is refused only when a change touched its
    /// bytes, a guess touched its lines, or an edge of a block moved.
    #[test]
    fn an_edit_of_an_earlier_reading_is_made_at_the_bytes_it_named(
        steps in prop::collection::vec(happens(), 1..16),
    ) {
        let core = Core::over_version_a();
        core.add(A_PATH, AT);
        core.add(A_PATH, NOW);
        let mut readings = vec![Reading::of(&core)];
        for step in &steps {
            match step {
                Happens::Typed { reading, edits } => {
                    type_as_read(&core, &readings, reading.get(&readings), edits);
                }
                Happens::Undone => drop(core.undo()),
                Happens::Redone => drop(core.redo()),
                Happens::PutByAnAgent(at, text) => {
                    let range = at.in_text(&core.text(A_PATH));
                    core.agent_types(A_PATH, &[(range, text)]);
                }
                Happens::Replaced { function, text } => agent_replaces_function(&core, function, text),
                Happens::CheckedOut(text) => core.checkout(text),
            }
            core.follow();
            readings.push(Reading::of(&core));
            core.settle();
            readings.push(Reading::of(&core));
        }
    }
}
