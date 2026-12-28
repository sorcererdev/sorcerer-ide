//! `edit_text` (§5.2 of the window design): typed edits, each a range measured in a version the
//! author held. They are applied exactly, wherever their bytes are now, and nothing is parsed.

mod support;

use std::ops::Range;

use sorcerer_ide::kernel::edit::{Change, Edit};
use sorcerer_ide::kernel::hex_start::HexStart;
use sorcerer_ide::kernel::text::Text;
use sorcerer_ide::workspace::commands::discard_edits::{DiscardEditsRequest, discard_edits};
use sorcerer_ide::workspace::commands::edit_text::{
    EditTextRequest, Edited, FileEdited, edit_text, edit_text_unless_changed,
};
use sorcerer_ide::workspace::commands::rename_file::{RenameFileRequest, rename_file};
use sorcerer_ide::workspace::commands::replace_node::{ReplaceNodeRequest, replace_node};
use sorcerer_ide::workspace::commands::save_file::{SaveFileRequest, save_file};
use sorcerer_ide::workspace::commands::take_in_from_disk::take_in_from_disk;
use sorcerer_ide::workspace::main::{TestDisk, Workspace};
use sorcerer_ide::workspace::queries::file_text::file_text;
use sorcerer_ide::workspace::queries::nodes::{NodesRequest, nodes};
use sorcerer_ide::workspace::queries::unsaved_files::unsaved_files;
use sorcerer_ide::workspace::{
    Author, Event, FilePath, FileText, KEPT_CHANGES, LastChange, LastChanges, Refusal,
    SessionNumber, TextEdit, TimeOfTheVersion,
};
use support::{A_PATH, AT_RENAMED, VERSION_A, VERSION_D, file_changed, held};

/// Nodes of version A, by their position.
const AT: u32 = 88;
const NOW: u32 = 106;

/// `now` with another body: the bytes of `time` in `self.time` are gone.
const NOW_REWRITTEN: &str = "fn now(&self) -> SystemTime {\n        self.instant\n    }";

/// The versions of the design's example, as an author names them.
const A: &str = "5613ed51";
const B: &str = "769010e9";
const C: &str = "f7dc094e";

/// A small file of a kind with no grammar, and its text.
const NOTES: &str = "notes.txt";
const LETTERS: &str = "abcdefghijklmnopqrstuvwxyz";

const AGENT: Author = Author::Session(SessionNumber::FIRST);

/// A workspace whose disk holds version A at its path, and that disk.
fn over_version_a() -> (Workspace, TestDisk) {
    over(A_PATH, VERSION_A)
}

fn over(path: &str, text: &str) -> (Workspace, TestDisk) {
    let (workspace, disk) = Workspace::in_memory();
    disk.write(path, text);
    (workspace, disk)
}

fn file(path: &str) -> FilePath {
    FilePath::new(path).unwrap()
}

/// The first 8 digits of the version of `text`.
fn version_of(text: &str) -> String {
    Text::new(text).version().to_string()[..8].to_string()
}

/// The edit that puts `text` in place of `range` of the file at `path`, measured in `version`.
fn edit(path: &str, version: &str, range: Range<usize>, text: &str) -> TextEdit {
    TextEdit {
        file: file(path),
        version: HexStart::parse(version).unwrap(),
        range,
        time: TimeOfTheVersion::Latest,
        text: text.to_string(),
    }
}

fn send(workspace: &Workspace, edits: Vec<TextEdit>) -> Result<Edited, Refusal> {
    let request = EditTextRequest {
        edits,
        author: Author::Person,
    };
    edit_text(workspace, &request)
}

/// Sends one edit, and gives what became of its file.
fn type_one(workspace: &Workspace, edit: TextEdit) -> Result<FileEdited, Refusal> {
    let edited = send(workspace, vec![edit])?;
    let [file] = edited.files.as_slice() else {
        panic!("not one file: {edited:?}");
    };
    Ok(file.clone())
}

fn text_now(workspace: &Workspace, path: &str) -> FileText {
    file_text(workspace, &file(path)).unwrap()
}

/// The agent replaces the node at `position` of version A.
fn agent_replaces(workspace: &Workspace, position: u32, text: &str) {
    let every_node = NodesRequest {
        file: file(A_PATH),
        kind: None,
        lines: None,
    };
    let id = nodes(workspace, &every_node).unwrap()[position as usize].id;
    let request = ReplaceNodeRequest {
        file: file(A_PATH),
        node: held(id),
        text: text.to_string(),
        author: AGENT,
    };
    replace_node(workspace, &request).unwrap();
}

