//! A file typed broken (§5 of the design of broken files): it parsed, and typed edits broke it. It is
//! one node, to be read, replaced whole or deleted, and nothing inside it can be named until it parses.

mod support;

use std::ops::Range;
use std::sync::Arc;

use sorcerer_ide::kernel::hex_start::HexStart;
use sorcerer_ide::workspace::commands::delete_file::{DeleteFileRequest, delete_file};
use sorcerer_ide::workspace::commands::delete_node::{DeleteNodeRequest, delete_node};
use sorcerer_ide::workspace::commands::edit_text::{EditTextRequest, edit_text};
use sorcerer_ide::workspace::commands::insert_node::{InsertNodeRequest, insert_node};
use sorcerer_ide::workspace::commands::open_lines::{LinesOpened, open_lines};
use sorcerer_ide::workspace::commands::replace_node::{ReplaceNodeRequest, Replaced, replace_node};
use sorcerer_ide::workspace::commands::save_file::{SaveFileRequest, save_file};
use sorcerer_ide::workspace::commands::settle::{Settled, settle};
use sorcerer_ide::workspace::main::{TestDisk, Workspace};
use sorcerer_ide::workspace::queries::file_text::file_text;
use sorcerer_ide::workspace::queries::read_node::{ReadNodeRequest, read_node};
use sorcerer_ide::workspace::queries::whole_lines::{WholeLinesRequest, whole_lines};
use sorcerer_ide::workspace::{
    Author, Beside, Event, FilePath, HeldNode, NodeLine, NodeNow, ReadAgain, Refusal,
    SessionNumber, TextEdit, TimeOfTheVersion,
};
use support::lines_of_nodes::{NodesRequest, nodes};
use support::{A_PATH, AT_RENAMED, VERSION_A, held};

/// Nodes of version A, by their position.
const WHOLE_FILE: u32 = 0;
const AT: u32 = 88;

/// The end of `self.time` in version A, where `(` is typed, and the place after that `(`.
const AFTER_SELF_TIME: usize = 1037;
const AFTER_THE_BRACKET: usize = 1038;

const AGENT: Author = Author::Session(SessionNumber::FIRST);

/// The example file, open or not, and the disk under it.
struct Example {
    workspace: Workspace,
    disk: TestDisk,
}

impl Example {
    /// Version A on the disk, not opened.
    fn version_a() -> Example {
        let (workspace, disk) = Workspace::in_memory();
        disk.write(A_PATH, VERSION_A);
        Example { workspace, disk }
    }

    /// Version B: the person typed `(` into version A.
    fn typed_broken() -> Example {
        let example = Example::version_a();
        example.type_the_opening_bracket();
        example
    }

    fn type_the_opening_bracket(&self) {
        self.type_in(AFTER_SELF_TIME..AFTER_SELF_TIME, "(");
    }

    /// Types the `)` that makes version B version C, which parses.
    fn type_the_closing_bracket(&self) {
        self.type_in(AFTER_THE_BRACKET..AFTER_THE_BRACKET, ")");
    }

    /// The person puts `text` in place of `range` of the file as it is now.
    fn type_in(&self, range: Range<usize>, text: &str) {
        let now = file_text(&self.workspace, &example_file()).unwrap();
        let edit = TextEdit {
            file: example_file(),
            version: HexStart::parse(&now.version.to_string()).unwrap(),
            range,
            time: TimeOfTheVersion::Latest,
            text: text.to_string(),
        };
        let request = EditTextRequest {
            edits: vec![edit],
            author: Author::Person,
        };
        edit_text(&self.workspace, &request).unwrap();
    }

    fn nodes(&self) -> Vec<NodeLine> {
        let every_node = NodesRequest {
            file: example_file(),
            kind: None,
            lines: None,
        };
        nodes(&self.workspace, &every_node).unwrap()
    }

    /// The id of the node at `position` now, as an author holds it.
    fn id_at(&self, position: u32) -> HeldNode {
        held(self.nodes()[position as usize].id)
    }

    fn read(&self, node: &HeldNode) -> Result<NodeNow, Refusal> {
        let request = ReadNodeRequest {
            file: example_file(),
            node: node.clone(),
        };
        read_node(&self.workspace, &request)
    }

    fn replace(&self, node: &HeldNode, text: &str) -> Result<Replaced, Refusal> {
        let request = ReplaceNodeRequest {
            file: example_file(),
            node: node.clone(),
            text: text.to_string(),
            author: AGENT,
        };
        replace_node(&self.workspace, &request)
    }

