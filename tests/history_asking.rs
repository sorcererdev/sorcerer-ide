//! What a person sees who asks for the history of a definition: `versions_at` and `version_lines`.

mod support;

use std::fs;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use sorcerer_ide::documents::commands::add_block::{AddBlockRequest, add_block};
use sorcerer_ide::documents::commands::tell::tell;
use sorcerer_ide::documents::queries::place_in_block::PlaceInBlockRequest;
use sorcerer_ide::documents::{DocumentName, Place};
use sorcerer_ide::history::commands::record_the_next::record_the_next;
use sorcerer_ide::history::queries::place_now::HistoryPlace;
use sorcerer_ide::history::queries::version_lines::{LONGEST_LINE, MOST_LINES, version_lines};
use sorcerer_ide::history::queries::versions_at::{
    VersionWithCounts, VersionsAtRequest, VersionsFound, versions_at,
};
use sorcerer_ide::history::{HistoryRefusal, MadeBy};
use sorcerer_ide::kernel::compared_lines::LineIs;
use sorcerer_ide::kernel::hex_start::HexStart;
use sorcerer_ide::workspace::HeldNode;
use support::fixed_clock::held;
use support::history_core::{HistoryCore, PERSON, file};
use support::lines_of_nodes::{NodesRequest, nodes};
use tempfile::TempDir;

const A: &str = "src/a.rs";
const B: &str = "src/b.rs";

const ONE_AND_TWO: &str = "/// Says one.\nfn one() {\n    1;\n}\n\nfn two() {\n    2;\n}\n";

const IN_USE: &str = "the history cannot be read: it is in use just now. Ask again in a moment";

/// The answer for a line of a file. On a busy machine the opening of a record can take over 100 ms, and then a person asks
/// again.
fn asked(core: &HistoryCore, path: &str, line: usize) -> VersionsFound {
    let mut tries = (0..100).map(|_| asked_once(core, path, line));
    let is_read = |found: &VersionsFound| found.why.as_deref() != Some(IN_USE);
    tries.find(is_read).expect("the record is opened")
}

fn asked_once(core: &HistoryCore, path: &str, line: usize) -> VersionsFound {
    tries_to_ask(core, path, line, 100).unwrap()
}

fn tries_to_ask(
    core: &HistoryCore,
    path: &str,
    line: usize,
    most: usize,
) -> Result<VersionsFound, HistoryRefusal> {
    let place = HistoryPlace::OnALine {
        file: file(path),
        line,
    };
    versions_at(&core.history, &VersionsAtRequest { place, most })
}

/// Each version as `Ann Saved +1 -1`, with where it was before, whether that is a guess, and whether it is gone.
fn told(found: &VersionsFound) -> Vec<String> {
    found.versions.iter().map(version_told).collect()
}

fn version_told(one: &VersionWithCounts) -> String {
    let version = &one.version;
    let by = match &version.by {
        MadeBy::Person { name } => name,
        MadeBy::Agent { program } => program,
        MadeBy::NotKnown => "?",
    };
    let counts = one.counts.map(|it| format!(" +{} -{}", it.new, it.gone));
    let was = version
        .moved_from()
        .map(|was| format!(" was {} in {}", was.name, was.file));
    format!(
        "{by} {:?}{}{}{}{}",
        version.came,
        counts.unwrap_or_default(),
        was.unwrap_or_default(),
        if version.is_a_guess() { " a guess" } else { "" },
        if version.is_gone { " gone" } else { "" },
    )
}

fn saved(core: &HistoryCore, path: &str, text: &str) {
    core.writes(PERSON, path, text);
    core.saves(path);
    core.has_the_line_kept();
}

/// `fn one` was changed twice and `fn two` once.
fn with_three_saves() -> HistoryCore {
    let core = HistoryCore::over(&[(A, ONE_AND_TWO)]);
    let second = ONE_AND_TWO.replace("1;", "10;");
    saved(&core, A, &second);
    let third = second.replace("2;", "20;");
    saved(&core, A, &third);
    saved(&core, A, &third.replace("10;", "100;\n    101;"));
    core
}