fn save(workspace: &Workspace) {
    let request = SaveFileRequest {
        file: None,
        author: Author::Person,
    };
    save_file(workspace, &request).unwrap();
}

fn text_changed(path: &str) -> Refusal {
    Refusal::TextChanged { file: file(path) }
}

fn no_such_range(path: &str) -> Refusal {
    Refusal::NoSuchRange { file: file(path) }
}

fn edits_overlap(path: &str) -> Refusal {
    Refusal::EditsOverlap { file: file(path) }
}

#[test]
fn a_typed_edit_is_applied_though_the_text_no_longer_parses() {
    let (workspace, _disk) = over_version_a();

    let typed = type_one(&workspace, edit(A_PATH, A, 1037..1037, "(")).unwrap();

    assert_eq!(typed.file, file(A_PATH));
    assert!(typed.version.to_string().starts_with(B));
    assert_eq!(typed.number.get(), 1);
    let now = text_now(&workspace, A_PATH);
    assert_eq!(now.text.len(), 1047);
    assert_eq!(now.version, typed.version);
    assert!(now.unsaved);
}

#[test]
fn the_second_edit_gives_version_c() {
    let (workspace, _disk) = over_version_a();
    type_one(&workspace, edit(A_PATH, A, 1037..1037, "(")).unwrap();

    let typed = type_one(&workspace, edit(A_PATH, B, 1038..1038, ")")).unwrap();

    assert!(typed.version.to_string().starts_with(C));
    assert_eq!(typed.number.get(), 2);
    assert_eq!(typed.since.len(), 1);
    assert_eq!(text_now(&workspace, A_PATH).text.len(), 1048);
}

#[test]
fn an_edit_measured_in_an_older_version_lands_where_its_bytes_are() {
    let (workspace, _disk) = over_version_a();
    agent_replaces(&workspace, AT, AT_RENAMED);
    let after_the_agent = text_now(&workspace, A_PATH);

    let typed = type_one(&workspace, edit(A_PATH, A, 1037..1037, "(")).unwrap();

    let expected = after_the_agent.text.replace("self.time", "self.time(");
    assert_eq!(text_now(&workspace, A_PATH).text, expected);
    let [agents, own] = typed.since.as_slice() else {
        panic!("not two changes: {:?}", typed.since);
    };
    assert_eq!((agents.number.get(), agents.author), (1, AGENT));
    assert_eq!(agents.new, after_the_agent.version);
    assert_eq!((own.number.get(), own.author), (2, Author::Person));
    assert_eq!((own.old, own.new), (agents.new, typed.version));
    assert_eq!(own.number, typed.number);
}

#[test]
fn two_authors_at_one_point_are_put_in_order() {
    let (workspace, _disk) = over_version_a();

    type_one(&workspace, edit(A_PATH, A, 1037..1037, "x")).unwrap();
    type_one(&workspace, edit(A_PATH, A, 1037..1037, "y")).unwrap();

    let now = text_now(&workspace, A_PATH).text;
    assert_eq!(now, VERSION_A.replace("self.time", "self.timexy"));
}

#[test]
fn a_range_whose_bytes_changed_is_refused() {
    let (workspace, _disk) = over_version_a();
    agent_replaces(&workspace, NOW, NOW_REWRITTEN);
    let the_agents = text_now(&workspace, A_PATH);

    let refused = type_one(&workspace, edit(A_PATH, A, 1033..1037, ""));

    assert_eq!(refused, Err(text_changed(A_PATH)));
    assert_eq!(text_now(&workspace, A_PATH), the_agents);
}

#[test]
fn a_range_with_text_put_inside_it_since_is_refused() {
    let (workspace, _disk) = over(NOTES, LETTERS);
    let first = version_of(LETTERS);
    type_one(&workspace, edit(NOTES, &first, 5..5, "-")).unwrap();

    let inside = type_one(&workspace, edit(NOTES, &first, 4..6, ""));
    assert_eq!(inside, Err(text_changed(NOTES)));

    // At its edge is outside it.
    type_one(&workspace, edit(NOTES, &first, 5..6, "")).unwrap();
    assert_eq!(
        text_now(&workspace, NOTES).text,
        "abcde-ghijklmnopqrstuvwxyz"
    );
}