    fn delete(&self, node: &HeldNode) -> Result<Vec<Event>, Refusal> {
        let request = DeleteFileRequest {
            file: example_file(),
            node: node.clone(),
            author: AGENT,
        };
        delete_file(&self.workspace, &request)
    }

    /// What each of the three that need a node inside the file says of `node`.
    fn refusals_of_the_three(&self, node: &HeldNode) -> [Refusal; 3] {
        let lines = WholeLinesRequest {
            file: example_file(),
            node: node.clone(),
        };
        let insert = InsertNodeRequest {
            file: example_file(),
            beside: Beside::After(node.clone()),
            text: "fn more() {}".to_string(),
            author: AGENT,
        };
        let delete = DeleteNodeRequest {
            file: example_file(),
            node: node.clone(),
            author: AGENT,
        };
        [
            whole_lines(&self.workspace, &lines).unwrap_err(),
            insert_node(&self.workspace, &insert).unwrap_err(),
            delete_node(&self.workspace, &delete).unwrap_err(),
        ]
    }

    fn open_lines(&self, node: &HeldNode) -> Result<LinesOpened, Refusal> {
        let request = WholeLinesRequest {
            file: example_file(),
            node: node.clone(),
        };
        open_lines(&self.workspace, &request)
    }

    fn save(&self) {
        let request = SaveFileRequest {
            file: None,
            author: Author::Person,
        };
        save_file(&self.workspace, &request).unwrap();
    }

    fn settle(&self) -> Settled {
        settle(&self.workspace, &example_file()).unwrap()
    }

    fn text(&self) -> String {
        file_text(&self.workspace, &example_file()).unwrap().text
    }
}

fn example_file() -> FilePath {
    FilePath::new(A_PATH).unwrap()
}

/// Version A with `typed` after `self.time`: with `(` it is version B, and with `()` version C.
fn version_a_with(typed: &str) -> String {
    let (before, after) = VERSION_A.split_at(AFTER_SELF_TIME);
    format!("{before}{typed}{after}")
}

fn not_parsing() -> Refusal {
    Refusal::NotParsing {
        file: example_file(),
        author: Some(Author::Person),
    }
}

/// The node that a refusal says has changed, as it is now.
fn changed_node<T: std::fmt::Debug>(refused: Result<T, Refusal>) -> NodeNow {
    match refused {
        Err(Refusal::NodeChanged { now }) => now,
        other => panic!("not refused as changed: {other:?}"),
    }
}

#[test]
fn a_file_typed_broken_has_one_node() {
    let example = Example::typed_broken();

    let nodes = example.nodes();

    assert_eq!(nodes.len(), 1);
    assert_eq!(nodes[0].kind, "file");
    assert_eq!(nodes[0].lines, (1, 38));
    assert_eq!(nodes[0].id.position, WHOLE_FILE);
    assert!(nodes[0].id.version.to_string().starts_with("769010e9"));
}

/// Only a file typed broken names who typed last: not one that parses, one opened broken, or one
/// replaced by text that is still broken.
#[test]
fn nodes_gives_who_typed_last_while_a_file_is_typed_broken() {
    let example = Example::version_a();
    let typed_broken_by = |example: &Example| {
        let every_node = NodesRequest {
            file: example_file(),
            kind: None,
            lines: None,
        };
        let found = sorcerer_ide::workspace::queries::nodes::nodes(&example.workspace, &every_node);
        found.unwrap().typed_broken_by
    };
    assert_eq!(typed_broken_by(&example), None);
    example.type_the_opening_bracket();
    assert_eq!(typed_broken_by(&example), Some(Author::Person));
    let whole = example.id_at(WHOLE_FILE);
    example.replace(&whole, &version_a_with("((")).unwrap();
    assert_eq!(typed_broken_by(&example), None);

    let opened_broken = Example::version_a();
    opened_broken.disk.write(A_PATH, &version_a_with("("));
    assert_eq!(typed_broken_by(&opened_broken), None);
}

#[test]
fn it_is_read_whole() {
    let example = Example::typed_broken();

    let whole = example.read(&example.id_at(WHOLE_FILE)).unwrap();

    assert_eq!(whole.text.len(), 1047);
    assert_eq!(whole.text, version_a_with("("));
}

/// A read answers with the node as it is now, and the file's own node is always the file's own.
#[test]
fn an_older_id_of_the_file_reads_it_as_it_is_now() {
    let example = Example::version_a();
    let read_in_a = example.id_at(WHOLE_FILE);
    example.type_the_opening_bracket();
    let read_in_b = example.id_at(WHOLE_FILE);
    example.type_in(0..0, "x");

    for older in [read_in_a, read_in_b] {
        let whole = example.read(&older).unwrap();
        assert_eq!(whole.text, format!("x{}", version_a_with("(")));
        assert_eq!(held(whole.id), example.id_at(WHOLE_FILE));
    }
}

