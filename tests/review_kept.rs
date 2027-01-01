//! What is to review is kept: what one core held is written, and the next core lists it again. A test of the store itself
//! is on a real disk, in a temporary folder.

mod support;

use std::fs;
use std::path::{Path, PathBuf};

use serde_json::Value;
use sorcerer_ide::review::commands::restore_review::restore_review;
use sorcerer_ide::review::main::TestStore;
use sorcerer_ide::review::{AgentSeen, Row, RowIs};
use sorcerer_ide::workspace::commands::close_workspace::{
    CloseWorkspaceRequest, Unsaved, close_workspace,
};
use sorcerer_ide::workspace::commands::discard_edits::{DiscardEditsRequest, discard_edits};
use sorcerer_ide::workspace::commands::save_file::{SaveFileRequest, save_file};
use sorcerer_ide::workspace::{Author, SessionNumber};
use support::document_core::file;
use support::review_core::{FIRST, ReviewCore, second, seen};
use tempfile::TempDir;

const FILE: &str = "a.txt";
const TEN: &str = "1\n2\n3\n4\n5\n6\n7\n8\n9\n10\n";

fn save(core: &ReviewCore, path: &str) {
    let request = SaveFileRequest {
        file: Some(file(path)),
        author: Author::Person,
    };
    save_file(&core.core.workspace, &request).unwrap();
    core.follow();
}

fn discard(core: &ReviewCore, path: &str) {
    let request = DiscardEditsRequest {
        file: file(path),
        author: Author::Person,
    };
    discard_edits(&core.core.workspace, &request).unwrap();
    core.follow();
}

/// The one hunk of the file in short.
fn hunk(first_line: usize, new: &str, old: &str) -> Vec<(usize, String, String)> {
    vec![(first_line, new.to_string(), old.to_string())]
}

/// A core in which an agent put `FIVE` in place of line 5, and that is saved.
fn five_is_saved(store: &TestStore) -> ReviewCore {
    let core = ReviewCore::started(store, &[(FILE, TEN)]);
    core.replaces(FIRST, FILE, "5\n", "FIVE\n");
    save(&core, FILE);
    core
}

fn text_with_five() -> String {
    TEN.replace("5\n", "FIVE\n")
}

/// The next core, which finds `text` in the file.
fn next(store: &TestStore, text: &str) -> ReviewCore {
    ReviewCore::started(store, &[(FILE, text)])
}

#[test]
fn a_saved_hunk_is_listed_by_the_next_core() {
    let store = TestStore::default();
    five_is_saved(&store);

    let core = next(&store, &text_with_five());

    assert_eq!(core.in_short(FILE), hunk(5, "FIVE\n", "5\n"));
    let groups = core.to_review().groups;
    assert_eq!(groups.len(), 1);
    assert_eq!(groups[0].by[0].agent, seen(FIRST));
    assert_eq!(groups[0].by[0].client.as_deref(), Some("claude-code 2.1"));
}

#[test]
fn session_1_of_the_next_core_is_another_agent() {
    let store = TestStore::default();
    five_is_saved(&store);
    let core = next(&store, &text_with_five());

    core.replaces(FIRST, FILE, "9\n", "NINE\n");

    let hunks = core.hunks(FILE);
    let of_run_2 = AgentSeen {
        run: 2,
        session: SessionNumber::FIRST,
    };
    assert_eq!(hunks[0].by, [seen(FIRST)].into());
    assert_eq!(hunks[1].by, [of_run_2].into());
}

#[test]
fn a_third_core_still_lists_what_the_first_kept() {
    let store = TestStore::default();
    five_is_saved(&store);
    next(&store, &text_with_five());

    let core = next(&store, &text_with_five());

    assert_eq!(core.in_short(FILE), hunk(5, "FIVE\n", "5\n"));
}

#[test]
fn a_hunk_moves_with_the_lines_above_it_that_came_while_no_core_ran() {
    let store = TestStore::default();
    five_is_saved(&store);

    let text = text_with_five().replace("3\n", "3\nnew\nnew\n");
    let core = next(&store, &text);

    assert_eq!(core.in_short(FILE), hunk(7, "FIVE\n", "5\n"));
}

#[test]
fn a_hunk_whose_own_line_changed_while_no_core_ran_is_still_to_review() {
    let store = TestStore::default();
    five_is_saved(&store);

    let core = next(&store, &TEN.replace("5\n", "other\n"));

    assert_eq!(core.in_short(FILE), hunk(5, "other\n", "5\n"));
}