#[test]
fn a_version_never_held_is_refused() {
    let (workspace, _disk) = over_version_a();

    let refused = type_one(&workspace, edit(A_PATH, "00000000", 0..0, "x"));

    assert_eq!(refused, Err(text_changed(A_PATH)));
}

#[test]
fn edits_of_one_file_that_name_two_versions_are_refused() {
    let (workspace, _disk) = over_version_a();
    type_one(&workspace, edit(A_PATH, A, 1037..1037, "(")).unwrap();

    let of_two_versions = vec![edit(A_PATH, A, 0..0, "x"), edit(A_PATH, B, 9..9, "y")];
    assert_eq!(send(&workspace, of_two_versions), Err(text_changed(A_PATH)));

    // Two spellings of one version are one version.
    let whole = Text::new(VERSION_A).version().to_string();
    let of_one_version = vec![edit(A_PATH, A, 0..0, "x"), edit(A_PATH, &whole, 9..9, "y")];
    assert_eq!(send(&workspace, of_one_version).unwrap().files.len(), 1);
}

/// `x` typed and taken out again gives the first text once more. An edit that names it is measured
/// in the text as it is now, not as it was before the `x`.
#[test]
fn a_version_the_file_had_twice_is_the_later_one() {
    let (workspace, _disk) = over(NOTES, LETTERS);
    let first = version_of(LETTERS);
    let typed = type_one(&workspace, edit(NOTES, &first, 5..5, "x")).unwrap();
    let with_x = typed.version.to_string();
    type_one(&workspace, edit(NOTES, &with_x, 5..6, "")).unwrap();

    let typed = type_one(&workspace, edit(NOTES, &first, 4..6, "")).unwrap();

    assert_eq!(typed.since.len(), 1);
    assert_eq!(text_now(&workspace, NOTES).text, "abcdghijklmnopqrstuvwxyz");

    // The same with changes after it: only those since the later one are followed and given.
    let typed = type_one(&workspace, edit(NOTES, &first, 0..1, "")).unwrap();
    assert_eq!(typed.since.len(), 2);
}

/// The number of the last change that the author's text held says which of the two times is meant. The
/// text before the `x` was never numbered, so a first change makes it one.
#[test]
fn a_version_the_file_had_twice_is_the_one_whose_number_is_named() {
    let (workspace, _disk) = over(NOTES, "bcde");
    let first = type_one(&workspace, edit(NOTES, &version_of("bcde"), 0..0, "a")).unwrap();
    let abcde = first.version.to_string();
    let with_x = type_one(&workspace, edit(NOTES, &abcde, 3..3, "x")).unwrap();
    let with_x = with_x.version.to_string();
    let last = type_one(&workspace, edit(NOTES, &with_x, 3..4, "")).unwrap();
    let from = |number| TextEdit {
        time: TimeOfTheVersion::Holding(LastChange::Numbered(number)),
        ..edit(NOTES, &abcde, 2..4, "")
    };

    // The `x` was put inside `2..4` after change 1.
    let touched = type_one(&workspace, from(first.number));
    let never = type_one(&workspace, from(first.number.next()));
    let of_two_times = send(
        &workspace,
        vec![from(last.number), edit(NOTES, &abcde, 0..0, "")],
    );
    let typed = type_one(&workspace, from(last.number)).unwrap();

    assert_eq!(touched, Err(text_changed(NOTES)));
    assert_eq!(never, Err(text_changed(NOTES)));
    assert_eq!(of_two_times, Err(text_changed(NOTES)));
    assert_eq!(typed.since.len(), 1);
    assert_eq!(text_now(&workspace, NOTES).text, "abe");
    let last_change = text_now(&workspace, NOTES).last_change;
    assert_eq!(last_change, LastChange::Numbered(typed.number));
}