#[test]
fn it_is_mended_by_replacing_it_whole() {
    let example = Example::typed_broken();

    let whole = example.id_at(WHOLE_FILE);
    let replaced = example.replace(&whole, &version_a_with("()")).unwrap();

    assert_eq!(replaced.node.unwrap().id.position, WHOLE_FILE);
    assert_eq!(example.nodes().len(), 118);
    assert_eq!(example.settle(), Settled::NothingToSettle);
    example.replace(&example.id_at(AT), AT_RENAMED).unwrap();
}

/// The file is then as one opened broken: settled, with no node inside to name.
#[test]
fn it_may_be_replaced_by_text_that_is_still_broken() {
    let example = Example::version_a();
    let at = example.id_at(AT);
    example.type_the_opening_bracket();
    let still_broken = version_a_with("((");

    let whole = example.id_at(WHOLE_FILE);
    let replaced = example.replace(&whole, &still_broken).unwrap();

    assert_eq!(replaced.node.unwrap().text, still_broken);
    assert_eq!(example.nodes().len(), 1);
    assert_eq!(example.settle(), Settled::NothingToSettle);
    let not_kept = Refusal::ReadAgain(ReadAgain::VersionNotKept);
    assert_eq!(example.read(&at), Err(not_kept));
}

/// The person goes on from the text that the agent left: they take one of its two `(` out, and the file
/// is still broken, then they type the `)`, and it has its nodes again.
#[test]
fn typed_on_after_a_still_broken_replace_it_has_its_nodes_again_once_it_parses() {
    let example = Example::typed_broken();
    let whole = example.id_at(WHOLE_FILE);
    example.replace(&whole, &version_a_with("((")).unwrap();

    example.type_in(AFTER_THE_BRACKET..AFTER_THE_BRACKET + 1, "");
    assert_eq!(example.settle(), Settled::NotParsing);
    example.type_the_closing_bracket();

    assert_eq!(example.settle(), Settled::Recorded);
    assert_eq!(example.nodes().len(), 118);
    example.replace(&example.id_at(AT), AT_RENAMED).unwrap();
}

#[test]
fn a_letter_typed_since_the_read_refuses_the_replace() {
    let example = Example::typed_broken();
    let whole = example.id_at(WHOLE_FILE);
    example.type_in(AFTER_THE_BRACKET..AFTER_THE_BRACKET, "x");

    let now = changed_node(example.replace(&whole, &version_a_with("()")));

    assert_eq!(now.text, version_a_with("(x"));
    assert_eq!(example.text(), version_a_with("(x"));
    // The refusal gives the id to go on with.
    example
        .replace(&held(now.id), &version_a_with("()"))
        .unwrap();
}

/// The key arrives while the replace parses, so what it worked out is from a text that is gone. It is
/// worked out again, and the id is then that of another text.
#[test]
fn a_letter_typed_while_the_replace_is_worked_out_refuses_it() {
    let (workspace, disk, parses) = Workspace::in_memory_counting_parses();
    disk.write(A_PATH, VERSION_A);
    let example = Arc::new(Example { workspace, disk });
    example.type_the_opening_bracket();
    let whole = example.id_at(WHOLE_FILE);
    let typist = Arc::clone(&example);
    parses.during_the_next(move || {
        typist.type_in(AFTER_THE_BRACKET..AFTER_THE_BRACKET, "x");
    });

    let now = changed_node(example.replace(&whole, &version_a_with("()")));

    assert_eq!(now.text, version_a_with("(x"));
    assert_eq!(example.text(), version_a_with("(x"));
}

/// The id read before the break is that of another text, so it does not replace this one.
#[test]
fn an_id_of_the_file_from_before_the_break_refuses_the_replace() {
    let example = Example::version_a();
    let whole = example.id_at(WHOLE_FILE);
    example.type_the_opening_bracket();

    let now = changed_node(example.replace(&whole, VERSION_A));

    assert_eq!(now.text, version_a_with("("));
}

#[test]
fn an_empty_text_does_not_replace_it() {
    let example = Example::typed_broken();

    let refused = example.replace(&example.id_at(WHOLE_FILE), "");

    assert_eq!(refused, Err(Refusal::EmptyText));
}

