//! `take_back` (§5.3 of the window design): typed edits taken back, each where its bytes are now, or
//! refused when somebody else's change is in the way.

mod support;

use std::ops::Range;

use sorcerer_ide::kernel::edit::{Change, Edit};
use sorcerer_ide::kernel::hex_start::HexStart;
use sorcerer_ide::kernel::text::Text;
use sorcerer_ide::workspace::commands::create_file::{CreateFileRequest, create_file};
use sorcerer_ide::workspace::commands::discard_edits::{DiscardEditsRequest, discard_edits};
use sorcerer_ide::workspace::commands::edit_text::{EditTextRequest, edit_text};
use sorcerer_ide::workspace::commands::rename_file::{RenameFileRequest, rename_file};
use sorcerer_ide::workspace::commands::replace_node::{ReplaceNodeRequest, replace_node};
use sorcerer_ide::workspace::commands::save_file::{SaveFileRequest, save_file};
use sorcerer_ide::workspace::commands::settle::settle;
use sorcerer_ide::workspace::commands::take_back::{
    Reversal, TakeBackRequest, TakenBack, TypedEdit, take_back, take_back_telling_since,
};
use sorcerer_ide::workspace::main::{TestDisk, Workspace};
use sorcerer_ide::workspace::queries::file_text::file_text;
use sorcerer_ide::workspace::queries::read_node::{ReadNodeRequest, read_node};
use sorcerer_ide::workspace::queries::unsaved_files::unsaved_files;
use sorcerer_ide::workspace::{
    Author, ChangeMade, ChangeNumber, Event, FilePath, HeldNode, KEPT_CHANGES, LastChange,
    LastChanges, Refusal, SessionNumber, TextEdit, TimeOfTheVersion,
};
use support::lines_of_nodes::{NodesRequest, nodes};
use support::{A_PATH, AT_RENAMED, VERSION_A, VERSION_D, file_changed, held, taking_back};

/// `at` in version A, by its position.
const AT: u32 = 88;

/// The end of `self.time` in version A, where the design's example types, and the bytes of `time`.
const AFTER_SELF_TIME: usize = 1037;
const TIME: Range<usize> = 1033..1037;

/// A small file of a kind with no grammar, and its text.
const NOTES: &str = "notes.txt";
const LETTERS: &str = "abcdefghijklmnopqrstuvwxyz";

const PERSON: Author = Author::Person;
const AGENT: Author = Author::Session(SessionNumber::FIRST);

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

fn session(number: u64) -> Author {
    Author::Session((1..number).fold(SessionNumber::FIRST, |latest, _| latest.next()))
}

fn number(count: u64) -> ChangeNumber {
    (1..count).fold(ChangeNumber::FIRST, |latest, _| latest.next())
}

/// The typed edit with this number of the file at `path`.
fn typed(path: &str, count: u64) -> TypedEdit {
    TypedEdit {
        file: file(path),
        number: number(count),
    }
}

/// `author` puts `text` in place of `range` of the file as it is now. Gives the edit's number.
fn type_as(
    author: Author,
    workspace: &Workspace,
    path: &str,
    range: Range<usize>,
    text: &str,
) -> u64 {
    let now = file_text(workspace, &file(path)).unwrap();
    let edit = TextEdit {
        file: file(path),
        version: HexStart::parse(&now.version.to_string()).unwrap(),
        range,
        time: TimeOfTheVersion::Latest,
        text: text.to_string(),
    };
    let edits = vec![edit];
    let edited = edit_text(workspace, &EditTextRequest { edits, author }).unwrap();
    edited.files[0].number.get()
}

fn type_in(workspace: &Workspace, path: &str, range: Range<usize>, text: &str) -> u64 {
    type_as(PERSON, workspace, path, range, text)
}

/// The person takes back the edits with these numbers of the file at `path`.
fn undo(workspace: &Workspace, path: &str, counts: &[u64]) -> Result<TakenBack, Refusal> {
    let edits = counts.iter().map(|count| typed(path, *count)).collect();
    undo_each(workspace, edits)
}

fn undo_each(workspace: &Workspace, edits: Vec<TypedEdit>) -> Result<TakenBack, Refusal> {
    let author = PERSON;
    take_back(workspace, &TakeBackRequest { edits, author })
}

/// The numbers of the edits taken back and of the edits that did it, in order.
fn made(taken_back: &TakenBack) -> Vec<(u64, u64)> {
    taken_back
        .made
        .iter()
        .map(|reversal| (reversal.taken_back.number.get(), reversal.by.number.get()))
        .collect()
}

/// The numbers of the edits that did it: taking those back is the redo.
fn reversals(taken_back: &TakenBack) -> Vec<u64> {
    made(taken_back).into_iter().map(|(_, by)| by).collect()
}

fn text_now(workspace: &Workspace, path: &str) -> String {
    file_text(workspace, &file(path)).unwrap().text
}

fn version_now(workspace: &Workspace, path: &str) -> String {
    let now = file_text(workspace, &file(path)).unwrap();
    now.version.to_string()[..8].to_string()
}