fn lines_of(core: &HistoryCore, found: &VersionsFound, version: usize) -> Vec<String> {
    let id = found.versions[version].version.id;
    let lines = version_lines(&core.history, id).unwrap().lines.into_iter();
    lines
        .map(|line| match line.is {
            LineIs::InBoth => format!(" {}", line.text),
            LineIs::New => format!("+{}", line.text),
            LineIs::Gone => format!("-{}", line.text),
        })
        .collect()
}

#[test]
fn the_versions_of_the_definition_at_the_cursor() {
    let core = with_three_saves();

    let found = asked(&core, A, 3);

    assert_eq!(
        (found.of.name.as_str(), found.kind.as_str()),
        ("one", "function")
    );
    let expected = ["Ann Saved +2 -1", "Ann Saved +1 -1", "? FirstSeen"];
    assert_eq!(told(&found), expected);
    assert_eq!((found.now, found.more, found.why), (None, false, None));
    assert_eq!(
        told(&asked(&core, A, 8)),
        ["Ann Saved +1 -1", "? FirstSeen"]
    );
}

#[test]
fn in_no_definition_it_is_the_file() {
    let found = asked(&with_three_saves(), A, 6);

    assert_eq!((found.of.name.as_str(), found.of.file), ("", file(A)));
    assert_eq!(found.versions.len(), 4);
}

#[test]
fn a_line_that_is_not_there_is_refused() {
    let refused = tries_to_ask(&with_three_saves(), A, 90, 100).unwrap_err();
    assert_eq!(refused.text(), "src/a.rs has no line 90");
}

/// The bytes of a block are not those of its file: byte 0 of the block of `fn two` is in line 6.
#[test]
fn in_a_block_it_is_the_definition_there() {
    let core = with_three_saves();
    let request = AddBlockRequest {
        document: DocumentName::main(),
        file: file(A),
        node: Some(node_of(&core, "fn two() {")),
        at: None,
        place: Place::Top,
    };
    let block = add_block(&core.documents, &request).unwrap().block;
    let place = HistoryPlace::InABlock(PlaceInBlockRequest {
        document: DocumentName::main(),
        block: block.number,
        version: HexStart::parse(&block.version.to_string()).unwrap(),
        last_change: block.last_change,
        finding: block.finding,
        range: 0..0,
    });

    let found = versions_at(&core.history, &VersionsAtRequest { place, most: 1 }).unwrap();

    assert_eq!(found.of.name, "two");
    assert_eq!(told(&found), ["Ann Saved +1 -1"]);
    assert!(found.more);
}

fn node_of(core: &HistoryCore, first_line: &str) -> HeldNode {
    let all = NodesRequest {
        file: file(A),
        kind: Some("function_item".to_string()),
        lines: None,
    };
    let found = nodes(&core.workspace, &all).unwrap();
    let node = found.into_iter().find(|node| node.first_line == first_line);
    held(node.unwrap().id)
}

#[test]
fn what_is_not_saved_stands_above_the_versions() {
    let core = with_three_saves();
    let text = core.text(A);
    core.writes(PERSON, A, &text.replace("101;", "101;\n    102;"));

    let one = asked(&core, A, 3).now.unwrap();
    assert!(one.is_unsaved);
    let counts = one.counts.unwrap();
    assert_eq!((counts.new, counts.gone), (1, 0));
    assert_eq!(asked(&core, A, 10).of.name, "two");
    assert_eq!(asked(&core, A, 10).now, None, "`fn two` is as it was saved");
}

#[test]
fn what_is_saved_and_waits_in_line_is_told() {
    let core = with_three_saves();
    core.writes(PERSON, A, &core.text(A).replace("101;", "102;"));
    core.saves(A);

    let found = asked(&core, A, 3);
    assert!(!found.now.unwrap().is_unsaved);
    assert_eq!(found.versions.len(), 3);

    core.has_the_line_kept();
    let found = asked(&core, A, 3);
    assert_eq!((found.now, found.versions.len()), (None, 4));
}