/// A caller that worked out two edits in two files, where another author changed the second since: it
/// types in neither, and is told which file to look at.
#[test]
fn edits_unless_changed_are_refused_after_a_change_the_caller_has_not_seen() {
    let (workspace, disk) = over(NOTES, LETTERS);
    disk.write(A_PATH, VERSION_A);
    let of_notes = |text| edit(NOTES, &version_of(LETTERS), 26..26, text);
    let first = type_one(&workspace, of_notes("x")).unwrap();
    let send_as_seen = |last_of_notes| {
        let request = EditTextRequest {
            edits: vec![edit(A_PATH, A, 1037..1037, "("), of_notes("y")],
            author: Author::Person,
        };
        let seen = LastChanges::from([
            (file(A_PATH), LastChange::NoneYet),
            (file(NOTES), last_of_notes),
        ]);
        edit_text_unless_changed(&workspace, &request, &seen)
    };

    let refused = send_as_seen(LastChange::NoneYet);
    let text_then = text_now(&workspace, A_PATH).text;
    let made = send_as_seen(LastChange::Numbered(first.number)).unwrap();

    assert_eq!(refused, Err(text_changed(NOTES)));
    assert_eq!(text_then, VERSION_A);
    assert_eq!(made.files.len(), 2);
    // `edit_text` follows an edit through such a change, and so does this for a file not named.
    let none_seen = LastChanges::new();
    let request = EditTextRequest {
        edits: vec![of_notes("z")],
        author: Author::Person,
    };
    assert!(edit_text_unless_changed(&workspace, &request, &none_seen).is_ok());
}

/// The caller could not have seen a change of the disk that this very request finds. It is kept and
/// announced, and the caller, who looks again, finds it.
#[test]
fn edits_unless_changed_are_refused_after_a_change_of_the_disk_they_find() {
    let (workspace, disk) = over_version_a();
    let typed = type_one(&workspace, edit(A_PATH, A, 0..0, "\n")).unwrap();
    save(&workspace);
    disk.write(A_PATH, &VERSION_D);
    let send_as_seen = |last| {
        let request = EditTextRequest {
            edits: vec![edit(A_PATH, A, 1037..1037, "(")],
            author: Author::Person,
        };
        let seen = LastChanges::from([(file(A_PATH), LastChange::Numbered(last))]);
        edit_text_unless_changed(&workspace, &request, &seen)
    };

    assert_eq!(send_as_seen(typed.number), Err(text_changed(A_PATH)));
    assert_eq!(text_now(&workspace, A_PATH).text, *VERSION_D);
    assert!(send_as_seen(typed.number.next()).is_ok());
}

/// The numbers go on past the 10,000 changes kept. The text before the oldest kept one is a version
/// the file still has, and the one before that is not.
#[test]
fn an_edit_is_followed_through_the_changes_kept_and_no_more() {
    let (workspace, _disk) = over(NOTES, "ab");
    let mut versions = vec![version_of("ab")];
    for turn in 0..=KEPT_CHANGES as u64 {
        let latest = versions.last().unwrap();
        let typed = type_one(&workspace, edit(NOTES, latest, 0..0, "-")).unwrap();
        assert_eq!(typed.number.get(), turn + 1);
        versions.push(typed.version.to_string());
    }

    let past_the_kept = type_one(&workspace, edit(NOTES, &versions[0], 1..2, ""));
    assert_eq!(past_the_kept, Err(text_changed(NOTES)));

    // `-ab`, as many changes back as are kept.
    let oldest_kept = type_one(&workspace, edit(NOTES, &versions[1], 2..3, "")).unwrap();
    assert_eq!(oldest_kept.since.len(), KEPT_CHANGES + 1);
    let dashes = "-".repeat(KEPT_CHANGES + 1);
    assert_eq!(text_now(&workspace, NOTES).text, format!("{dashes}a"));
}

/// The text of the oldest version kept is known too, so a range past its end is refused as such.
#[test]
fn a_range_is_checked_in_the_version_it_was_measured_in() {
    let (workspace, _disk) = over(NOTES, "ab");
    let first = version_of("ab");
    let typed = type_one(&workspace, edit(NOTES, &first, 2..2, "cdef")).unwrap();

    let past_its_end = type_one(&workspace, edit(NOTES, &first, 3..3, "x"));
    assert_eq!(past_its_end, Err(no_such_range(NOTES)));

    let now = typed.version.to_string();
    type_one(&workspace, edit(NOTES, &now, 3..3, "x")).unwrap();
    assert_eq!(text_now(&workspace, NOTES).text, "abcxdef");
}

#[test]
fn two_files_are_edited_or_neither() {
    let (workspace, disk) = over_version_a();
    disk.write(NOTES, LETTERS);
    let notes = version_of(LETTERS);
    let both = |end: usize| {
        vec![
            edit(A_PATH, A, 1037..1037, "("),
            edit(NOTES, &notes, 0..end, ""),
        ]
    };

    assert_eq!(send(&workspace, both(27)), Err(no_such_range(NOTES)));
    assert_eq!(text_now(&workspace, A_PATH).text, VERSION_A);
    assert_eq!(text_now(&workspace, NOTES).text, LETTERS);
    assert_eq!(unsaved_files(&workspace).unwrap(), []);

    let edited = send(&workspace, both(26)).unwrap();
    let said: Vec<(&str, u64)> = edited
        .files
        .iter()
        .map(|edited| (edited.file.as_str(), edited.number.get()))
        .collect();
    assert_eq!(said, [(A_PATH, 1), (NOTES, 1)]);
    assert_eq!(edited.events.len(), 2);
    assert_eq!(text_now(&workspace, A_PATH).text.len(), 1047);
    assert_eq!(text_now(&workspace, NOTES).text, "");
}

