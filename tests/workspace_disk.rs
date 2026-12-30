//! The disk of `workspace` (§5.5): a command looks at the disk of a file it touches, takes an
//! outside change in as a guessed step by the disk when nothing is unsaved, and keeps unsaved
//! edits when the disk moves or the file is deleted. A query answers from the same look and
//! stores nothing.

mod support;

use sorcerer_ide::kernel::hash::Version;
use sorcerer_ide::kernel::node_id::NodeId;
use sorcerer_ide::kernel::text::Text;
use sorcerer_ide::workspace::commands::replace_node::{ReplaceNodeRequest, Replaced, replace_node};
use sorcerer_ide::workspace::main::{TestDisk, Workspace};
use sorcerer_ide::workspace::queries::read_node::{ReadNodeRequest, read_node};
use sorcerer_ide::workspace::{
    Author, Event, FilePath, HeldNode, NodeLine, NodeNow, ReadAgain, Refusal,
};
use support::lines_of_nodes::{NodesRequest, nodes};
use support::{A_PATH, NOW_COMMENTED, VERSION_A, VERSION_D, held};

/// The struct `FixedClock` (node 75 of version A) with a comment line added.
const STRUCT_COMMENTED: &str =
    "pub struct FixedClock {\n    // the time given\n    time: SystemTime,\n}";

/// A workspace whose disk holds version A at its path, and the disk.
fn workspace_with_version_a() -> (Workspace, TestDisk) {
    let (workspace, disk) = Workspace::in_memory();
    disk.write(A_PATH, VERSION_A);
    (workspace, disk)
}

fn file(path: &str) -> FilePath {
    FilePath::new(path).unwrap()
}

fn all_nodes(workspace: &Workspace) -> Vec<NodeLine> {
    let request = NodesRequest {
        file: file(A_PATH),
        kind: None,
        lines: None,
    };
    nodes(workspace, &request).unwrap()
}

/// The id of the node at `position` in the file as it is now.
fn id_at(workspace: &Workspace, position: u32) -> NodeId {
    all_nodes(workspace)[position as usize].id
}

fn read(workspace: &Workspace, node: HeldNode) -> Result<NodeNow, Refusal> {
    let request = ReadNodeRequest {
        file: file(A_PATH),
        node,
    };
    read_node(workspace, &request)
}

fn replace(workspace: &Workspace, node: HeldNode, text: &str) -> Result<Replaced, Refusal> {
    let request = ReplaceNodeRequest {
        file: file(A_PATH),
        node,
        text: text.to_string(),
        author: Author::Person,
    };
    replace_node(workspace, &request)
}

/// The whole text of the file now, read as its node 0.
fn text_now(workspace: &Workspace) -> String {
    read(workspace, held(id_at(workspace, 0))).unwrap().text
}

/// The text of `now` in version A, bytes 990 to 1043.
fn now_in_version_a() -> String {
    VERSION_A[990..1043].to_string()
}

/// `now` replaced with `NOW_COMMENTED` through the editor: the file is open with that edit
/// unsaved, 117 nodes (A's 116 and the comment). Gives the version the file is now.
fn now_commented_unsaved(workspace: &Workspace) -> Version {
    let commented = replace(workspace, held(id_at(workspace, 106)), NOW_COMMENTED).unwrap();
    commented.node.unwrap().id.version
}

/// `now` replaced with `NOW_COMMENTED` and then put back: the file is open and holds A again,
/// which the disk holds too, so nothing is unsaved. Gives the id of the commented `now`, in the
/// version between.
fn opened_with_nothing_unsaved(workspace: &Workspace) -> NodeId {
    let commented = replace(workspace, held(id_at(workspace, 106)), NOW_COMMENTED).unwrap();
    let reply_id = commented.node.unwrap().id;
    replace(workspace, held(reply_id), &now_in_version_a()).unwrap();
    assert_eq!(text_now(workspace), VERSION_A);
    reply_id
}