fn id_in_version_a(position: u32, hash: &str) -> HeldNode {
    HeldNode {
        position,
        version: HexStart::parse("5613ed51").unwrap(),
        hash: HexStart::parse(hash).unwrap(),
    }
}

/// The agent replaces `at`, near the top of version A, by itself with its parameter renamed.
fn agent_renames_the_parameter_of_at(workspace: &Workspace) {
    let every_node = NodesRequest {
        file: file(A_PATH),
        kind: None,
        lines: None,
    };
    let at = nodes(workspace, &every_node).unwrap()[AT as usize].id;
    let request = ReplaceNodeRequest {
        file: file(A_PATH),
        node: held(at),
        text: AT_RENAMED.to_string(),
        author: AGENT,
    };
    replace_node(workspace, &request).unwrap();
}

/// Version A with `at` replaced by [`AT_RENAMED`].
fn version_a_with_at_renamed() -> String {
    VERSION_A.replace(
        "pub fn at(time: SystemTime) -> Self {\n        Self { time }\n    }",
        AT_RENAMED,
    )
}

fn save(workspace: &Workspace) {
    let request = SaveFileRequest {
        file: None,
        author: PERSON,
    };
    save_file(workspace, &request).unwrap();
}

fn changed_since(path: &str, author: Author) -> Refusal {
    Refusal::ChangedSince {
        file: file(path),
        author,
    }
}

fn not_kept(path: &str) -> Refusal {
    Refusal::EditNotKept { file: file(path) }
}

#[test]
fn u_gives_version_a_again() {
    let (workspace, _disk) = over_version_a();
    type_in(&workspace, A_PATH, 1037..1037, "(");
    type_in(&workspace, A_PATH, 1038..1038, ")");

    let taken_back = undo(&workspace, A_PATH, &[1, 2]).unwrap();

    assert_eq!(version_now(&workspace, A_PATH), "5613ed51");
    let newest_first = [
        Reversal {
            taken_back: typed(A_PATH, 2),
            by: typed(A_PATH, 3),
        },
        Reversal {
            taken_back: typed(A_PATH, 1),
            by: typed(A_PATH, 4),
        },
    ];
    assert_eq!(taken_back.made, newest_first);
    let changes: Vec<(&str, u64, Author)> = taken_back
        .changes
        .iter()
        .map(|(file, change)| (file.as_str(), change.number.get(), change.author))
        .collect();
    assert_eq!(changes, [(A_PATH, 3, PERSON), (A_PATH, 4, PERSON)]);

    settle(&workspace, &file(A_PATH)).unwrap();
    let read = ReadNodeRequest {
        file: file(A_PATH),
        node: id_in_version_a(106, "76887934"),
    };
    let now = read_node(&workspace, &read).unwrap();
    assert_eq!(
        now.text,
        "fn now(&self) -> SystemTime {\n        self.time\n    }"
    );
}

#[test]
fn redo_is_taking_back_the_taking_back() {
    let (workspace, _disk) = over_version_a();
    type_in(&workspace, A_PATH, 1037..1037, "(");
    type_in(&workspace, A_PATH, 1038..1038, ")");
    undo(&workspace, A_PATH, &[1, 2]).unwrap();

    let redone = undo(&workspace, A_PATH, &[3, 4]).unwrap();

    assert_eq!(made(&redone), [(4, 5), (3, 6)]);
    assert_eq!(version_now(&workspace, A_PATH), "f7dc094e");
}

/// Whoever follows the changes knows an undo from a key: it says which edit it took back, and so does the redo.
#[test]
fn a_change_says_which_edit_it_took_back() {
    let (workspace, disk, announced) = Workspace::in_memory_announcing();
    disk.write(A_PATH, VERSION_A);
    type_in(&workspace, A_PATH, 1037..1037, "(");
    undo(&workspace, A_PATH, &[1]).unwrap();
    undo(&workspace, A_PATH, &[2]).unwrap();
    type_as(AGENT, &workspace, A_PATH, 0..0, "// top\n");
    save(&workspace);
    disk.write(A_PATH, VERSION_A);
    undo(&workspace, A_PATH, &[1]).unwrap_err();

    let events = announced.take();
    let told = events.iter().filter_map(ChangeMade::told_by);
    let told: Vec<(Author, Option<u64>)> = told
        .map(|(_, change)| (change.author, change.takes_back.map(ChangeNumber::get)))
        .collect();

    let expected = [
        (PERSON, None),
        (PERSON, Some(1)),
        (PERSON, Some(2)),
        (AGENT, None),
        (Author::Disk, None),
    ];
    assert_eq!(told, expected);
}