#[test]
fn a_hunk_in_a_file_that_is_wholly_another_now_is_listed_again() {
    let store = TestStore::default();
    five_is_saved(&store);

    let core = next(&store, "a\nb\n");

    let hunks = core.hunks(FILE);
    assert_eq!(hunks.len(), 1);
    assert!(hunks[0].old.contains(&"5\n".to_string()), "{hunks:?}");
}

#[test]
fn one_hunk_in_60_000_lines_is_kept() {
    let lines: Vec<String> = (1..=60_000).map(|line| format!("{line}\n")).collect();
    let text = lines.concat();
    let store = TestStore::default();
    let first = ReviewCore::started(&store, &[(FILE, &text)]);
    first.replaces(FIRST, FILE, "\n30000\n", "\nmine\n");
    save(&first, FILE);

    let core = next(&store, &format!("top\n{}", first.text(FILE)));

    assert_eq!(core.in_short(FILE), hunk(30_001, "mine\n", "30000\n"));
}

#[test]
fn a_hunk_that_nobody_saved_goes_with_the_core() {
    let store = TestStore::default();
    let first = five_is_saved(&store);
    first.replaces(second(), FILE, "9\n", "NINE\n");

    let core = next(&store, &text_with_five());

    assert_eq!(core.in_short(FILE), hunk(5, "FIVE\n", "5\n"));
}

#[test]
fn a_hunk_that_a_person_took_out_and_did_not_save_is_listed_again() {
    let store = TestStore::default();
    let first = five_is_saved(&store);
    first.replaces(Author::Person, FILE, "FIVE\n", "");
    assert_eq!(first.hunks(FILE), []);
    first.replaces(Author::Person, FILE, "4\n", "4\n5\n");

    let core = next(&store, &text_with_five());

    assert_eq!(core.in_short(FILE), hunk(5, "FIVE\n", "5\n"));
}

#[test]
fn a_discard_gives_a_file_the_hunks_of_its_saved_text() {
    let core = five_is_saved(&TestStore::default());
    let all = core.text(FILE).len();
    core.types(Author::Person, FILE, 0..all, "");

    discard(&core, FILE);

    assert_eq!(core.in_short(FILE), hunk(5, "FIVE\n", "5\n"));
}

/// The person sees the other program's text only once it is there, so nobody has read the agent's line in it.
#[test]
fn a_discard_where_another_program_changed_an_agents_line_leaves_it_to_review() {
    let core = five_is_saved(&TestStore::default());
    core.types(Author::Person, FILE, 0..0, "typed\n");
    core.core
        .disk
        .write(FILE, &TEN.replace("5\n", "FIVE and more\n"));

    discard(&core, FILE);

    assert_eq!(core.in_short(FILE), hunk(5, "FIVE and more\n", "5\n"));
}

/// Both changes are made before the first of them is followed. The key alone leaves no hunk in a text that is not the
/// file's any more, and that is not what is saved.
#[test]
fn a_key_in_an_agents_saved_line_and_its_discard_that_wait_together_leave_it_to_review() {
    let store = TestStore::default();
    let core = five_is_saved(&store);

    let five = text_with_five().find("FIVE").unwrap();
    core.types_unfollowed(Author::Person, FILE, five..five, "x");
    discard(&core, FILE);

    assert_eq!(core.in_short(FILE), hunk(5, "FIVE\n", "5\n"));
    let next = next(&store, &text_with_five());
    assert_eq!(next.in_short(FILE), hunk(5, "FIVE\n", "5\n"));
}

#[test]
fn a_discard_of_an_agents_unsaved_line_leaves_nothing_to_review() {
    let core = ReviewCore::started(&TestStore::default(), &[(FILE, TEN)]);
    core.replaces(FIRST, FILE, "5\n", "FIVE\n");

    discard(&core, FILE);

    assert_eq!(core.in_short(FILE), []);
}

#[test]
fn an_accept_is_written_at_once() {
    let store = TestStore::default();
    let first = five_is_saved(&store);
    first.accept(&[first.row("").as_seen()]);

    let core = next(&store, &text_with_five());

    assert_eq!(core.rows(), []);
}

#[test]
fn an_accept_beside_unsaved_edits_holds_for_the_saved_text_too() {
    let store = TestStore::default();
    let first = five_is_saved(&store);
    first.replaces(Author::Person, FILE, "1\n", "one\n");
    first.accept(&[first.row("").as_seen()]);

    let core = next(&store, &text_with_five());

    assert_eq!(core.rows(), []);
}

