//! What `workspace` announces (§5.2 and §5.5 of the window design): the events of each command, in
//! the order the changes were made, each change with its number, its edits and the text after it. A
//! refused command announces only what it took in from the disk, and a query announces nothing.

mod support;

use std::thread;

use sorcerer_ide::kernel::edit::{Change, Edit};
use sorcerer_ide::kernel::kept::Kept;
use sorcerer_ide::kernel::node_id::NodeId;
use sorcerer_ide::kernel::text::Text;
use sorcerer_ide::workspace::commands::create_file::{CreateFileRequest, Created, create_file};
use sorcerer_ide::workspace::commands::delete_file::{DeleteFileRequest, delete_file};
use sorcerer_ide::workspace::commands::delete_node::{DeleteNodeRequest, delete_node};
use sorcerer_ide::workspace::commands::discard_edits::{DiscardEditsRequest, discard_edits};
use sorcerer_ide::workspace::commands::insert_node::{InsertNodeRequest, insert_node};
use sorcerer_ide::workspace::commands::rename_file::{RenameFileRequest, rename_file};
use sorcerer_ide::workspace::commands::replace_node::{ReplaceNodeRequest, Replaced, replace_node};
use sorcerer_ide::workspace::commands::save_file::{SaveFileRequest, save_file};
use sorcerer_ide::workspace::main::{Announced, Heard, TestDisk, Workspace};
use sorcerer_ide::workspace::queries::events_announced::events_announced;
use sorcerer_ide::workspace::{
    Author, Beside, ChangeNumber, Event, EventsAnnounced, FilePath, HeldNode, LastChange, Refusal,
};
use support::lines_of_nodes::{NodesRequest, nodes};
use support::{A_PATH, AT_RENAMED, NOW_COMMENTED, VERSION_A, VERSION_D, held};

/// Nodes of version A, by their position.
const AT: u32 = 88;
const NOW: u32 = 106;

/// The paths and texts of the small files the tests write out whole.
const ONE: &str = "src/one.rs";
const TWO: &str = "src/two.rs";
const SMALL_TEXT: &str = "fn a() {}\n";
const OTHER_TEXT: &str = "fn b() {}\n";

/// A workspace whose disk holds version A at its path, the disk, and what the workspace announces.
fn announcing_over_version_a() -> (Workspace, TestDisk, Announced) {
    let (workspace, disk, announced) = Workspace::in_memory_announcing();
    disk.write(A_PATH, VERSION_A);
    (workspace, disk, announced)
}

fn file(path: &str) -> FilePath {
    FilePath::new(path).unwrap()
}

/// The id of the node at `position` in the file as it is now.
fn id_at(workspace: &Workspace, path: &str, position: u32) -> NodeId {
    let request = NodesRequest {
        file: file(path),
        kind: None,
        lines: None,
    };
    nodes(workspace, &request).unwrap()[position as usize].id
}

fn held_at(workspace: &Workspace, path: &str, position: u32) -> HeldNode {
    held(id_at(workspace, path, position))
}

fn replace(
    workspace: &Workspace,
    path: &str,
    node: HeldNode,
    text: &str,
) -> Result<Replaced, Refusal> {
    let request = ReplaceNodeRequest {
        file: file(path),
        node,
        text: text.to_string(),
        author: Author::Person,
    };
    replace_node(workspace, &request)
}

/// Replaces the whole text of the file at `path`, its node 0, and gives the events.
fn replace_whole(workspace: &Workspace, path: &str, text: &str) -> Vec<Event> {
    let node = held_at(workspace, path, 0);
    replace(workspace, path, node, text).unwrap().events
}

fn create(workspace: &Workspace, path: &str, text: &str) -> Result<Created, Refusal> {
    let request = CreateFileRequest {
        file: file(path),
        text: text.to_string(),
        author: Author::Person,
    };
    create_file(workspace, &request)
}

fn rename(workspace: &Workspace, from: &str, to: &str) -> Result<Vec<Event>, Refusal> {
    let request = RenameFileRequest {
        file: file(from),
        to: file(to),
        author: Author::Person,
    };
    rename_file(workspace, &request)
}

fn delete(workspace: &Workspace, path: &str) -> Vec<Event> {
    let request = DeleteFileRequest {
        file: file(path),
        node: held_at(workspace, path, 0),
        author: Author::Person,
    };
    delete_file(workspace, &request).unwrap()
}