/// Undo and redo go on for ever, with an agent at work elsewhere all the while.
#[test]
fn undo_and_redo_go_on_while_an_agent_types_elsewhere() {
    let (workspace, _disk) = over(NOTES, LETTERS);
    let mut standing = vec![
        type_in(&workspace, NOTES, 10..12, "KL"),
        type_in(&workspace, NOTES, 11..12, ""),
        type_in(&workspace, NOTES, 11..13, "!"),
    ];
    let typed_text = "abcdefghijK!opqrstuvwxyz";
    assert_eq!(text_now(&workspace, NOTES), typed_text);

    for turn in 1..=20 {
        type_as(AGENT, &workspace, NOTES, 0..0, "-");
        let taken_back = undo(&workspace, NOTES, &standing).unwrap();
        standing = reversals(&taken_back);
        let without_the_agents = if turn % 2 == 1 { LETTERS } else { typed_text };
        let expected = format!("{}{without_the_agents}", "-".repeat(turn));
        assert_eq!(text_now(&workspace, NOTES), expected);
    }
}

#[test]
fn a_delete_is_brought_back() {
    let (workspace, _disk) = over_version_a();
    type_in(&workspace, A_PATH, TIME, "");

    undo(&workspace, A_PATH, &[1]).unwrap();

    assert_eq!(text_now(&workspace, A_PATH), VERSION_A);
}

#[test]
fn typed_text_that_was_then_shortened_is_taken_back_whole() {
    let (workspace, _disk) = over_version_a();
    type_in(&workspace, A_PATH, 1037..1037, "ab");
    type_in(&workspace, A_PATH, 1038..1039, "");

    undo(&workspace, A_PATH, &[1, 2]).unwrap();

    assert_eq!(text_now(&workspace, A_PATH), VERSION_A);
}

#[test]
fn an_agents_edit_elsewhere_stays() {
    let (workspace, _disk) = over_version_a();
    type_in(&workspace, A_PATH, 1037..1037, "ab");
    type_in(&workspace, A_PATH, 1038..1039, "");
    agent_renames_the_parameter_of_at(&workspace);

    undo(&workspace, A_PATH, &[1, 2]).unwrap();

    assert_eq!(text_now(&workspace, A_PATH), version_a_with_at_renamed());
}

/// The person's two edits have the agent's between them, and are named oldest first.
#[test]
fn edits_with_another_authors_between_them_are_taken_back_and_it_stays() {
    let (workspace, _disk) = over(NOTES, LETTERS);
    type_in(&workspace, NOTES, 20..20, "one");
    type_as(AGENT, &workspace, NOTES, 2..4, "AGENT");
    type_in(&workspace, NOTES, 24..25, "");
    type_as(AGENT, &workspace, NOTES, 0..0, "> ");

    let taken_back = undo(&workspace, NOTES, &[1, 3]).unwrap();

    assert_eq!(made(&taken_back), [(3, 5), (1, 6)]);
    assert_eq!(
        text_now(&workspace, NOTES),
        "> abAGENTefghijklmnopqrstuvwxyz"
    );
}

#[test]
fn an_edit_in_the_way_refuses_and_names_its_author() {
    let (workspace, _disk) = over_version_a();
    type_in(&workspace, A_PATH, 1037..1037, "()");
    type_as(AGENT, &workspace, A_PATH, 1038..1038, "x");

    let refused = undo(&workspace, A_PATH, &[1]);

    assert_eq!(refused, Err(changed_since(A_PATH, AGENT)));
    assert!(text_now(&workspace, A_PATH).contains("self.time(x)\n"));
}

/// Of two authors who were in the way, the one named is the one who still is.
#[test]
fn the_author_named_is_the_one_still_in_the_way() {
    let (workspace, _disk) = over(NOTES, LETTERS);
    type_in(&workspace, NOTES, 5..5, "()");
    type_as(session(1), &workspace, NOTES, 6..6, "x");
    type_as(session(2), &workspace, NOTES, 6..7, "");
    type_as(session(3), &workspace, NOTES, 6..6, "y");
    type_as(session(4), &workspace, NOTES, 6..6, "z");
    type_as(session(5), &workspace, NOTES, 0..0, "> ");

    let refused = undo(&workspace, NOTES, &[1]);

    assert_eq!(refused, Err(changed_since(NOTES, session(3))));
}

#[test]
fn text_put_where_bytes_were_taken_out_refuses() {
    let (workspace, _disk) = over_version_a();
    type_in(&workspace, A_PATH, TIME, "");
    type_as(AGENT, &workspace, A_PATH, 1033..1033, "x");

    let refused = undo(&workspace, A_PATH, &[1]);

    assert_eq!(refused, Err(changed_since(A_PATH, AGENT)));
    assert!(text_now(&workspace, A_PATH).contains("self.x\n"));
}

/// At either end of a file the edge stands for the neighbor that is not there, so text put where
/// the first or the last bytes were is in the way too.
#[test]
fn text_put_where_the_first_or_last_bytes_were_refuses() {
    for (taken_out, put_in_at) in [(0..3, 0), (23..26, 23), (0..26, 0)] {
        let (workspace, _disk) = over(NOTES, LETTERS);
        type_in(&workspace, NOTES, taken_out, "");
        type_as(AGENT, &workspace, NOTES, put_in_at..put_in_at, "x");

        let refused = undo(&workspace, NOTES, &[1]);

        assert_eq!(refused, Err(changed_since(NOTES, AGENT)));
    }
}