/// The person read `SIX` and not `FIVE`, which is what the disk has.
#[test]
fn an_accept_of_an_unsaved_line_leaves_the_saved_one_to_review() {
    let store = TestStore::default();
    let first = five_is_saved(&store);
    first.replaces(FIRST, FILE, "FIVE\n", "SIX\n");
    first.accept(&[first.row("").as_seen()]);
    assert_eq!(first.rows(), []);

    let core = next(&store, &text_with_five());

    assert_eq!(core.in_short(FILE), hunk(5, "FIVE\n", "5\n"));
}

#[test]
fn text_that_another_program_wrote_as_it_is_held_counts_as_saved() {
    let store = TestStore::default();
    let first = ReviewCore::started(&store, &[(FILE, TEN)]);
    first.replaces(FIRST, FILE, "5\n", "FIVE\n");
    first.core.disk.write(FILE, &text_with_five());
    first.looks_at_the_disk();

    let core = next(&store, &text_with_five());

    assert_eq!(core.in_short(FILE), hunk(5, "FIVE\n", "5\n"));
}

/// A person saves and stops the core, and the thread that joins the features follows both changes only then.
#[test]
fn what_was_saved_just_before_the_core_was_stopped_is_kept() {
    let store = TestStore::default();
    let first = ReviewCore::started(&store, &[(FILE, TEN)]);
    first.types_unfollowed(FIRST, FILE, 8..10, "FIVE\n");
    let request = SaveFileRequest {
        file: Some(file(FILE)),
        author: Author::Person,
    };
    save_file(&first.core.workspace, &request).unwrap();
    let close = CloseWorkspaceRequest {
        unsaved: Unsaved::Refuse,
    };
    close_workspace(&first.core.workspace, &close).unwrap();
    first.follow();

    let core = next(&store, &text_with_five());

    assert_eq!(core.in_short(FILE), hunk(5, "FIVE\n", "5\n"));
}

#[test]
fn a_hunk_of_a_file_that_is_gone_waits_until_it_is_back() {
    let store = TestStore::default();
    five_is_saved(&store);
    let core = ReviewCore::started(&store, &[]);
    let after_it = ReviewCore::started(&store, &[]);

    for core in [core, after_it] {
        core.core
            .disk
            .write(FILE, &format!("top\n{}", text_with_five()));
        core.looks_at_the_disk();

        assert_eq!(core.in_short(FILE), hunk(6, "FIVE\n", "5\n"));
    }
}

#[test]
fn a_new_a_renamed_and_a_deleted_file_are_kept() {
    let store = TestStore::default();
    let files = [("old.txt", "old\n"), ("gone.txt", TEN)];
    let first = ReviewCore::started(&store, &files);
    first.makes(FIRST, "new.txt", "new\n");
    save(&first, "new.txt");
    first.renames(FIRST, "old.txt", "to.txt");
    first.replaces(FIRST, "gone.txt", "5\n", "FIVE\n");
    save(&first, "gone.txt");
    first.deletes(second(), "gone.txt");
    let rows = first.rows();
    assert_eq!(rows.len(), 3);

    let core = ReviewCore::started(&store, &[("new.txt", "new\n"), ("to.txt", "old\n")]);

    assert_eq!(core.rows(), rows);
    core.reject(&rows.iter().map(Row::as_seen).collect::<Vec<_>>());
    assert_eq!(core.try_text("new.txt"), None);
    assert_eq!(core.text("old.txt"), "old\n");
    assert_eq!(core.text("gone.txt"), text_with_five());
    assert_eq!(core.in_short("gone.txt"), hunk(5, "FIVE\n", "5\n"));
}

#[test]
fn a_file_that_an_agent_deleted_and_the_next_core_finds_is_there_again() {
    let store = TestStore::default();
    let first = five_is_saved(&store);
    first.deletes(FIRST, FILE);

    let core = next(&store, &format!("top\n{}", text_with_five()));

    assert_eq!(core.in_short(FILE), hunk(6, "FIVE\n", "5\n"));
    assert!(core.rows().iter().all(|row| row.what == RowIs::RestOfFile));
}

#[test]
fn a_rename_takes_the_saved_hunks_of_an_unsaved_file_along() {
    let store = TestStore::default();
    let first = five_is_saved(&store);
    first.replaces(second(), FILE, "9\n", "NINE\n");
    first.renames(second(), FILE, "b.txt");

    let core = ReviewCore::started(&store, &[("b.txt", &text_with_five())]);

    assert_eq!(core.in_short("b.txt"), hunk(5, "FIVE\n", "5\n"));
    let is_renamed = |row: &Row| row.what == RowIs::Renamed { from: file(FILE) };
    assert!(core.rows().iter().any(is_renamed));
}