#[test]
fn a_file_that_is_not_there_is_refused_and_the_other_left_alone() {
    let (workspace, _disk) = over_version_a();
    let edits = vec![edit(A_PATH, A, 1037..1037, "("), edit(NOTES, A, 0..0, "x")];

    let refused = send(&workspace, edits);

    assert_eq!(refused, Err(Refusal::NoSuchFile { file: file(NOTES) }));
    assert_eq!(text_now(&workspace, A_PATH).text, VERSION_A);
}

#[test]
fn a_range_that_splits_a_character_is_refused() {
    let text = "é: €";
    let (workspace, _disk) = over("notes.yaml", text);
    let backwards = Range { start: 2, end: 0 };

    for range in [1..1, 0..1, 0..99, backwards] {
        let refused = type_one(
            &workspace,
            edit("notes.yaml", &version_of(text), range.clone(), "x"),
        );
        assert_eq!(refused, Err(no_such_range("notes.yaml")), "{range:?}");
    }
    assert_eq!(text_now(&workspace, "notes.yaml").text, text);
}

#[test]
fn overlapping_edits_are_refused() {
    let (workspace, _disk) = over(NOTES, LETTERS);
    let first = version_of(LETTERS);
    let overlapping = [
        [5..10, 9..12],
        [9..12, 5..10],
        [5..10, 5..10],
        [5..10, 7..8],
        // A point strictly inside what the other edit takes out.
        [5..10, 7..7],
    ];

    for ranges in overlapping {
        let edits = ranges
            .iter()
            .map(|range| edit(NOTES, &first, range.clone(), "x"))
            .collect();
        assert_eq!(
            send(&workspace, edits),
            Err(edits_overlap(NOTES)),
            "{ranges:?}"
        );
    }
    assert_eq!(text_now(&workspace, NOTES).text, LETTERS);
}

#[test]
fn two_deletes_in_one_file_are_one_change() {
    let in_either_order = [[10..12, 20..22], [20..22, 10..12]];
    for ranges in in_either_order {
        let (workspace, _disk) = over(NOTES, LETTERS);
        let first = version_of(LETTERS);
        let edits = ranges.map(|range| edit(NOTES, &first, range, ""));

        let edited = send(&workspace, edits.to_vec()).unwrap();

        assert_eq!(edited.files.len(), 1);
        assert_eq!(edited.files[0].number.get(), 1);
        assert_eq!(edited.events.len(), 1);
        assert_eq!(text_now(&workspace, NOTES).text, "abcdefghijmnopqrstwxyz");
    }
}

/// The ranges are all measured in one text, whatever the edits before them add or take out, and
/// after another author's change they all move on with it.
#[test]
fn several_edits_of_one_file_are_measured_in_one_text() {
    let (workspace, _disk) = over(NOTES, LETTERS);
    let first = version_of(LETTERS);
    type_one(&workspace, edit(NOTES, &first, 0..0, ">> ")).unwrap();

    let edits = vec![
        edit(NOTES, &first, 25..26, "[last]"),
        edit(NOTES, &first, 1..3, "[two and three]"),
        edit(NOTES, &first, 10..10, "+"),
    ];
    send(&workspace, edits).unwrap();

    assert_eq!(
        text_now(&workspace, NOTES).text,
        ">> a[two and three]defghij+klmnopqrstuvwxy[last]"
    );
}

#[test]
fn edits_that_touch_are_put_in_the_order_of_their_places() {
    let (workspace, _disk) = over(NOTES, LETTERS);
    let first = version_of(LETTERS);
    let edits = vec![
        edit(NOTES, &first, 26..26, "4"),
        edit(NOTES, &first, 5..26, "-"),
        edit(NOTES, &first, 5..5, "1"),
        edit(NOTES, &first, 5..5, "2"),
    ];

    let edited = send(&workspace, edits).unwrap();

    assert_eq!(text_now(&workspace, NOTES).text, "abcde12-4");
    assert_eq!(edited.files[0].order, [2, 3, 1, 0]);
}