#[test]
fn the_first_and_last_bytes_come_back_when_nobody_wrote_there() {
    for (taken_out, expected) in [
        (0..3, "abcdefghijklm-nopqrstuvwxyz"),
        (23..26, "abcdefghij-klmnopqrstuvwxyz"),
    ] {
        let (workspace, _disk) = over(NOTES, LETTERS);
        type_in(&workspace, NOTES, taken_out, "");
        type_as(AGENT, &workspace, NOTES, 10..10, "-");

        undo(&workspace, NOTES, &[1]).unwrap();

        assert_eq!(text_now(&workspace, NOTES), expected);
    }
}

/// Where typed text took the place of other bytes, those bytes come back, so both of its sides are
/// places where bytes were taken out.
#[test]
fn text_beside_typed_text_that_replaced_other_bytes_refuses() {
    for beside in [5, 8] {
        let (workspace, _disk) = over(NOTES, LETTERS);
        type_in(&workspace, NOTES, 5..10, "NEW");
        type_as(AGENT, &workspace, NOTES, beside..beside, "x");

        let refused = undo(&workspace, NOTES, &[1]);

        assert_eq!(refused, Err(changed_since(NOTES, AGENT)), "at {beside}");
    }
}

#[test]
fn text_beside_typed_text_does_not_refuse() {
    let (workspace, _disk) = over_version_a();
    type_in(&workspace, A_PATH, 1037..1037, "(");
    type_as(AGENT, &workspace, A_PATH, 1038..1038, ";");

    undo(&workspace, A_PATH, &[1]).unwrap();

    let expected = VERSION_A.replace("self.time", "self.time;");
    assert_eq!(text_now(&workspace, A_PATH), expected);
}

/// Text replaced by the very same text changes no version, and the edits before it can still be
/// taken back, with an agent's edit elsewhere or without.
#[test]
fn text_replaced_by_the_same_text_is_no_obstacle() {
    for agent_types in [false, true] {
        let (workspace, _disk) = over(NOTES, LETTERS);
        let mut own = vec![
            type_in(&workspace, NOTES, 5..5, "XY"),
            type_in(&workspace, NOTES, 5..7, "XY"),
        ];
        own.extend([type_in(&workspace, NOTES, 7..7, "Z")]);
        if agent_types {
            type_as(AGENT, &workspace, NOTES, 0..1, "");
        }

        undo(&workspace, NOTES, &own).unwrap();

        let expected = if agent_types { &LETTERS[1..] } else { LETTERS };
        assert_eq!(text_now(&workspace, NOTES), expected);
    }
}

/// The text is again just what the person's edit gave, but the `x` in it is the agent's own.
#[test]
fn the_same_text_written_again_by_an_agent_is_the_agents() {
    let (workspace, _disk) = over(NOTES, "ab");
    type_in(&workspace, NOTES, 1..1, "x");
    type_as(AGENT, &workspace, NOTES, 0..3, "");
    type_as(AGENT, &workspace, NOTES, 0..0, "axb");

    let refused = undo(&workspace, NOTES, &[1]);

    assert_eq!(refused, Err(changed_since(NOTES, AGENT)));
    assert_eq!(text_now(&workspace, NOTES), "axb");
}

/// The person types a line end and takes it out with backspace. The blank line that the agent adds
/// then gives the very text that the backspace was made in, and it is in nobody's way.
#[test]
fn a_blank_line_from_an_agent_below_the_edits_is_no_obstacle() {
    let (workspace, _disk) = over(NOTES, "a\nb\n");
    type_in(&workspace, NOTES, 1..1, "\n");
    type_in(&workspace, NOTES, 1..2, "");
    type_as(AGENT, &workspace, NOTES, 2..2, "\n");

    let undone = undo(&workspace, NOTES, &[1, 2]).unwrap();
    assert_eq!(text_now(&workspace, NOTES), "a\n\nb\n");

    undo(&workspace, NOTES, &reversals(&undone)).unwrap();
    assert_eq!(text_now(&workspace, NOTES), "a\n\nb\n");
}

/// A stretch of typing is one edit a key. It is undone, made again and undone again, each time in
/// one request, with an agent's edit in the middle of it or without.
#[test]
fn three_hundred_keys_are_undone_redone_and_undone() {
    for from_the_agent in ["", "zero "] {
        let (workspace, _disk) = over(NOTES, "one two");
        let mut keys = type_keys(&workspace, 3, 150);
        type_as(AGENT, &workspace, NOTES, 0..0, from_the_agent);
        keys.extend(type_keys(&workspace, from_the_agent.len() + 153, 150));
        let typed_text = format!("{from_the_agent}one{} two", "k".repeat(300));
        let undone_text = format!("{from_the_agent}one two");
        assert_eq!(text_now(&workspace, NOTES), typed_text);

        let undone = reversals(&undo(&workspace, NOTES, &keys).unwrap());
        assert_eq!(text_now(&workspace, NOTES), undone_text);

        let redone = reversals(&undo(&workspace, NOTES, &undone).unwrap());
        assert_eq!(text_now(&workspace, NOTES), typed_text);

        undo(&workspace, NOTES, &redone).unwrap();
        assert_eq!(text_now(&workspace, NOTES), undone_text);
    }
}