fn discard(workspace: &Workspace, path: &str) -> Result<Vec<Event>, Refusal> {
    let request = DiscardEditsRequest {
        file: file(path),
        author: Author::Person,
    };
    discard_edits(workspace, &request)
}

/// Saves every file with unsaved edits.
fn save(workspace: &Workspace) -> Result<Vec<Event>, Refusal> {
    let request = SaveFileRequest {
        file: None,
        author: Author::Person,
    };
    save_file(workspace, &request)
}

/// Leaves the file at `path` open and saved with `text`, and takes what was announced so far.
fn open_and_saved(workspace: &Workspace, announced: &Announced, path: &str, text: &str) {
    replace_whole(workspace, path, text);
    save(workspace).unwrap();
    announced.take();
}

/// What one `FileChanged` says, without its versions: the file, the number and the author.
type Said = (String, u64, Author);

fn said(event: &Event) -> Said {
    match event {
        Event::FileChanged {
            file,
            number,
            author,
            ..
        } => (file.as_str().to_string(), number.get(), *author),
        other => panic!("not a change: {other:?}"),
    }
}

fn said_of(events: &[Event]) -> Vec<Said> {
    events.iter().map(said).collect()
}

/// Checks that what waits is exactly the events a command gave back, and that it gave some.
fn assert_announced(announced: &Announced, returned: &[Event]) {
    assert!(!returned.is_empty());
    assert_eq!(announced.take(), returned);
}

/// Replaces the whole text of the file at `path`, and gives the number of that change.
fn change(workspace: &Workspace, path: &str, text: &str) -> u64 {
    let events = replace_whole(workspace, path, text);
    let (_, number, _) = said(events.last().unwrap());
    number
}

/// Changes the file at `path` as many times as `times` says.
fn change_times(workspace: &Workspace, path: &str, times: u64) {
    for turn in 1..=times {
        change(workspace, path, &format!("// {turn}\n"));
    }
}

fn no_such_file(path: &str) -> Refusal {
    Refusal::NoSuchFile { file: file(path) }
}

/// The text `edits` make of `old`.
fn text_after(old: &str, edits: &[Edit]) -> Text {
    let change = Change {
        edits: edits.to_vec(),
    };
    Kept::of_change(&Text::new(old), &change).unwrap().text
}

#[test]
fn a_replace_is_announced_with_its_number_and_edits() {
    let (workspace, _disk, announced) = announcing_over_version_a();
    let now = held_at(&workspace, A_PATH, NOW);

    let commented = replace(&workspace, A_PATH, now, NOW_COMMENTED).unwrap();

    let events = announced.take();
    let [
        Event::FileChanged {
            file: changed,
            old,
            new,
            author,
            number,
            takes_back: None,
            before,
            edits,
            text,
        },
    ] = events.as_slice()
    else {
        panic!("not one change: {events:?}");
    };
    let expected = VERSION_A.replace(&VERSION_A[990..1043], NOW_COMMENTED);
    assert_eq!(*changed, file(A_PATH));
    assert_eq!(*old, Text::new(VERSION_A).version());
    assert_eq!(before.to_string(), VERSION_A);
    assert_eq!(*new, commented.node.unwrap().id.version);
    assert_eq!(*author, Author::Person);
    assert_eq!(*number, ChangeNumber::FIRST);
    assert_eq!(text_after(VERSION_A, edits).to_string(), expected);
    assert_eq!(text.to_string(), expected);
    assert_eq!(text.version(), *new);

    let at = held_at(&workspace, A_PATH, AT);
    replace(&workspace, A_PATH, at, AT_RENAMED).unwrap();
    assert_eq!(
        said_of(&announced.take()),
        [(A_PATH.to_string(), 2, Author::Person)]
    );
}

#[test]
fn events_are_announced_in_the_order_the_changes_were_made() {
    let (workspace, disk, announced) = Workspace::in_memory_announcing();
    disk.write(ONE, SMALL_TEXT);
    disk.write(TWO, SMALL_TEXT);
    let fifty_replaces = |path: &str| {
        for turn in 1..=50 {
            replace_whole(&workspace, path, &format!("fn a() {{ {turn}; }}\n"));
        }
    };

    thread::scope(|scope| {
        scope.spawn(|| fifty_replaces(ONE));
        scope.spawn(|| fifty_replaces(TWO));
    });

    let events = announced.take();
    assert_eq!(events.len(), 100);
    for path in [ONE, TWO] {
        let numbers: Vec<u64> = said_of(&events)
            .into_iter()
            .filter(|(file, _, _)| file == path)
            .map(|(_, number, _)| number)
            .collect();
        assert_eq!(numbers, (1..=50).collect::<Vec<u64>>());
    }
}