#[test]
fn saved_broken_it_is_still_mended() {
    let example = Example::typed_broken();
    example.save();

    let whole = example.id_at(WHOLE_FILE);
    example.replace(&whole, &version_a_with("()")).unwrap();

    assert_eq!(example.nodes().len(), 118);
    assert_eq!(example.disk.read(A_PATH).unwrap(), version_a_with("("));
}

#[test]
fn it_can_be_deleted() {
    let example = Example::typed_broken();

    let events = example.delete(&example.id_at(WHOLE_FILE)).unwrap();

    assert!(matches!(events[..], [Event::FileDeleted { .. }]));
    assert_eq!(example.disk.read(A_PATH), None);
}

#[test]
fn a_letter_typed_since_the_read_refuses_the_delete() {
    let example = Example::typed_broken();
    let whole = example.id_at(WHOLE_FILE);
    example.type_in(AFTER_THE_BRACKET..AFTER_THE_BRACKET, "x");

    let now = changed_node(example.delete(&whole));

    assert_eq!(now.text, version_a_with("(x"));
    assert_eq!(example.text(), version_a_with("(x"));
    assert_eq!(example.disk.read(A_PATH).unwrap(), VERSION_A);
}

#[test]
fn a_node_inside_it_does_not_delete_the_file() {
    let example = Example::version_a();
    let at = example.id_at(AT);
    example.type_the_opening_bracket();

    let inside = Refusal::NodeInsideTheFile {
        file: example_file(),
    };
    assert_eq!(example.delete(&at), Err(inside));
}

/// `insert_node`, `delete_node`, `whole_lines` and `open_lines` refuse it, and so do a read and a
/// replace. None of them ends the steps, so the id is good again once the text parses.
#[test]
fn a_node_inside_it_is_still_refused() {
    let example = Example::version_a();
    let at = example.id_at(AT);
    example.type_the_opening_bracket();

    for refusal in example.refusals_of_the_three(&at) {
        assert_eq!(refusal, not_parsing());
    }
    assert_eq!(example.open_lines(&at), Err(not_parsing()));
    assert_eq!(example.read(&at), Err(not_parsing()));
    assert_eq!(example.replace(&at, AT_RENAMED), Err(not_parsing()));

    example.type_the_closing_bracket();
    assert_eq!(example.read(&at).unwrap().id.position, AT);
    example.replace(&at, AT_RENAMED).unwrap();
}

/// Those three have no use for a file with no nodes inside, so they refuse its own node too, though
/// `nodes` gave it. The file they looked at is not kept, so an id from before the break is still
/// followed.
#[test]
fn the_files_own_node_is_refused_by_what_works_inside_a_file() {
    let example = Example::version_a();
    let at = example.id_at(AT);
    example.type_the_opening_bracket();
    let whole = example.id_at(WHOLE_FILE);

    for refusal in example.refusals_of_the_three(&whole) {
        assert_eq!(refusal, not_parsing());
    }

    example.type_the_closing_bracket();
    example.replace(&at, AT_RENAMED).unwrap();
}

/// A block of the whole file can be opened on it. Its one node is not kept, so an id from before the
/// break is still followed.
#[test]
fn open_lines_takes_the_file_that_typing_broke() {
    let example = Example::version_a();
    let at = example.id_at(AT);
    example.type_the_opening_bracket();
    let whole = example.id_at(WHOLE_FILE);

    let opened = example.open_lines(&whole).unwrap();

    assert_eq!(opened.lines.bytes, 0..1047);
    assert_eq!(opened.lines.lines, (1, 38));
    assert_eq!(opened.lines.mark.kind, "file");
    assert!(opened.lines.whole_file);
    assert_eq!(opened.text.text, version_a_with("("));
    assert_eq!(opened.text.version, opened.lines.version);
    example.type_the_closing_bracket();
    assert_eq!(example.settle(), Settled::Recorded);
    assert_eq!(example.read(&at).unwrap().id.position, AT);
    example.replace(&at, AT_RENAMED).unwrap();
}

#[test]
fn what_is_refused_or_only_read_leaves_the_edits_waiting() {
    let example = Example::version_a();
    let at = example.id_at(AT);
    let read_in_a = example.id_at(WHOLE_FILE);
    example.type_the_opening_bracket();

    example.read(&read_in_a).unwrap();
    changed_node(example.replace(&read_in_a, VERSION_A));
    changed_node(example.delete(&read_in_a));
    let whole = example.id_at(WHOLE_FILE);
    example.replace(&whole, "").unwrap_err();

    assert_eq!(example.settle(), Settled::NotParsing);
    example.type_the_closing_bracket();
    assert_eq!(example.settle(), Settled::Recorded);
    example.replace(&at, AT_RENAMED).unwrap();
}