#[test]
fn an_agent_is_named_by_its_program() {
    let core = HistoryCore::over(&[(A, ONE_AND_TWO)]);
    let agent = core.agent();
    core.writes(agent, A, &ONE_AND_TWO.replace("1;", "10;"));
    core.has_the_line_kept();

    let expected = ["claude-code ByAnAgent +1 -1", "? FirstSeen"];
    assert_eq!(told(&asked(&core, A, 3)), expected);
}

/// There are two of one name. With the first one taken out and not saved, the one that is left is called as the first was.
#[test]
fn a_definition_whose_number_moved_keeps_its_versions() {
    let two = "mod a {\n    fn now() {\n        1;\n    }\n    fn now() {\n        2;\n    }\n}\n";
    let core = HistoryCore::over(&[(A, two)]);
    saved(&core, A, &two.replace("2;", "20;"));
    core.writes(
        PERSON,
        A,
        "mod a {\n    fn now() {\n        20;\n    }\n}\n",
    );

    let found = asked(&core, A, 3);

    assert_eq!(told(&found), ["Ann Saved +1 -1", "? FirstSeen"]);
    assert_eq!(found.now, None);
}

#[test]
fn a_definition_of_several_that_cannot_be_told_apart_is_not_guessed() {
    let two = "mod a {\n    fn now() {\n        1;\n    }\n    fn now() {\n        2;\n    }\n}\n";
    let core = HistoryCore::over(&[(A, two)]);
    saved(&core, A, &format!("{two}// end\n"));
    core.writes(PERSON, A, "mod a {\n    fn now() {\n        3;\n    }\n}\n");

    let found = asked(&core, A, 3);

    assert!(found.versions.is_empty());
    let why = found.why.unwrap();
    assert!(why.starts_with("several are called"), "{why}");
}

#[test]
fn a_definition_that_was_renamed_and_not_saved_says_to_save() {
    let core = with_three_saves();
    core.writes(PERSON, A, &core.text(A).replace("fn one", "fn uno"));

    let found = asked(&core, A, 3);

    assert_eq!(found.of.name, "uno");
    assert!(found.versions.is_empty() && found.now.is_some());
    assert!(found.why.unwrap().contains("Save the file"));
}

#[test]
fn a_file_that_does_not_parse_has_the_versions_of_the_file() {
    let core = with_three_saves();
    core.writes(PERSON, A, &core.text(A).replace("fn one() {", "fn one( {"));

    let found = asked(&core, A, 3);

    assert_eq!((found.of.name.as_str(), found.versions.len()), ("", 4));
    assert!(found.now.is_some());
}

/// Its versions were kept before there was such a rule. None of its texts is given, also not by the number of one.
#[test]
fn a_file_that_git_ignores_shows_nothing() {
    let core = with_three_saves();
    let version = asked(&core, A, 3).versions[0].version.id;
    core.disk.ignore(A);

    let found = asked(&core, A, 3);

    assert!(found.versions.is_empty() && found.now.is_none());
    assert_eq!(
        found.why.unwrap(),
        "Git ignores this file, so it has no history"
    );
    let refused = version_lines(&core.history, version).unwrap_err();
    assert_eq!(refused, HistoryRefusal::NoSuchVersion { version });
}

#[test]
fn the_notes_have_no_history() {
    let core = HistoryCore::over(&[(".sorcerer-ide/notes.md", "# Mine\n\n? why\n")]);

    let found = asked(&core, ".sorcerer-ide/notes.md", 3);

    assert!(found.versions.is_empty());
    assert_eq!(found.why.unwrap(), "the editor's own files have no history");
}

#[test]
fn it_is_answered_while_a_change_is_told_and_waits_in_line() {
    let core = with_three_saves();
    core.writes(PERSON, A, &core.text(A).replace("101;", "102;"));
    core.saves(A);

    let mut found = None;
    tell(&core.documents, |_| found = Some(asked(&core, A, 3)));

    assert_eq!(found.unwrap().versions.len(), 3);
}