/// The person types `k` so many times from `start` on. Gives the edits' numbers.
fn type_keys(workspace: &Workspace, start: usize, count: usize) -> Vec<u64> {
    (start..start + count)
        .map(|at| type_in(workspace, NOTES, at..at, "k"))
        .collect()
}

#[test]
fn an_edit_of_several_ranges_is_taken_back_whole() {
    let (workspace, _disk) = over(NOTES, "é: € and more");
    let now = Text::new("é: € and more").version().to_string();
    let edit = |range, text: &str| TextEdit {
        file: file(NOTES),
        version: HexStart::parse(&now).unwrap(),
        range,
        time: TimeOfTheVersion::Latest,
        text: text.to_string(),
    };
    let edits = vec![edit(0..2, "ü"), edit(4..7, ""), edit(12..12, "ß")];
    edit_text(
        &workspace,
        &EditTextRequest {
            edits,
            author: PERSON,
        },
    )
    .unwrap();
    assert_eq!(text_now(&workspace, NOTES), "ü:  and ßmore");
    type_as(AGENT, &workspace, NOTES, 7..7, "€");

    undo(&workspace, NOTES, &[1]).unwrap();

    assert_eq!(text_now(&workspace, NOTES), "é: € an€d more");
}

#[test]
fn two_files_are_taken_back_or_neither() {
    let (workspace, disk) = over_version_a();
    disk.write(NOTES, LETTERS);
    type_in(&workspace, A_PATH, 1037..1037, "()");
    type_in(&workspace, NOTES, 5..5, "()");
    type_as(AGENT, &workspace, NOTES, 6..6, "x");
    let both = vec![typed(A_PATH, 1), typed(NOTES, 1)];

    let refused = undo_each(&workspace, both.clone());

    assert_eq!(refused, Err(changed_since(NOTES, AGENT)));
    assert_eq!(text_now(&workspace, A_PATH).len(), 1048);
    assert_eq!(text_now(&workspace, NOTES), "abcde(x)fghijklmnopqrstuvwxyz");

    // With the `x` gone, both are.
    type_as(AGENT, &workspace, NOTES, 6..7, "");
    let taken_back = undo_each(&workspace, both).unwrap();
    let files: Vec<&str> = taken_back
        .made
        .iter()
        .map(|reversal| reversal.by.file.as_str())
        .collect();
    assert_eq!(files, [A_PATH, NOTES]);
    assert_eq!(taken_back.events.len(), 2);
    assert_eq!(text_now(&workspace, A_PATH), VERSION_A);
    assert_eq!(text_now(&workspace, NOTES), LETTERS);
}

#[test]
fn a_change_that_was_not_typed_cannot_be_taken_back() {
    let (workspace, _disk) = over_version_a();
    agent_renames_the_parameter_of_at(&workspace);

    let refused = undo(&workspace, A_PATH, &[1]);

    assert_eq!(refused, Err(not_kept(A_PATH)));
}

#[test]
fn a_number_no_edit_has_yet_is_not_kept() {
    let (workspace, _disk) = over(NOTES, LETTERS);
    type_in(&workspace, NOTES, 0..0, "x");

    assert_eq!(undo(&workspace, NOTES, &[2]), Err(not_kept(NOTES)));
    // Number 2 would be the reversal that this very request makes of 1. It is not there yet.
    assert_eq!(undo(&workspace, NOTES, &[1, 2]), Err(not_kept(NOTES)));
    assert_eq!(text_now(&workspace, NOTES), format!("x{LETTERS}"));
}

#[test]
fn an_edit_is_taken_back_once() {
    let (workspace, _disk) = over(NOTES, LETTERS);
    type_in(&workspace, NOTES, 5..6, "");

    let named_twice = undo(&workspace, NOTES, &[1, 1]);
    assert_eq!(named_twice, Err(changed_since(NOTES, PERSON)));
    assert_eq!(text_now(&workspace, NOTES), "abcdeghijklmnopqrstuvwxyz");

    undo(&workspace, NOTES, &[1]).unwrap();
    assert_eq!(
        undo(&workspace, NOTES, &[1]),
        Err(changed_since(NOTES, PERSON))
    );

    // The agent deletes the same byte, so the text is again just what the edit gave. The edit has
    // been taken back all the same, and the agent's delete is not the person's to take back.
    type_as(AGENT, &workspace, NOTES, 5..6, "");
    assert_eq!(
        undo(&workspace, NOTES, &[1]),
        Err(changed_since(NOTES, PERSON))
    );
    assert_eq!(text_now(&workspace, NOTES), "abcdeghijklmnopqrstuvwxyz");
}