#[test]
fn each_command_announces_what_it_returns() {
    let (workspace, _disk, announced) = announcing_over_version_a();
    let insert = InsertNodeRequest {
        file: file(A_PATH),
        beside: Beside::After(held_at(&workspace, A_PATH, AT)),
        text: "fn new() {}".to_string(),
        author: Author::Person,
    };
    let inserted = insert_node(&workspace, &insert).unwrap();
    assert_announced(&announced, &inserted.events);

    let delete_the_new_node = DeleteNodeRequest {
        file: file(A_PATH),
        node: held(inserted.nodes[0].id),
        author: Author::Person,
    };
    let deleted = delete_node(&workspace, &delete_the_new_node).unwrap();
    assert_announced(&announced, &deleted.events);

    let created = create(&workspace, ONE, SMALL_TEXT).unwrap();
    assert_announced(&announced, &created.events);

    let saved = save(&workspace).unwrap();
    assert_announced(&announced, &saved);

    let renamed = rename(&workspace, ONE, TWO).unwrap();
    assert_announced(&announced, &renamed);

    replace_whole(&workspace, TWO, OTHER_TEXT);
    announced.take();
    let discarded = discard(&workspace, TWO).unwrap();
    assert_announced(&announced, &discarded);

    let gone = delete(&workspace, TWO);
    assert_announced(&announced, &gone);
}

#[test]
fn a_disk_change_and_the_edit_after_it_are_both_announced() {
    let (workspace, disk, announced) = Workspace::in_memory_announcing();
    disk.write(ONE, SMALL_TEXT);
    open_and_saved(&workspace, &announced, ONE, OTHER_TEXT);
    disk.write(ONE, "fn from_the_disk() {}\n");

    let events = replace_whole(&workspace, ONE, SMALL_TEXT);

    assert_eq!(
        said_of(&events),
        [
            (ONE.to_string(), 2, Author::Disk),
            (ONE.to_string(), 3, Author::Person),
        ]
    );
    assert_announced(&announced, &events);
}

#[test]
fn a_disk_change_taken_in_by_a_refused_command_is_announced() {
    let (workspace, disk, announced) = announcing_over_version_a();
    let now_in_a = held_at(&workspace, A_PATH, NOW);
    open_and_saved(&workspace, &announced, A_PATH, VERSION_A);
    disk.write(A_PATH, &VERSION_D);

    let refused = replace(&workspace, A_PATH, now_in_a.clone(), NOW_COMMENTED);

    assert!(matches!(refused, Err(Refusal::ReadAgain(_))), "{refused:?}");
    let events = announced.take();
    assert_eq!(said_of(&events), [(A_PATH.to_string(), 2, Author::Disk)]);
    let Event::FileChanged { text, .. } = &events[0] else {
        unreachable!();
    };
    assert_eq!(text.to_string(), *VERSION_D);

    // It is kept, so the same command refused again has nothing more to tell.
    replace(&workspace, A_PATH, now_in_a, NOW_COMMENTED).unwrap_err();
    assert_eq!(announced.take(), []);
}

/// A rename looks at both paths, and each look may take a change in.
#[test]
fn a_refused_rename_announces_what_both_looks_took_in() {
    let (workspace, disk, announced) = Workspace::in_memory_announcing();
    for path in [ONE, TWO] {
        disk.write(path, SMALL_TEXT);
        open_and_saved(&workspace, &announced, path, OTHER_TEXT);
        disk.write(path, "fn from_the_disk() {}\n");
    }

    let refused = rename(&workspace, ONE, TWO);

    assert_eq!(refused, Err(Refusal::AlreadyThere { file: file(TWO) }));
    assert_eq!(
        said_of(&announced.take()),
        [
            (ONE.to_string(), 2, Author::Disk),
            (TWO.to_string(), 2, Author::Disk),
        ]
    );
}