#[test]
fn a_step_from_the_disk_is_a_guess() {
    let (workspace, disk) = workspace_with_version_a();
    opened_with_nothing_unsaved(&workspace);
    let a_now = read(&workspace, held(id_at(&workspace, 106))).unwrap().id;
    assert_eq!(a_now.position, 106);
    assert!(a_now.version.to_string().starts_with("5613ed51"));
    assert!(a_now.hash.to_string().starts_with("76887934"));

    disk.write(A_PATH, &VERSION_D);
    let refused = replace(&workspace, held(a_now), NOW_COMMENTED);

    assert_eq!(refused, Err(Refusal::ReadAgain(ReadAgain::ChangedOutside)));
    let d = all_nodes(&workspace);
    let d_version = d[0].id.version;
    assert_eq!(text_now(&workspace), *VERSION_D);
    assert_eq!(VERSION_D.len(), 1_061);
    assert_eq!(d.len(), 117);
    assert!(
        d_version.to_string().starts_with("9ae981a5"),
        "D is {d_version}"
    );
    assert_eq!(d[107].kind, "function_item");
    assert_eq!(d[107].first_line, "fn now(&self) -> SystemTime {");
    assert_eq!(d[107].id.hash, a_now.hash);

    let accepted = replace(&workspace, held(d[107].id), NOW_COMMENTED).unwrap();

    // The refused replace stored the disk's change, so this one has nothing more to take in.
    let [Event::FileChanged { old, author, .. }] = accepted.events.as_slice() else {
        panic!("not one change: {:?}", accepted.events);
    };
    assert_eq!((*old, *author), (d_version, Author::Person));
}

/// Version A on the disk with `now` given a comment line: an outside change to `now` itself.
fn version_a_with_now_commented() -> String {
    VERSION_A.replace(&now_in_version_a(), NOW_COMMENTED)
}

#[test]
fn a_read_through_a_guess_is_refused_when_the_hash_is_unchanged() {
    let (workspace, disk) = workspace_with_version_a();
    opened_with_nothing_unsaved(&workspace);
    let a_now = id_at(&workspace, 106);

    disk.write(A_PATH, &VERSION_D);
    let refused = read(&workspace, held(a_now));

    assert_eq!(refused, Err(Refusal::ReadAgain(ReadAgain::ChangedOutside)));
    assert!(
        refused.unwrap_err().text().contains("`nodes <file>`"),
        "the refusal says how to go on"
    );
    let d_now = id_at(&workspace, 107);
    assert_eq!(d_now.hash, a_now.hash);
    assert_eq!(read(&workspace, held(d_now)).unwrap().id, d_now);
}

#[test]
fn a_read_through_a_guess_is_refused_when_the_hash_changed() {
    let (workspace, disk) = workspace_with_version_a();
    opened_with_nothing_unsaved(&workspace);
    let a_now = id_at(&workspace, 106);

    disk.write(A_PATH, &version_a_with_now_commented());
    let refused = read(&workspace, held(a_now));

    assert_eq!(refused, Err(Refusal::ReadAgain(ReadAgain::ChangedOutside)));
    let d_now = id_at(&workspace, 106);
    assert_ne!(d_now.hash, a_now.hash, "the disk changed `now` itself");
}

#[test]
fn a_disk_change_comes_first_in_the_events() {
    let (workspace, disk) = workspace_with_version_a();
    opened_with_nothing_unsaved(&workspace);
    disk.write(A_PATH, &VERSION_D);
    let the_struct = id_at(&workspace, 75);

    let replaced = replace(&workspace, held(the_struct), STRUCT_COMMENTED).unwrap();

    let authors: Vec<Author> = replaced
        .events
        .iter()
        .map(|event| match event {
            Event::FileChanged { author, .. } => *author,
            other => panic!("not a change: {other:?}"),
        })
        .collect();
    assert_eq!(authors, [Author::Disk, Author::Person]);
    let Event::FileChanged { old, new, .. } = &replaced.events[0] else {
        unreachable!();
    };
    assert_eq!(*old, Text::new(VERSION_A).version());
    assert_eq!(*new, the_struct.version);
}

#[test]
fn a_disk_change_while_unsaved_keeps_the_edits() {
    let (workspace, disk) = workspace_with_version_a();
    now_commented_unsaved(&workspace);
    disk.write(A_PATH, &VERSION_D);
    let the_struct = id_at(&workspace, 75);

    let replaced = replace(&workspace, held(the_struct), STRUCT_COMMENTED);

    assert!(replaced.is_ok(), "refused: {replaced:?}");
    let text = text_now(&workspace);
    assert!(text.contains(NOW_COMMENTED));
    assert!(text.contains(STRUCT_COMMENTED));
    assert!(text.contains("/// A clock that always says `time`."));
    assert!(!text.contains("instant"));
}