/// Each file counts its own edits, however those of two files are mixed in the request.
#[test]
fn the_reply_says_which_edit_sent_each_edit_made_is() {
    let (workspace, disk) = over(NOTES, LETTERS);
    disk.write("more.txt", LETTERS);
    let first = version_of(LETTERS);
    let edits = vec![
        edit(NOTES, &first, 9..9, "N0"),
        edit("more.txt", &first, 1..1, "M0"),
        edit(NOTES, &first, 2..2, "N1"),
        edit("more.txt", &first, 5..5, "M1"),
    ];

    let edited = send(&workspace, edits).unwrap();

    let orders: Vec<&[usize]> = edited.files.iter().map(|file| &file.order[..]).collect();
    assert_eq!(orders, [&[1, 0][..], &[0, 1][..]]);
}

/// Two points whose bytes another author took out land at one place, still in the order they had.
#[test]
fn points_that_land_together_keep_their_order() {
    let (workspace, _disk) = over(NOTES, LETTERS);
    let first = version_of(LETTERS);
    type_one(&workspace, edit(NOTES, &first, 5..10, "")).unwrap();
    let edits = vec![
        edit(NOTES, &first, 8..8, "2"),
        edit(NOTES, &first, 6..6, "1"),
    ];

    send(&workspace, edits).unwrap();

    assert_eq!(text_now(&workspace, NOTES).text, "abcde12klmnopqrstuvwxyz");
}

#[test]
fn the_edit_is_announced() {
    let (workspace, disk, announced) = Workspace::in_memory_announcing();
    disk.write(A_PATH, VERSION_A);

    let edited = send(&workspace, vec![edit(A_PATH, A, 1037..1037, "(")]).unwrap();

    let typed = Change {
        edits: vec![Edit::Exact {
            range: 1037..1037,
            text: "(".to_string(),
        }],
    };
    let expected = [file_changed(A_PATH, VERSION_A, typed, 1, Author::Person)];
    assert_eq!(announced.take(), expected);
    assert_eq!(edited.events, expected);
}

#[test]
fn a_disk_change_taken_in_by_a_refused_edit_is_kept_and_announced() {
    let (workspace, disk, announced) = Workspace::in_memory_announcing();
    disk.write(A_PATH, VERSION_A);
    type_one(&workspace, edit(A_PATH, A, 1037..1037, "(")).unwrap();
    save(&workspace);
    announced.take();
    disk.write(A_PATH, &VERSION_D);

    let refused = type_one(&workspace, edit(A_PATH, "00000000", 0..0, "x"));

    assert_eq!(refused, Err(text_changed(A_PATH)));
    let events = announced.take();
    let [Event::FileChanged { author, text, .. }] = events.as_slice() else {
        panic!("not one change: {events:?}");
    };
    assert_eq!(*author, Author::Disk);
    assert_eq!(text.to_string(), *VERSION_D);
}

/// The disk's change is one of those the edit is followed through, and one of those it gives.
#[test]
fn an_edit_is_followed_through_a_change_from_the_disk() {
    let (workspace, disk) = over_version_a();
    type_one(&workspace, edit(A_PATH, A, 0..0, "\n")).unwrap();
    save(&workspace);
    disk.write(A_PATH, &VERSION_D);

    let edited = send(&workspace, vec![edit(A_PATH, A, 1037..1037, "(")]).unwrap();

    let authors: Vec<Author> = edited.files[0]
        .since
        .iter()
        .map(|change| change.author)
        .collect();
    assert_eq!(authors, [Author::Person, Author::Disk, Author::Person]);
    assert_eq!(edited.events.len(), 2);
    assert_eq!(
        text_now(&workspace, A_PATH).text,
        VERSION_D.replace("self.time", "self.time(")
    );
}

#[test]
fn a_typed_edit_never_parses() {
    let (workspace, disk, parses) = Workspace::in_memory_counting_parses();
    disk.write(A_PATH, VERSION_A);
    // The first edit opens the file, and that parses the text it was opened with.
    type_one(&workspace, edit(A_PATH, A, 1037..1037, "(")).unwrap();
    assert_eq!(parses.so_far(), 1);

    type_one(&workspace, edit(A_PATH, B, 1038..1038, ")")).unwrap();
    type_one(&workspace, edit(A_PATH, A, 0..0, "\n")).unwrap();
    type_one(&workspace, edit(A_PATH, "00000000", 0..0, "x")).unwrap_err();

    assert_eq!(parses.so_far(), 1);
}