/// An edit made again by a redo is taken back by its new number, and not by its old one too.
#[test]
fn an_edit_made_again_has_its_new_number_only() {
    let (workspace, _disk) = over(NOTES, LETTERS);
    type_in(&workspace, NOTES, 5..5, "x");
    undo(&workspace, NOTES, &[1]).unwrap();
    undo(&workspace, NOTES, &[2]).unwrap();
    assert_eq!(text_now(&workspace, NOTES), "abcdexfghijklmnopqrstuvwxyz");

    assert_eq!(
        undo(&workspace, NOTES, &[1]),
        Err(changed_since(NOTES, PERSON))
    );
    undo(&workspace, NOTES, &[3]).unwrap();

    assert_eq!(text_now(&workspace, NOTES), LETTERS);
}

#[test]
fn an_edit_that_too_many_changes_came_after_is_not_kept() {
    let (workspace, _disk) = over(NOTES, LETTERS);
    let kept = KEPT_CHANGES as u64;
    for _ in 0..=kept {
        type_in(&workspace, NOTES, 0..0, "-");
    }
    let before = text_now(&workspace, NOTES);

    assert_eq!(undo(&workspace, NOTES, &[1]), Err(not_kept(NOTES)));
    assert_eq!(text_now(&workspace, NOTES), before);

    // Each taking back is a change of its own, and pushes an old one out. Number 2 is not lost to
    // the request that names it.
    undo(&workspace, NOTES, &[2, 3, kept + 1]).unwrap();
    assert_eq!(text_now(&workspace, NOTES), before[3..]);
    assert_eq!(undo(&workspace, NOTES, &[4]), Err(not_kept(NOTES)));
    undo(&workspace, NOTES, &[5]).unwrap();
}

#[test]
fn a_file_with_no_changes_here_has_no_edit_to_take_back() {
    let (workspace, _disk) = over(NOTES, LETTERS);
    assert_eq!(undo(&workspace, NOTES, &[1]), Err(not_kept(NOTES)));

    let not_there = Refusal::NoSuchFile { file: file(A_PATH) };
    assert_eq!(undo(&workspace, A_PATH, &[1]), Err(not_there));
}

/// The file was saved, deleted on the disk, looked at, and is there again with more text. Its return is
/// change 2, and the edit before it can still be taken back.
#[test]
fn an_edit_from_before_its_file_went_is_taken_back_once_it_is_there_again() {
    let (workspace, disk) = over(NOTES, LETTERS);
    type_in(&workspace, NOTES, 0..0, "x");
    save_and_lose(&workspace, &disk, NOTES);
    disk.write(NOTES, &format!("x{LETTERS}, more"));

    assert_eq!(made(&undo(&workspace, NOTES, &[1]).unwrap()), [(1, 3)]);
    assert_eq!(text_now(&workspace, NOTES), format!("{LETTERS}, more"));
}

/// The file comes back without the `x` that was typed. That is a change by the disk, in the way as
/// any other author's would be.
#[test]
fn a_file_that_comes_back_without_an_edit_refuses_to_take_it_back() {
    let (workspace, disk) = over(NOTES, LETTERS);
    type_in(&workspace, NOTES, 0..0, "x");
    save_and_lose(&workspace, &disk, NOTES);
    disk.write(NOTES, LETTERS);

    assert_eq!(
        undo(&workspace, NOTES, &[1]),
        Err(changed_since(NOTES, Author::Disk))
    );
    assert_eq!(text_now(&workspace, NOTES), LETTERS);
}

/// A file made through the core where one went is the next change of the path, change 2 here. It has no
/// `x`, so it is in the way of the edit before it as any other author's change is.
#[test]
fn a_file_made_in_place_of_one_refuses_to_take_back_an_edit_from_before_it() {
    let (workspace, disk) = over(NOTES, LETTERS);
    type_in(&workspace, NOTES, 0..0, "x");
    save_and_lose(&workspace, &disk, NOTES);
    let made = CreateFileRequest {
        file: file(NOTES),
        text: LETTERS.to_string(),
        author: PERSON,
    };
    create_file(&workspace, &made).unwrap();

    assert_eq!(
        undo(&workspace, NOTES, &[1]),
        Err(changed_since(NOTES, PERSON))
    );
    assert_eq!(type_in(&workspace, NOTES, 0..0, "y"), 3);
    undo(&workspace, NOTES, &[3]).unwrap();
    assert_eq!(text_now(&workspace, NOTES), LETTERS);
}

/// Saves everything, removes the file at `path` from the disk, and has the workspace find it gone.
fn save_and_lose(workspace: &Workspace, disk: &TestDisk, path: &str) {
    save(workspace);
    disk.delete(path);
    file_text(workspace, &file(path)).unwrap_err();
    undo(workspace, path, &[1]).unwrap_err();
}

/// A file renamed to a path that had changes of its own brings its changes, whose numbers may be
/// those of the other file's. Such a number names two edits, so it names none.
#[test]
fn a_number_that_two_files_gave_at_one_path_is_not_kept() {
    let (workspace, disk) = over(NOTES, LETTERS);
    disk.write("other.txt", "other");
    type_in(&workspace, "other.txt", 0..0, "x");
    save(&workspace);
    disk.delete("other.txt");
    undo(&workspace, "other.txt", &[1]).unwrap_err();
    type_in(&workspace, NOTES, 0..0, "y");
    type_in(&workspace, NOTES, 1..1, "z");
    rename(&workspace, NOTES, "other.txt");

    assert_eq!(
        undo(&workspace, "other.txt", &[1]),
        Err(not_kept("other.txt"))
    );
    assert_eq!(
        made(&undo(&workspace, "other.txt", &[2]).unwrap()),
        [(2, 3)]
    );
    assert_eq!(text_now(&workspace, "other.txt"), format!("y{LETTERS}"));
}