#[test]
fn a_new_file_that_nobody_saved_is_not_kept_also_when_it_is_renamed() {
    let store = TestStore::default();
    let first = ReviewCore::started(&store, &[]);
    first.makes(FIRST, FILE, "new\n");

    assert_eq!(store.writes(), 0);
    assert_eq!(ReviewCore::started(&store, &[]).rows(), []);
}

#[test]
fn a_person_who_types_writes_nothing() {
    let store = TestStore::default();
    let core = five_is_saved(&store);
    let writes = store.writes();

    core.replaces(Author::Person, FILE, "1\n", "one\n");
    core.replaces(Author::Person, FILE, "2\n", "two\n");
    assert_eq!(store.writes(), writes);

    save(&core, FILE);
    assert_eq!(store.writes(), writes + 1);
}

/// An older core listed what agents wrote into the notes.
#[test]
fn what_was_kept_of_the_editors_own_files_is_not_listed() {
    let notes = ".sorcerer-ide/notes.md";
    let store = TestStore::default();
    five_is_saved(&store).renames(Author::Person, FILE, notes);

    let core = ReviewCore::started(&store, &[(notes, &text_with_five())]);

    assert_eq!(core.to_review().groups, []);
    assert_eq!(core.in_short(notes), []);
}

/// An answer in the notes is an agent's text, and is there to be read.
#[test]
fn what_an_agent_writes_into_the_editors_own_files_is_not_to_review() {
    let answer = ".sorcerer-ide/blocks/2.md";
    let core = ReviewCore::over(FILE, TEN);

    core.makes(FIRST, answer, "The steady one.\n");
    core.replaces(FIRST, answer, "steady", "other");

    assert_eq!(core.to_review().groups, []);
    core.deletes(FIRST, answer);
    assert_eq!(core.to_review().groups, []);
}

#[test]
fn where_no_agent_works_nothing_is_written() {
    let store = TestStore::default();
    let core = ReviewCore::started(&store, &[(FILE, TEN)]);

    core.replaces(Author::Person, FILE, "1\n", "one\n");
    save(&core, FILE);

    assert_eq!(store.writes(), 0);
}

#[test]
fn a_second_restore_does_nothing() {
    let core = five_is_saved(&TestStore::default());
    core.replaces(FIRST, FILE, "9\n", "NINE\n");

    restore_review(&core.review).unwrap();

    assert_eq!(core.hunks(FILE).len(), 2);
}

// The store on a real disk.

/// A repository with a Git folder and the ten lines.
fn repository() -> TempDir {
    let dir = TempDir::new().unwrap();
    fs::create_dir(dir.path().join(".git")).unwrap();
    fs::write(dir.path().join(FILE), TEN).unwrap();
    dir
}

fn folder_of(dir: &TempDir) -> PathBuf {
    dir.path().join(".git/sorcerer-ide")
}

fn store_of(dir: &TempDir) -> PathBuf {
    folder_of(dir).join("review.json")
}

/// Serves the repository until an agent's line 5 is saved.
fn keep_five(root: &Path) {
    let core = ReviewCore::serving(root);
    core.replaces(FIRST, FILE, "5\n", "FIVE\n");
    save(&core, FILE);
}

/// The names of the kept texts.
fn kept_texts(dir: &TempDir) -> Vec<String> {
    let names = fs::read_dir(folder_of(dir)).unwrap();
    let names = names.map(|it| it.unwrap().file_name().into_string().unwrap());
    let mut texts: Vec<String> = names.filter(|name| name.ends_with(".text")).collect();
    texts.sort();
    texts
}

#[test]
fn the_next_core_reads_what_the_last_wrote() {
    let dir = repository();
    keep_five(dir.path());

    let core = ReviewCore::serving(dir.path());

    assert_eq!(core.in_short(FILE), hunk(5, "FIVE\n", "5\n"));
    assert_eq!(kept_texts(&dir).len(), 1);
}

#[test]
fn every_kind_of_row_is_read_as_it_was_written() {
    let dir = repository();
    fs::write(dir.path().join("old.txt"), "old\n").unwrap();
    fs::write(dir.path().join("gone.txt"), TEN).unwrap();
    let rows = {
        let core = ReviewCore::serving(dir.path());
        core.replaces(FIRST, FILE, "5\n", "FIVE\n");
        save(&core, FILE);
        core.makes(second(), "new.txt", "new\n");
        save(&core, "new.txt");
        core.makes(second(), "empty.txt", "");
        save(&core, "empty.txt");
        core.renames(FIRST, "old.txt", "to.txt");
        core.deletes(second(), "gone.txt");
        core.rows()
    };
    assert_eq!(rows.len(), 5);

    let core = ReviewCore::serving(dir.path());

    assert_eq!(core.rows(), rows);
}