/// A small file with `x` typed at its start and taken out again: changes 1 and 2, nothing unsaved, and
/// the disk looked at by both keys.
fn typed_and_taken_out(workspace: &Workspace) {
    type_one(workspace, edit(NOTES, &version_of(LETTERS), 0..0, "x")).unwrap();
    let with_x = version_of(&format!("x{LETTERS}"));
    type_one(workspace, edit(NOTES, &with_x, 0..1, "")).unwrap();
}

/// Types `text` at the start of the small file, whose text is `now`, and gives the text after it.
fn type_before(workspace: &Workspace, now: &str, text: &str) -> String {
    type_one(workspace, edit(NOTES, &version_of(now), 0..0, text)).unwrap();
    format!("{text}{now}")
}

fn try_to_save(workspace: &Workspace) -> Result<Vec<Event>, Refusal> {
    let request = SaveFileRequest {
        file: None,
        author: Author::Person,
    };
    save_file(workspace, &request)
}

#[test]
fn ten_keys_read_the_file_once() {
    let (workspace, disk) = over(NOTES, LETTERS);

    let after = (0..10).fold(LETTERS.to_string(), |now, _| {
        type_before(&workspace, &now, "x")
    });

    assert_eq!(disk.reads_of(NOTES), 1);
    assert_eq!(text_now(&workspace, NOTES).text, after);
}

/// The text written has the length of the one before, so only the time of the change tells.
#[test]
fn a_key_after_a_write_on_disk_takes_it_in() {
    let (workspace, disk) = over(NOTES, LETTERS);
    typed_and_taken_out(&workspace);
    let capitals = LETTERS.to_uppercase();
    disk.write(NOTES, &capitals);

    let edited = send(
        &workspace,
        vec![edit(NOTES, &version_of(LETTERS), 26..26, "!")],
    )
    .unwrap();

    let authors_and_numbers: Vec<(Author, u64)> = edited
        .events
        .iter()
        .map(|event| match event {
            Event::FileChanged { author, number, .. } => (*author, number.get()),
            other => panic!("not a change: {other:?}"),
        })
        .collect();
    assert_eq!(
        authors_and_numbers,
        [(Author::Disk, 3), (Author::Person, 4)]
    );
    assert_eq!(text_now(&workspace, NOTES).text, format!("{capitals}!"));
}

/// Another program writes the file just after the first key has read it. What the core remembers of the
/// disk is from before that read, so the write shows, though the edits typed meanwhile hid it at first.
#[test]
fn a_write_while_a_key_reads_the_file_is_found_by_a_later_key() {
    let (workspace, disk) = over(NOTES, LETTERS);
    let capitals = LETTERS.to_uppercase();
    disk.is_written_after_the_next_read(NOTES, &capitals);
    typed_and_taken_out(&workspace);

    let edited = send(
        &workspace,
        vec![edit(NOTES, &version_of(LETTERS), 26..26, "!")],
    )
    .unwrap();

    assert_eq!(edited.events.len(), 2);
    assert_eq!(text_now(&workspace, NOTES).text, format!("{capitals}!"));
}

#[test]
fn a_save_reads_the_file_whatever_the_stamp() {
    let (workspace, disk) = over(NOTES, LETTERS);
    type_before(&workspace, LETTERS, "x");
    let read_by_the_key = disk.reads_of(NOTES);

    save(&workspace);

    assert_eq!((read_by_the_key, disk.reads_of(NOTES)), (1, 2));
}