#[test]
fn a_refused_create_announces_what_its_look_took_in() {
    let (workspace, disk, announced) = Workspace::in_memory_announcing();
    disk.write(ONE, SMALL_TEXT);
    open_and_saved(&workspace, &announced, ONE, OTHER_TEXT);
    disk.write(ONE, "fn from_the_disk() {}\n");

    let refused = create(&workspace, ONE, SMALL_TEXT);

    assert_eq!(refused, Err(Refusal::AlreadyThere { file: file(ONE) }));
    assert_eq!(
        said_of(&announced.take()),
        [(ONE.to_string(), 2, Author::Disk)]
    );
}

/// The files written before a save stops are saved, though the reply is a refusal.
#[test]
fn a_save_that_stops_part_way_announces_the_files_it_wrote() {
    let (workspace, disk, announced) = Workspace::in_memory_announcing();
    create(&workspace, ONE, SMALL_TEXT).unwrap();
    create(&workspace, TWO, SMALL_TEXT).unwrap();
    announced.take();
    disk.appears_at_next_new_file(TWO, OTHER_TEXT);

    let refused = save(&workspace);

    assert!(
        matches!(refused, Err(Refusal::SavedInPart { .. })),
        "{refused:?}"
    );
    assert_eq!(
        announced.take(),
        [Event::FileSaved {
            file: file(ONE),
            version: Text::new(SMALL_TEXT).version(),
            author: Author::Person,
        }]
    );
}

#[test]
fn a_refused_command_that_took_nothing_in_announces_nothing() {
    let (workspace, _disk, announced) = announcing_over_version_a();
    let now_in_a = held_at(&workspace, A_PATH, NOW);
    replace(&workspace, A_PATH, now_in_a.clone(), NOW_COMMENTED).unwrap();
    announced.take();

    let refused = replace(&workspace, A_PATH, now_in_a, NOW_COMMENTED);

    assert!(
        matches!(refused, Err(Refusal::NodeChanged { .. })),
        "{refused:?}"
    );
    assert_eq!(announced.take(), []);
}

#[test]
fn a_query_announces_nothing_and_leaves_the_disk_change_to_a_command() {
    let (workspace, disk, announced) = Workspace::in_memory_announcing();
    disk.write(ONE, SMALL_TEXT);
    open_and_saved(&workspace, &announced, ONE, OTHER_TEXT);
    disk.write(ONE, "fn from_the_disk() {}\n");

    id_at(&workspace, ONE, 0);

    assert_eq!(announced.take(), []);
    create(&workspace, ONE, SMALL_TEXT).unwrap_err();
    assert_eq!(
        said_of(&announced.take()),
        [(ONE.to_string(), 2, Author::Disk)]
    );
}

/// `a.yml` and `a.yaml` are of one language, `a.md` is of another: the numbers go on under both.
#[test]
fn a_rename_keeps_the_numbers() {
    let (workspace, disk, announced) = Workspace::in_memory_announcing();
    disk.write("a.yml", "a: 1\n");
    replace_whole(&workspace, "a.yml", "a: 2\n");
    rename(&workspace, "a.yml", "a.yaml").unwrap();
    replace_whole(&workspace, "a.yaml", "a: 3\n");
    rename(&workspace, "a.yaml", "a.md").unwrap();
    announced.take();

    replace_whole(&workspace, "a.md", "a: 4\n");

    assert_eq!(
        said_of(&announced.take()),
        [("a.md".to_string(), 3, Author::Person)]
    );
}

#[test]
fn a_file_deleted_and_made_again_goes_on_from_its_last_number() {
    let (workspace, disk) = Workspace::in_memory();
    disk.write(ONE, SMALL_TEXT);
    assert_eq!(change(&workspace, ONE, OTHER_TEXT), 1);
    delete(&workspace, ONE);
    // The file made is change 2.
    create(&workspace, ONE, SMALL_TEXT).unwrap();

    // Made once more it is change 3, though the text is the same.
    delete(&workspace, ONE);
    create(&workspace, ONE, SMALL_TEXT).unwrap();

    assert_eq!(change(&workspace, ONE, OTHER_TEXT), 4);
}

#[test]
fn a_new_file_discarded_and_made_again_goes_on_from_its_last_number() {
    let (workspace, _disk) = Workspace::in_memory();
    create(&workspace, ONE, SMALL_TEXT).unwrap();
    assert_eq!(change(&workspace, ONE, OTHER_TEXT), 1);
    discard(&workspace, ONE).unwrap();
    // The second file is change 2.
    create(&workspace, ONE, SMALL_TEXT).unwrap();

    assert_eq!(change(&workspace, ONE, OTHER_TEXT), 3);
}