#[test]
fn a_file_deleted_while_unsaved_is_still_open() {
    let (workspace, disk) = workspace_with_version_a();
    let commented = now_commented_unsaved(&workspace);
    disk.delete(A_PATH);

    let held_now = all_nodes(&workspace);
    let replaced = replace(&workspace, held(held_now[75].id), STRUCT_COMMENTED);

    assert_eq!(held_now.len(), 117);
    assert_eq!(held_now[0].id.version, commented);
    assert!(replaced.is_ok(), "refused: {replaced:?}");
    assert!(text_now(&workspace).contains(STRUCT_COMMENTED));
}

#[test]
fn a_file_deleted_with_nothing_unsaved_is_refused_and_keeps_its_steps_for_its_return() {
    let (workspace, disk) = workspace_with_version_a();
    let commented = opened_with_nothing_unsaved(&workspace);
    let a_now = id_at(&workspace, 106);
    disk.delete(A_PATH);

    let refused = replace(&workspace, held(a_now), NOW_COMMENTED);
    let read_while_gone = read(&workspace, held(a_now));
    disk.write(A_PATH, VERSION_A);
    // A file read afresh would not know the commented version, and answer `VersionNotKept`.
    let read_from_before = read(&workspace, held(commented));

    let no_such_file = Refusal::NoSuchFile { file: file(A_PATH) };
    assert_eq!(refused, Err(no_such_file.clone()));
    assert_eq!(read_while_gone, Err(no_such_file));
    assert_eq!(
        read_from_before,
        Err(Refusal::ReadAgain(ReadAgain::GuessedInsideAReplace))
    );
}

/// A query closes nothing and tells nobody. The first command that finds the file gone does both,
/// and the next finds no open file.
#[test]
fn a_file_deleted_with_nothing_unsaved_is_announced_by_one_command_and_no_query() {
    let (workspace, disk, announced) = Workspace::in_memory_announcing();
    disk.write(A_PATH, VERSION_A);
    opened_with_nothing_unsaved(&workspace);
    let a_now = id_at(&workspace, 106);
    announced.take();
    disk.delete(A_PATH);
    let no_such_file = Refusal::NoSuchFile { file: file(A_PATH) };

    assert_eq!(read(&workspace, held(a_now)), Err(no_such_file.clone()));
    assert_eq!(announced.take(), []);

    let refused = replace(&workspace, held(a_now), NOW_COMMENTED);
    assert_eq!(refused, Err(no_such_file.clone()));
    let gone = Event::FileDeleted {
        file: file(A_PATH),
        version: a_now.version,
        text: Text::new(VERSION_A),
        author: Author::Disk,
    };
    assert_eq!(announced.take(), [gone]);

    let refused_again = replace(&workspace, held(a_now), NOW_COMMENTED);
    assert_eq!(refused_again, Err(no_such_file));
    assert_eq!(announced.take(), []);
}

#[test]
fn a_query_on_an_unsaved_file_answers_from_memory() {
    let (workspace, disk) = workspace_with_version_a();
    let commented = now_commented_unsaved(&workspace);
    disk.write(A_PATH, &VERSION_D);

    let held_now = all_nodes(&workspace);

    // The plan says 118 here, but that is C's count (`at` renamed too). A with `now` commented
    // has 117 nodes, as many as D, so the version tells memory from the disk.
    assert_eq!(held_now.len(), 117);
    assert_eq!(held_now[0].id.version, commented);
    assert_ne!(commented, Text::new(&VERSION_D).version());
    assert!(text_now(&workspace).contains(NOW_COMMENTED));
}

#[test]
fn a_query_on_a_file_not_open_sees_the_disk() {
    let (workspace, disk) = workspace_with_version_a();
    let a_now = id_at(&workspace, 106);
    disk.write(A_PATH, &VERSION_D);

    let d = all_nodes(&workspace);
    let read_with_an_a_id = read(&workspace, held(a_now));

    assert_eq!(d.len(), 117);
    assert!(d[0].id.version.to_string().starts_with("9ae981a5"));
    assert_eq!(
        read_with_an_a_id,
        Err(Refusal::ReadAgain(ReadAgain::VersionNotKept))
    );
}