#[test]
fn with_nothing_kept_it_says_why() {
    let core = HistoryCore::over(&[(A, ONE_AND_TWO)]);
    let found = asked(&core, A, 3);
    assert_eq!(found.why.unwrap(), "nothing is in the history of this yet");

    core.writes(PERSON, A, &ONE_AND_TWO.replace("1;", "10;"));
    core.saves(A);
    core.versions.is_full();
    record_the_next(&core.history);
    let why = asked(&core, A, 3).why.unwrap();
    assert!(why.starts_with("the history cannot be read: "), "{why}");

    core.versions.works_again();
    let why = asked(&core, A, 3).why.unwrap();
    assert!(why.starts_with("the history is not kept now: "), "{why}");
}

/// Each of the others could take as long. The file, its text and the versions are read, and then the first text is not.
#[test]
fn after_one_text_that_cannot_be_read_no_other_is_tried() {
    let core = with_three_saves();
    core.versions.is_in_use_after_reads(3);
    let before = core.versions.reads_tried();

    let found = asked(&core, A, 3);

    assert_eq!(core.versions.reads_tried() - before, 4);
    assert_eq!(told(&found), ["Ann Saved", "Ann Saved", "? FirstSeen"]);
}

#[test]
fn a_version_shows_its_whole_text_with_what_it_changed() {
    let core = with_three_saves();
    let found = asked(&core, A, 3);

    let expected = [
        " /// Says one.",
        " fn one() {",
        "-    10;",
        "+    100;",
        "+    101;",
        " }",
    ];
    assert_eq!(lines_of(&core, &found, 0), expected);
    let first = [" /// Says one.", " fn one() {", "     1;", " }"];
    assert_eq!(lines_of(&core, &found, 2), first, "nobody saw it come");
}

#[test]
fn a_version_that_is_very_long_or_wide_is_cut() {
    let core = HistoryCore::over(&[(B, "")]);
    let wide = "é".repeat(LONGEST_LINE + 5);
    saved(
        &core,
        B,
        &format!("//{wide}\n{}", "//\n".repeat(MOST_LINES)),
    );

    let found = asked(&core, B, 1);
    let shown = version_lines(&core.history, found.versions[0].version.id).unwrap();

    assert_eq!((shown.lines.len(), shown.more), (MOST_LINES, 1));
    assert_eq!(shown.lines[0].text.chars().count(), LONGEST_LINE);
}

/// Over a real record, which knows a definition again under another name.
struct OnDisk {
    core: HistoryCore,
    _folder: TempDir,
}

fn on_disk(files: &[(&str, &str)]) -> OnDisk {
    let folder = TempDir::new().unwrap();
    let root = folder.path().join("repository");
    fs::create_dir(&root).unwrap();
    let core = HistoryCore::over_a_record(files, &folder.path().join("histories"), &root);
    OnDisk {
        core,
        _folder: folder,
    }
}

impl OnDisk {
    fn histories(&self) -> PathBuf {
        self._folder.path().join("histories")
    }
}

const SUM: &str = "fn sum(all: &[u64]) -> u64 {\n    let mut sum = 0;\n    for one in all {\n        sum += one;\n    }\n    sum\n}\n";

#[test]
fn a_record_that_was_never_begun_is_not_begun_by_a_question() {
    let on_disk = on_disk(&[(A, SUM)]);

    let found = asked(&on_disk.core, A, 1);

    assert_eq!(found.why.unwrap(), "nothing is in the history of this yet");
    assert!(!on_disk._folder.path().join("histories").exists());
}

#[test]
fn a_function_that_moved_says_where_it_was() {
    let on_disk = on_disk(&[(A, SUM)]);
    let core = &on_disk.core;
    saved(core, A, &SUM.replace("= 0", "= 1"));
    saved(
        core,
        A,
        &SUM.replace("= 0", "= 1").replace("fn sum", "fn total"),
    );

    let found = asked(core, A, 1);

    assert_eq!(found.of.name, "total");
    let expected = [
        "Ann Saved +1 -1 was sum in src/a.rs",
        "Ann Saved +1 -1",
        "? FirstSeen",
    ];
    let told: Vec<_> = told(&found)
        .iter()
        .map(|one| one.replace(" a guess", ""))
        .collect();
    assert_eq!(told, expected);
}