/// The discard closes the file and gives no change, so only the number shows that an edit made
/// before it is not one made after.
#[test]
fn a_file_closed_by_a_discard_as_it_is_gone_goes_on_from_its_last_number() {
    let (workspace, disk) = Workspace::in_memory();
    disk.write(ONE, SMALL_TEXT);
    assert_eq!(change(&workspace, ONE, OTHER_TEXT), 1);
    disk.delete(ONE);
    assert_eq!(discard(&workspace, ONE), Err(no_such_file(ONE)));
    disk.write(ONE, SMALL_TEXT);

    // The return of the file is change 2.
    assert_eq!(change(&workspace, ONE, OTHER_TEXT), 3);
}

#[test]
fn a_file_closed_by_a_look_as_it_is_gone_goes_on_from_its_last_number() {
    let (workspace, disk) = Workspace::in_memory();
    disk.write(ONE, SMALL_TEXT);
    assert_eq!(change(&workspace, ONE, OTHER_TEXT), 1);
    save(&workspace).unwrap();
    let node = held_at(&workspace, ONE, 0);
    disk.delete(ONE);
    let refused = replace(&workspace, ONE, node, SMALL_TEXT);
    assert_eq!(refused, Err(no_such_file(ONE)));
    disk.write(ONE, SMALL_TEXT);

    // The return of the file is change 2.
    assert_eq!(change(&workspace, ONE, OTHER_TEXT), 3);
}

/// The look finds the file gone and closes it, and the same create then makes it again.
#[test]
fn a_file_closed_and_made_again_by_one_create_goes_on_from_its_last_number() {
    let (workspace, disk) = Workspace::in_memory();
    disk.write(ONE, SMALL_TEXT);
    assert_eq!(change(&workspace, ONE, OTHER_TEXT), 1);
    save(&workspace).unwrap();
    disk.delete(ONE);

    // The new file is change 2.
    create(&workspace, ONE, SMALL_TEXT).unwrap();

    assert_eq!(change(&workspace, ONE, OTHER_TEXT), 3);
}

/// The renamed file has 1 change and the new path had 3, and then the other way round.
#[test]
fn a_rename_goes_on_from_the_higher_of_the_two_paths_last_numbers() {
    for (changes_of_the_file, changes_of_the_new_path) in [(1, 3), (3, 1)] {
        let (workspace, disk) = Workspace::in_memory();
        disk.write(ONE, SMALL_TEXT);
        disk.write(TWO, SMALL_TEXT);
        change_times(&workspace, ONE, changes_of_the_file);
        change_times(&workspace, TWO, changes_of_the_new_path);
        delete(&workspace, TWO);

        rename(&workspace, ONE, TWO).unwrap();

        assert_eq!(change(&workspace, TWO, OTHER_TEXT), 4);
        // The file made at the old path is a change too, from the text that went from there.
        create(&workspace, ONE, SMALL_TEXT).unwrap();
        let next_at_the_old_path = change(&workspace, ONE, OTHER_TEXT);
        assert_eq!(next_at_the_old_path, changes_of_the_file + 2);
    }
}

#[test]
fn a_rename_to_another_language_goes_on_from_the_higher_number_too() {
    let (workspace, disk) = Workspace::in_memory();
    disk.write("a.md", "a: 1\n");
    disk.write("a.yaml", "a: 1\n");
    change_times(&workspace, "a.md", 1);
    change_times(&workspace, "a.yaml", 3);
    delete(&workspace, "a.yaml");

    rename(&workspace, "a.md", "a.yaml").unwrap();

    assert_eq!(change(&workspace, "a.yaml", "a: 2\n"), 4);
}

/// The file was never open, and the path it went to had 2 changes, of a file that was deleted. So the
/// path has a last number though its file is closed.
#[test]
fn a_rename_of_a_file_not_open_takes_its_last_number_along() {
    let (workspace, disk) = Workspace::in_memory();
    disk.write(ONE, SMALL_TEXT);
    disk.write(TWO, SMALL_TEXT);
    change_times(&workspace, TWO, 2);
    delete(&workspace, TWO);
    rename(&workspace, ONE, TWO).unwrap();

    rename(&workspace, TWO, ONE).unwrap();

    assert_eq!(change(&workspace, ONE, OTHER_TEXT), 3);
}