/// What lies on the disk after a save may be another program's already, so a save remembers nothing of
/// it, nor is anything kept through a discard. The next key reads the file, after a rename too, and those
/// that follow it do not.
#[test]
fn the_first_key_after_a_save_a_rename_or_a_discard_reads_the_file() {
    let x_typed = format!("x{LETTERS}");
    let renamed = "renamed.txt";
    let reads_of_two_keys = |happens: &dyn Fn(&Workspace), path: &str, now: &str| {
        let (workspace, disk) = over(NOTES, LETTERS);
        type_before(&workspace, LETTERS, "x");
        happens(&workspace);
        let before = disk.reads_of(path);
        type_one(&workspace, edit(path, &version_of(now), 0..0, "y")).unwrap();
        let first = disk.reads_of(path) - before;
        type_one(&workspace, edit(path, &version_of(now), 0..0, "z")).unwrap();
        (first, disk.reads_of(path) - before - first)
    };
    let rename = |workspace: &Workspace| {
        let request = RenameFileRequest {
            file: file(NOTES),
            to: file(renamed),
            author: Author::Person,
        };
        rename_file(workspace, &request).unwrap();
    };
    let discard = |workspace: &Workspace| {
        let request = DiscardEditsRequest {
            file: file(NOTES),
            author: Author::Person,
        };
        discard_edits(workspace, &request).unwrap();
    };

    assert_eq!(reads_of_two_keys(&save, NOTES, &x_typed), (1, 0), "save");
    assert_eq!(
        reads_of_two_keys(&rename, renamed, &x_typed),
        (1, 0),
        "rename"
    );
    assert_eq!(
        reads_of_two_keys(&discard, NOTES, LETTERS),
        (1, 0),
        "discard"
    );
}

/// The disk moved under unsaved edits. That is read once, and still known after keys that read
/// nothing: the save is refused.
#[test]
fn keys_over_a_disk_that_moved_read_it_once_and_the_save_is_refused() {
    let another_text: &[u8] = b"another text";
    let not_text: &[u8] = &[0xff, 0xfe];
    for bytes in [another_text, not_text] {
        let (workspace, disk) = over(NOTES, LETTERS);
        let now = type_before(&workspace, LETTERS, "x");
        disk.write_bytes(NOTES, bytes);

        let now = type_before(&workspace, &now, "y");
        type_before(&workspace, &now, "z");

        assert_eq!(disk.reads_of(NOTES), 2, "{bytes:?}");
        let refused = Refusal::ChangedOnDisk { file: file(NOTES) };
        assert_eq!(try_to_save(&workspace), Err(refused), "{bytes:?}");
    }
}

/// The disk moved to `yx…` under `x…`, and then the person types that very `y`. The disk holds the text
/// held, as the next key finds without a read, so what is typed after it can be saved.
#[test]
fn a_key_finds_that_the_disk_holds_the_text_held_by_now() {
    let (workspace, disk) = over(NOTES, LETTERS);
    let with_x = type_before(&workspace, LETTERS, "x");
    disk.write(NOTES, &format!("y{with_x}"));
    let end = with_x.len();
    type_one(&workspace, edit(NOTES, &version_of(&with_x), end..end, "z")).unwrap();
    let with_z = version_of(&format!("{with_x}z"));
    type_one(&workspace, edit(NOTES, &with_z, end..end + 1, "")).unwrap();
    let as_on_the_disk = type_before(&workspace, &with_x, "y");

    let after = type_before(&workspace, &as_on_the_disk, "w");

    assert_eq!(disk.reads_of(NOTES), 2);
    assert!(try_to_save(&workspace).is_ok());
    assert_eq!(disk.read(NOTES), Some(after));
}

/// The same bytes written again are another state of the disk. The look that finds them is told to
/// nobody and has no number, and the keys after it read nothing.
#[test]
fn a_look_that_finds_the_same_bytes_written_again_is_no_change() {
    let (workspace, disk, announced) = Workspace::in_memory_announcing();
    disk.write(NOTES, LETTERS);
    typed_and_taken_out(&workspace);
    announced.take();
    disk.write(NOTES, LETTERS);
    disk.tell_something_changed();

    take_in_from_disk(&workspace).unwrap();
    let told = announced.take();
    let read = disk.reads_of(NOTES);
    let typed = type_one(&workspace, edit(NOTES, &version_of(LETTERS), 0..0, "x")).unwrap();

    assert_eq!(told, []);
    assert_eq!(typed.number.get(), 3);
    assert_eq!((read, disk.reads_of(NOTES)), (2, 2));
}

#[test]
fn no_edits_change_nothing() {
    let (workspace, _disk) = over_version_a();

    let edited = send(&workspace, Vec::new()).unwrap();

    assert_eq!((edited.files, edited.events), (Vec::new(), Vec::new()));
}

#[test]
fn the_refusals_say_what_happened() {
    assert_eq!(
        text_changed(NOTES).text(),
        "the text of notes.txt changed where this edit was made: read it again."
    );
    assert_eq!(
        no_such_range(NOTES).text(),
        "notes.txt has no such range of bytes."
    );
    assert_eq!(
        edits_overlap(NOTES).text(),
        "two edits of notes.txt overlap."
    );
}