#[test]
fn a_guess_is_marked() {
    let on_disk = on_disk(&[(A, SUM)]);
    let core = &on_disk.core;
    saved(core, A, &SUM.replace("= 0", "= 1"));
    let other = SUM
        .replace("= 0", "= 1")
        .replace("fn sum", "fn total")
        .replace("+= one", "+= *one");
    saved(core, A, &other);

    let found = asked(core, A, 1);

    assert!(found.versions[0].version.is_a_guess(), "{:?}", told(&found));
}

#[test]
fn the_real_record_gives_the_text_of_each_version() {
    let on_disk = on_disk(&[(A, SUM)]);
    let core = &on_disk.core;
    saved(core, A, &SUM.replace("= 0", "= 1"));

    let found = asked(core, A, 1);

    let changed = lines_of(core, &found, 0);
    assert_eq!(
        changed[1..3],
        ["-    let mut sum = 0;", "+    let mut sum = 1;"]
    );
}

/// Its versions from then are not told, and nobody is said to have written what was there before.
#[test]
fn a_version_that_goes_on_from_a_file_that_git_ignores_now_has_no_line_that_is_new() {
    let on_disk = on_disk(&[(B, SUM)]);
    let core = &on_disk.core;
    saved(core, B, &SUM.replace("= 0", "= 1"));
    core.renames(PERSON, B, A);
    core.has_the_line_kept();
    core.disk.ignore(B);

    let found = asked(core, A, 1);

    assert_eq!(told(&found), ["Ann Saved"]);
    let lines = lines_of(core, &found, 0);
    assert_eq!(lines.len(), 7);
    assert!(lines.iter().all(|line| line.starts_with(' ')), "{lines:?}");
}

/// Stands for another program that has the folder of the histories in use until this is dropped. An opening waits 5 s for
/// that.
fn in_use(on_disk: &OnDisk) -> fs::File {
    let lock = fs::File::create(on_disk.histories().join("lock")).unwrap();
    lock.try_lock().unwrap();
    lock
}

#[test]
fn a_record_that_is_in_use_is_said_at_once_and_read_as_soon_as_it_is_free() {
    let on_disk = on_disk(&[(A, SUM)]);
    let core = &on_disk.core;
    saved(core, A, &SUM.replace("= 0", "= 1"));
    let lock = in_use(&on_disk);
    let begun = Instant::now();

    let refused = [asked_once(core, A, 1), asked_once(core, A, 1)];

    assert!(begun.elapsed() < Duration::from_secs(4));
    for found in refused {
        assert!(found.versions.is_empty());
        assert_eq!(found.why.unwrap(), IN_USE);
    }
    drop(lock);
    let found = asked(core, A, 1);
    assert_eq!(told(&found), ["Ann Saved +1 -1", "? FirstSeen"]);
}

/// The opening goes on, and the question does not wait for it. Windows lets nobody delete a file that is open.
#[cfg(unix)]
#[test]
fn a_record_that_is_deleted_while_it_is_opened_is_not_there() {
    let on_disk = on_disk(&[(A, SUM)]);
    let core = &on_disk.core;
    saved(core, A, &SUM.replace("= 0", "= 1"));
    let _lock = in_use(&on_disk);
    assert_eq!(asked_once(core, A, 1).why.unwrap(), IN_USE);
    let entries = fs::read_dir(on_disk.histories()).unwrap();
    let paths = entries.map(|entry| entry.unwrap().path());
    let folder = paths.into_iter().find(|path| path.is_dir()).unwrap();
    fs::remove_dir_all(folder).unwrap();

    let found = asked_once(core, A, 1);

    assert_eq!(found.why.unwrap(), "nothing is in the history of this yet");
}