/// The rename finds the file there again. That is change 3, and the file is open from then on.
#[test]
fn a_rename_of_a_file_that_came_back_goes_on_from_its_return() {
    let (workspace, disk) = Workspace::in_memory();
    disk.write(ONE, SMALL_TEXT);
    change_times(&workspace, ONE, 2);
    disk.delete(ONE);
    assert_eq!(discard(&workspace, ONE), Err(no_such_file(ONE)));
    disk.write(ONE, SMALL_TEXT);

    rename(&workspace, ONE, TWO).unwrap();

    assert_eq!(change(&workspace, TWO, OTHER_TEXT), 4);
}

#[test]
fn a_path_never_open_before_starts_at_1() {
    let (workspace, disk) = Workspace::in_memory();
    disk.write(ONE, SMALL_TEXT);
    change_times(&workspace, ONE, 2);
    delete(&workspace, ONE);
    disk.write(TWO, SMALL_TEXT);

    assert_eq!(change(&workspace, TWO, OTHER_TEXT), 1);
}

#[test]
fn wait_gives_the_events_of_a_command_on_another_thread() {
    let (workspace, _disk, announced) = Workspace::in_memory_announcing();

    let waited = thread::scope(|scope| {
        let waiting = scope.spawn(|| announced.wait());
        create(&workspace, ONE, SMALL_TEXT).unwrap();
        waiting.join().unwrap()
    });

    assert_eq!(
        waited,
        Some(Heard {
            events: vec![Event::FileCreated {
                file: file(ONE),
                version: Text::new(SMALL_TEXT).version(),
                text: Text::new(SMALL_TEXT),
                last_change: LastChange::NoneYet,
                author: Author::Person,
            }],
            disk_changed: false,
        })
    );
}

#[test]
fn wait_gives_none_once_ended() {
    let (_workspace, _disk, announced) = Workspace::in_memory_announcing();

    announced.end();

    assert_eq!(announced.wait(), None);
}

#[test]
fn what_waits_at_the_end_is_given_before_none() {
    let (workspace, _disk, announced) = Workspace::in_memory_announcing();
    let created = create(&workspace, ONE, SMALL_TEXT).unwrap();

    announced.end();

    let heard = Heard {
        events: created.events,
        disk_changed: false,
    };
    assert_eq!(announced.wait(), Some(heard));
    assert_eq!(announced.wait(), None);
}

#[test]
fn a_thread_that_waits_is_let_go_by_the_end() {
    let (_workspace, _disk, announced) = Workspace::in_memory_announcing();

    let waited = thread::scope(|scope| {
        let waiting = scope.spawn(|| announced.wait());
        announced.end();
        waiting.join().unwrap()
    });

    assert_eq!(waited, None);
}

/// A workspace goes on as before when nobody listens to it any more.
#[test]
fn a_command_works_once_the_announced_is_dropped() {
    let (workspace, _disk, announced) = announcing_over_version_a();
    drop(announced);
    let now = held_at(&workspace, A_PATH, NOW);

    let commented = replace(&workspace, A_PATH, now, NOW_COMMENTED).unwrap();

    assert_eq!(
        said_of(&commented.events),
        [(A_PATH.to_string(), 1, Author::Person)]
    );
}

/// Whoever has taken as many as were announced at some moment has followed all that happened before it.
#[test]
fn what_is_announced_and_what_is_taken_is_counted() {
    let (workspace, _disk, announced) = Workspace::in_memory_announcing();
    assert_eq!(events_announced(&workspace), EventsAnnounced(0));

    let made = create(&workspace, ONE, SMALL_TEXT).unwrap().events.len() as u64;
    assert_eq!(events_announced(&workspace), EventsAnnounced(made));
    assert_eq!(announced.taken_up_to(), EventsAnnounced(0));

    announced.wait().unwrap();
    assert_eq!(announced.taken_up_to(), EventsAnnounced(made));
    change(&workspace, ONE, OTHER_TEXT);
    assert_eq!(announced.taken_up_to(), EventsAnnounced(made));
    announced.take();
    assert_eq!(announced.taken_up_to(), events_announced(&workspace));
}