/// An edit keeps its number when its file is renamed to a path that never had a change.
#[test]
fn edits_from_before_and_after_a_rename_are_taken_back() {
    let (workspace, _disk) = over(NOTES, LETTERS);
    type_in(&workspace, NOTES, 5..5, "ab");
    type_in(&workspace, NOTES, 6..7, "");
    rename(&workspace, NOTES, "other.txt");
    type_as(AGENT, &workspace, "other.txt", 0..0, "> ");
    type_in(&workspace, "other.txt", 9..9, "c");

    undo(&workspace, "other.txt", &[1, 2, 4]).unwrap();

    assert_eq!(text_now(&workspace, "other.txt"), format!("> {LETTERS}"));
}

fn rename(workspace: &Workspace, from: &str, to: &str) {
    let request = RenameFileRequest {
        file: file(from),
        to: file(to),
        author: PERSON,
    };
    rename_file(workspace, &request).unwrap();
}

#[test]
fn a_change_from_the_disk_in_the_way_is_kept_and_announced() {
    let (workspace, disk, announced) = Workspace::in_memory_announcing();
    disk.write(NOTES, LETTERS);
    type_in(&workspace, NOTES, 5..5, "()");
    save(&workspace);
    announced.take();
    disk.write(NOTES, "abcde(x)fghijklmnopqrstuvwxyz");

    let refused = undo(&workspace, NOTES, &[1]);

    assert_eq!(refused, Err(changed_since(NOTES, Author::Disk)));
    assert_eq!(announced.take().len(), 1);
    assert_eq!(text_now(&workspace, NOTES), "abcde(x)fghijklmnopqrstuvwxyz");
    assert_eq!(unsaved_files(&workspace).unwrap(), []);
}

#[test]
fn an_edit_is_taken_back_through_a_change_from_the_disk() {
    let (workspace, disk) = over_version_a();
    type_in(&workspace, A_PATH, 0..0, "\n");
    save(&workspace);
    disk.write(A_PATH, &format!("\n{}", *VERSION_D));

    let taken_back = undo(&workspace, A_PATH, &[1]).unwrap();

    assert_eq!(made(&taken_back), [(1, 3)]);
    assert_eq!(taken_back.changes.len(), 1);
    assert_eq!(taken_back.events.len(), 2);
    assert_eq!(text_now(&workspace, A_PATH), *VERSION_D);
}

/// Whoever the discard is said to be by, what was typed before it is taken back where its bytes are now. Here another
/// program had written the typed `X` too, and a `!`.
#[test]
fn an_edit_is_taken_back_through_a_discard_that_kept_its_bytes() {
    let (workspace, disk) = over(NOTES, LETTERS);
    type_in(&workspace, NOTES, 0..0, "X");
    disk.write(NOTES, &format!("X{LETTERS}!"));
    discard(&workspace, NOTES);
    assert_eq!(text_now(&workspace, NOTES), format!("X{LETTERS}!"));

    undo(&workspace, NOTES, &[1]).unwrap();

    assert_eq!(text_now(&workspace, NOTES), format!("{LETTERS}!"));
}

/// It is refused both ways: with the disk as it was last seen, and written by another program. Only the name differs.
#[test]
fn an_edit_that_a_discard_took_out_cannot_be_taken_back() {
    let as_it_was = LETTERS.to_string();
    let written = format!("{LETTERS}!");
    for (on_the_disk, by) in [(as_it_was, PERSON), (written, Author::Disk)] {
        let (workspace, disk) = over(NOTES, LETTERS);
        type_in(&workspace, NOTES, 3..5, "typed");
        disk.write(NOTES, &on_the_disk);
        discard(&workspace, NOTES);

        let refused = undo(&workspace, NOTES, &[1]).unwrap_err();
        assert_eq!(refused, changed_since(NOTES, by));
    }
}

fn discard(workspace: &Workspace, path: &str) {
    let request = DiscardEditsRequest {
        file: file(path),
        author: PERSON,
    };
    discard_edits(workspace, &request).unwrap();
}