#[test]
fn a_text_that_is_not_needed_any_more_is_removed() {
    let dir = repository();
    keep_five(dir.path());
    let core = ReviewCore::serving(dir.path());

    core.accept(&[core.row("").as_seen()]);

    assert_eq!(kept_texts(&dir), Vec::<String>::new());
    drop(core);
    assert_eq!(ReviewCore::serving(dir.path()).rows(), []);
}

/// The file changed while no core ran, so the hunk may be at the wrong lines, but it is listed.
#[test]
fn a_hunk_whose_kept_text_is_missing_or_wrong_is_still_to_review() {
    for spoil in [
        |text: &Path| fs::remove_file(text).unwrap(),
        |text: &Path| fs::write(text, "other").unwrap(),
    ] {
        let dir = repository();
        keep_five(dir.path());
        spoil(&folder_of(&dir).join(&kept_texts(&dir)[0]));
        fs::write(dir.path().join(FILE), "1\n2\n").unwrap();

        let core = ReviewCore::serving(dir.path());

        assert_eq!(core.in_short(FILE), hunk(3, "", "5\n"));
        assert_eq!(core.text(FILE), "1\n2\n");
    }
}

#[test]
fn a_store_that_cannot_be_read_is_set_aside_with_its_texts() {
    let dir = repository();
    keep_five(dir.path());
    let written = fs::read(store_of(&dir)).unwrap();
    let texts = kept_texts(&dir);
    fs::write(store_of(&dir), &written[..written.len() / 2]).unwrap();

    let core = ReviewCore::serving(dir.path());
    assert_eq!(core.rows(), []);
    core.replaces(FIRST, FILE, "9\n", "NINE\n");
    save(&core, FILE);
    core.accept(&[core.row("").as_seen()]);

    let aside = folder_of(&dir).join("review.json.unreadable");
    assert_eq!(fs::read(aside).unwrap(), &written[..written.len() / 2]);
    assert_eq!(kept_texts(&dir), texts);
}

#[test]
fn a_store_of_a_newer_core_is_left_as_it_is() {
    let dir = repository();
    keep_five(dir.path());
    let mut store: Value = serde_json::from_slice(&fs::read(store_of(&dir)).unwrap()).unwrap();
    store["format"] = 2.into();
    store["more"] = "of it".into();
    fs::write(store_of(&dir), store.to_string()).unwrap();
    let texts = kept_texts(&dir);

    let core = ReviewCore::serving(dir.path());
    core.replaces(FIRST, FILE, "9\n", "NINE\n");
    save(&core, FILE);

    assert_eq!(
        fs::read_to_string(store_of(&dir)).unwrap(),
        store.to_string()
    );
    assert_eq!(kept_texts(&dir), texts);
    assert_eq!(core.hunks(FILE).len(), 1);
}

#[test]
fn a_store_that_another_core_has_is_not_written() {
    let dir = repository();
    let first = ReviewCore::serving(dir.path());
    first.replaces(FIRST, FILE, "5\n", "FIVE\n");
    save(&first, FILE);
    let written = fs::read(store_of(&dir)).unwrap();

    let other = ReviewCore::serving(dir.path());
    assert_eq!(other.rows(), []);
    other.replaces(FIRST, FILE, "9\n", "NINE\n");
    save(&other, FILE);

    assert_eq!(fs::read(store_of(&dir)).unwrap(), written);
}

#[test]
fn without_a_git_folder_nothing_is_kept_and_a_discard_still_gives_the_hunks_back() {
    let dir = TempDir::new().unwrap();
    fs::write(dir.path().join(FILE), TEN).unwrap();
    let core = ReviewCore::serving(dir.path());
    core.replaces(FIRST, FILE, "5\n", "FIVE\n");
    save(&core, FILE);
    let all = core.text(FILE).len();
    core.types(Author::Person, FILE, 0..all, "");

    discard(&core, FILE);

    assert_eq!(core.in_short(FILE), hunk(5, "FIVE\n", "5\n"));
    assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 1);
}

#[test]
fn a_core_that_did_not_read_the_store_does_not_write_it() {
    let store = TestStore::default();
    five_is_saved(&store);
    let writes = store.writes();
    let core = ReviewCore::not_started(&store, &[(FILE, TEN)]);

    core.replaces(FIRST, FILE, "9\n", "NINE\n");
    save(&core, FILE);

    assert_eq!(store.writes(), writes);
}