#[test]
fn taking_back_is_announced_as_typed_changes() {
    let (workspace, disk, announced) = Workspace::in_memory_announcing();
    disk.write(A_PATH, VERSION_A);
    type_in(&workspace, A_PATH, TIME, "");
    type_in(&workspace, A_PATH, 1033..1033, "x");
    announced.take();

    let taken_back = undo(&workspace, A_PATH, &[1, 2]).unwrap();

    let without_time = VERSION_A.replace("self.time", "self.");
    let with_x = VERSION_A.replace("self.time", "self.x");
    let x_taken_out = Change {
        edits: vec![Edit::Exact {
            range: 1033..1034,
            text: String::new(),
        }],
    };
    let time_brought_back = Change {
        edits: vec![Edit::Moved {
            at: 1033,
            text: "time".to_string(),
            from: Text::new(VERSION_A).version(),
            bytes: TIME,
        }],
    };
    let expected = [
        taking_back(2, file_changed(A_PATH, &with_x, x_taken_out, 3, PERSON)),
        taking_back(
            1,
            file_changed(A_PATH, &without_time, time_brought_back, 4, PERSON),
        ),
    ];
    assert_eq!(announced.take(), expected);
    assert_eq!(taken_back.events, expected);
}

/// A caller that follows the files gets what it needs to go on, all from the moment of the undo: the
/// changes it had not seen, the disk's among them, and then those that took the edits back.
#[test]
fn taking_back_tells_a_caller_what_it_had_not_seen() {
    let (workspace, disk) = over(NOTES, LETTERS);
    disk.write(A_PATH, VERSION_A);
    type_in(&workspace, NOTES, 0..0, "x");
    type_in(&workspace, A_PATH, 1037..1037, "(");
    type_as(AGENT, &workspace, NOTES, 27..27, "\n");
    save(&workspace);
    disk.write(NOTES, "xabcdefghijklmnopqrstuvwxyz\nmore\n");
    let request = TakeBackRequest {
        edits: vec![typed(NOTES, 1), typed(A_PATH, 1)],
        author: PERSON,
    };
    let followed = LastChanges::from([
        (file(NOTES), LastChange::Numbered(number(1))),
        (file(A_PATH), LastChange::Numbered(number(1))),
    ]);

    let taken_back = take_back_telling_since(&workspace, &request, &followed).unwrap();

    let changes: Vec<(&str, u64, Author)> = taken_back
        .changes
        .iter()
        .map(|(file, change)| (file.as_str(), change.number.get(), change.author))
        .collect();
    let expected = [
        (NOTES, 2, AGENT),
        (NOTES, 3, Author::Disk),
        (NOTES, 4, PERSON),
        (A_PATH, 2, PERSON),
    ];
    assert_eq!(changes, expected);
    // The disk's change and one for each file: change 2 of the notes was announced before.
    assert_eq!(taken_back.events.len(), 3);
}

#[test]
fn taking_back_never_parses() {
    let (workspace, disk, parses) = Workspace::in_memory_counting_parses();
    disk.write(A_PATH, VERSION_A);
    type_in(&workspace, A_PATH, AFTER_SELF_TIME..AFTER_SELF_TIME, "(");
    // Reading the text and opening the file each parsed it once.
    let before = parses.so_far();

    undo(&workspace, A_PATH, &[1]).unwrap();

    assert_eq!(parses.so_far(), before);
}

#[test]
fn ten_undos_do_not_read_the_file_again() {
    let (workspace, disk) = over(NOTES, LETTERS);
    let counts = type_keys(&workspace, 0, 10);
    // Typing here asks for the text before each key, and that query reads the file.
    let read_before = disk.reads_of(NOTES);

    for count in counts.iter().rev() {
        undo(&workspace, NOTES, &[*count]).unwrap();
    }

    assert_eq!(disk.reads_of(NOTES), read_before);
    assert_eq!(text_now(&workspace, NOTES), LETTERS);
}

/// The text written has the length of the one saved, so only the time of the change tells.
#[test]
fn an_undo_after_a_write_on_disk_takes_it_in() {
    let (workspace, disk) = over(NOTES, LETTERS);
    type_in(&workspace, NOTES, 0..0, "x");
    save(&workspace);
    // An undo and a redo: both look at the disk, and nothing is unsaved after them.
    undo(&workspace, NOTES, &[1]).unwrap();
    undo(&workspace, NOTES, &[2]).unwrap();
    let capitals = LETTERS.to_uppercase();
    disk.write(NOTES, &format!("x{capitals}"));

    let taken_back = undo(&workspace, NOTES, &[3]).unwrap();

    assert_eq!(made(&taken_back), [(3, 5)]);
    let authors: Vec<Author> = taken_back
        .events
        .iter()
        .map(|event| match event {
            Event::FileChanged { author, .. } => *author,
            other => panic!("not a change: {other:?}"),
        })
        .collect();
    assert_eq!(authors, [Author::Disk, PERSON]);
    assert_eq!(text_now(&workspace, NOTES), capitals);
}

#[test]
fn no_edits_take_back_nothing() {
    let (workspace, _disk) = over(NOTES, LETTERS);

    let taken_back = undo(&workspace, NOTES, &[]).unwrap();

    assert_eq!(taken_back.made, []);
    assert!(taken_back.changes.is_empty() && taken_back.events.is_empty());
}

#[test]
fn the_refusals_say_what_happened() {
    assert_eq!(
        changed_since(NOTES, AGENT).text(),
        "notes.txt was changed by session 1 where this edit was made, so it cannot be taken back."
    );
    assert_eq!(
        not_kept(NOTES).text(),
        "that edit of notes.txt can no longer be taken back."
    );
}
