//! `find` for lines in `definitions`: which lines of the repository have a text, what is around each of them, and which
//! part of a long one is shown.

mod support;

use std::fs;
use std::ops::Range;
use std::sync::Arc;

use sorcerer_ide::definitions::commands::read_the_repository::read_the_repository;
use sorcerer_ide::definitions::main::Definitions;
use sorcerer_ide::definitions::queries::find::{FindRequest, FoundRows, find};
use sorcerer_ide::definitions::{FoundLine, FoundRow, IgnoredFiles, Rest, What};
use sorcerer_ide::kernel::hex_start::HexStart;
use sorcerer_ide::kernel::text::Text;
use sorcerer_ide::workspace::commands::edit_text::{EditTextRequest, edit_text};
use sorcerer_ide::workspace::main::{TestDisk, Workspace};
use sorcerer_ide::workspace::{Author, FilePath, TextEdit, TimeOfTheVersion};
use support::{A_PATH, VERSION_A};
use tempfile::TempDir;

/// A repository in memory that was not read yet.
fn unread(files: &[(&str, &str)]) -> (Definitions, Arc<Workspace>, TestDisk) {
    let (workspace, disk) = Workspace::in_memory();
    for (path, text) in files {
        disk.write(path, text);
    }
    let workspace = Arc::new(workspace);
    let definitions = Definitions::in_memory(Arc::clone(&workspace));
    (definitions, workspace, disk)
}

fn repository_of(files: &[(&str, &str)]) -> Definitions {
    let (definitions, ..) = unread(files);
    read(&definitions);
    definitions
}

fn read(definitions: &Definitions) {
    read_the_repository(definitions, |_| ()).unwrap();
}

fn found(definitions: &Definitions, typed: &str) -> FoundRows {
    let request = FindRequest {
        what: What::Lines,
        typed: typed.to_string(),
        ignored: IgnoredFiles::Found,
    };
    find(definitions, &request).unwrap()
}

fn rows(definitions: &Definitions, typed: &str) -> Vec<FoundRow> {
    found(definitions, typed).rows
}

fn line_of(row: &FoundRow) -> &FoundLine {
    row.line.as_ref().unwrap()
}

/// The only line of the only file `a.txt` that has `typed`.
fn only_line(text: &str, typed: &str) -> FoundLine {
    let rows = rows(&repository_of(&[("a.txt", text)]), typed);
    assert_eq!(rows.len(), 1);
    line_of(&rows[0]).clone()
}

/// The file and the line of each row.
fn places(definitions: &Definitions, typed: &str) -> Vec<(String, usize)> {
    let place = |row: &FoundRow| (row.file.to_string(), line_of(row).number);
    rows(definitions, typed).iter().map(place).collect()
}

/// The name around each line that has `typed`, and an empty one for a line that no definition has.
fn names_around(path: &str, text: &str, typed: &str) -> Vec<String> {
    let rows = rows(&repository_of(&[(path, text)]), typed).into_iter();
    rows.map(|row| {
        assert_eq!(row.node.is_none(), row.name.is_empty());
        row.name
    })
    .collect()
}

/// What is marked in the piece.
fn marked(line: &FoundLine) -> Vec<&str> {
    let marks = line.in_piece.iter();
    marks.map(|mark| &line.piece[mark.clone()]).collect()
}

// --- What is around a line ---

#[test]
fn a_line_is_found_with_the_definition_around_it() {
    let definitions = repository_of(&[(A_PATH, VERSION_A)]);

    let rows = rows(&definitions, "self.time");

    assert_eq!(rows.len(), 1);
    let row = &rows[0];
    assert_eq!(
        (row.name.as_str(), row.word.as_str(), row.file.as_str()),
        ("FixedClock::now", "fn", A_PATH)
    );
    assert_eq!(row.node.unwrap().position, 106);
    let line = FoundLine {
        number: 36,
        byte: VERSION_A.find("self.time").unwrap(),
        version: Text::new(VERSION_A).version(),
        piece: "self.time".to_string(),
        in_piece: vec![Range { start: 0, end: 9 }],
    };
    assert_eq!(line_of(row), &line);
}

#[test]
fn the_smallest_definition_is_the_one() {
    let text =
        "impl A {\n    fn one() {}\n    // between\n\n    /// Says two.\n    fn two() {}\n}\n";

    assert_eq!(names_around("a.rs", text, "between"), ["A"]);
    assert_eq!(names_around("a.rs", text, "says two"), ["A::two"]);
    assert_eq!(names_around("a.rs", text, "one()"), ["A::one"]);
}

#[test]
fn a_line_in_no_definition_has_no_node() {
    assert_eq!(names_around("a.rs", "use a::b;\nfn c() {}\n", "a::b"), [""]);
    assert_eq!(names_around("a.json", "{\"a\": 1}\n", "\"a\""), [""]);
    assert_eq!(names_around("a.txt", "plain text\n", "text"), [""]);
    assert_eq!(names_around("a.rs", "fn a( {}\n", "fn a"), [""]);
}

#[test]
fn a_paragraph_is_in_its_section() {
    let text = "Before.\n\n# Goal\n\nTo find it.\n\n## Part\n\nMore.\n";

    assert_eq!(names_around("a.md", text, "to find"), ["Goal"]);
    assert_eq!(names_around("a.md", text, "more."), ["Part"]);
    assert_eq!(names_around("a.md", text, "before"), [""]);
}

// --- Which lines, and in which order ---

#[test]
fn the_lines_of_a_file_stay_together() {
    let text = "x\nhere\nx\nhere\n";
    let definitions = repository_of(&[("b.txt", text), ("a.txt", text)]);

    let expected = [("a.txt", 2), ("a.txt", 4), ("b.txt", 2), ("b.txt", 4)];
    let expected = expected.map(|(path, line)| (path.to_string(), line));
    assert_eq!(places(&definitions, "here"), expected);
}

#[test]
fn two_matches_on_a_line_are_one_row() {
    let line = only_line("x\nab cd ab\n", "ab");

    assert_eq!((line.number, line.byte), (2, 2));
    assert_eq!(line.in_piece, [0..2, 6..8]);
}

#[test]
fn the_line_is_one_text() {
    let definitions = repository_of(&[("a.txt", "the page is blank\n")]);

    assert_eq!(rows(&definitions, "page is").len(), 1);
    assert_eq!(rows(&definitions, "page is ").len(), 1);
    assert_eq!(rows(&definitions, "is page").len(), 0);
    assert_eq!(rows(&definitions, "Page").len(), 0);
}

#[test]
fn no_match_goes_from_one_line_to_the_next() {
    let definitions = repository_of(&[("a.txt", "ab\ncd\n\nab\n")]);

    assert_eq!(rows(&definitions, "b\nc").len(), 0);
    assert_eq!(rows(&definitions, "\n").len(), 0);
}

#[test]
fn a_line_ends_before_its_line_end() {
    let definitions = repository_of(&[("a.txt", "one x\r\ntwo x\r\nthree x")]);

    let rows = rows(&definitions, "x");

    let pieces: Vec<&str> = rows.iter().map(|row| line_of(row).piece.as_str()).collect();
    assert_eq!(pieces, ["one x", "two x", "three x"]);
    let numbers: Vec<usize> = rows.iter().map(|row| line_of(row).number).collect();
    assert_eq!(numbers, [1, 2, 3]);
}

#[test]
fn nothing_typed_finds_nothing() {
    let found = found(&repository_of(&[("a.txt", "a\n")]), "");

    assert_eq!((found.rows.len(), found.rest), (0, Rest::Nothing));
}

// --- The piece of a line ---

#[test]
fn the_blanks_at_its_ends_are_left_out_and_a_tab_is_a_blank() {
    let line = only_line("\t\ta\tb  \n", "b");

    assert_eq!(line.piece, "a b");
    assert_eq!(marked(&line), ["b"]);
    assert_eq!(line.byte, 4);
}

#[test]
fn a_blank_that_matches_is_shown() {
    let line = only_line("    a  \n", "  a ");

    assert_eq!(line.piece, "  a ");
    assert_eq!(marked(&line), ["  a "]);
}

#[test]
fn a_long_line_is_a_piece_around_the_match() {
    let long = format!("{}need{}\n", "x".repeat(5_000), "y".repeat(5_000));

    let line = only_line(&long, "need");

    let expected = format!("...{}need{}", "x".repeat(20), "y".repeat(173));
    assert_eq!(line.piece, expected);
    assert_eq!(line.piece.chars().count(), 200);
    assert_eq!(marked(&line), ["need"]);
    assert_eq!(line.byte, 5_000);
}

/// The match ends at character 40 of the first line, and at 41 of the second.
#[test]
fn a_match_far_from_the_start_is_brought_nearer() {
    let in_sight = only_line(&format!("  {}need\n", "é".repeat(36)), "need");
    assert_eq!(in_sight.piece, format!("{}need", "é".repeat(36)));

    let brought = only_line(&format!("  {}need\n", "é".repeat(37)), "need");
    assert_eq!(brought.piece, format!("...{}need", "é".repeat(20)));
    assert_eq!(marked(&brought), ["need"]);
}

#[test]
fn a_long_line_with_the_match_at_its_start_is_cut_at_its_end() {
    let line = only_line(&format!("need{}\n", "é".repeat(500)), "need");

    assert_eq!(line.piece, format!("need{}", "é".repeat(196)));
}

// --- How many ---

#[test]
fn _200_rows_and_then_the_rest_is_said() {
    let found_among = |lines: usize| {
        let half = "here\n".repeat(lines / 2);
        let other_half = "here\n".repeat(lines - lines / 2);
        found(
            &repository_of(&[("a.txt", &half), ("b.txt", &other_half)]),
            "here",
        )
    };

    let all = found_among(200);
    assert_eq!((all.rows.len(), all.rest), (200, Rest::Nothing));
    let too_many = found_among(201);
    assert_eq!((too_many.rows.len(), too_many.rest), (200, Rest::LeftOut));
}

/// The short files are searched before the long ones that they stand between.
#[test]
fn the_rows_are_the_first_whatever_ends_first() {
    let long = "nothing of it\n".repeat(4_000) + "here\n";
    let paths: Vec<String> = (100..400).map(|number| format!("{number}.txt")).collect();
    let text_of = |number: usize| {
        if number.is_multiple_of(2) {
            &long
        } else {
            "here\n"
        }
    };
    let files: Vec<(&str, &str)> = paths
        .iter()
        .enumerate()
        .map(|(number, path)| (path.as_str(), text_of(number)))
        .collect();
    let in_turn = found(&repository_of(&files), "here");
    assert_eq!((in_turn.rows.len(), in_turn.rest), (200, Rest::LeftOut));

    let folder = TempDir::new().unwrap();
    for (path, text) in &files {
        fs::write(folder.path().join(path), text).unwrap();
    }
    let (workspace, _) = Workspace::real(folder.path().to_path_buf());
    let at_once = Definitions::real(Arc::new(workspace));
    read(&at_once);

    for _ in 0..20 {
        assert_eq!(found(&at_once, "here"), in_turn);
    }
}

// --- What is searched ---

#[test]
fn unsaved_edits_are_searched() {
    let (definitions, workspace, _disk) = unread(&[("src/a.rs", "fn before() {}\n")]);
    read(&definitions);
    let edit = TextEdit {
        file: FilePath::new("src/a.rs").unwrap(),
        version: HexStart::parse(&Text::new("fn before() {}\n").version().to_string()).unwrap(),
        time: TimeOfTheVersion::Latest,
        range: 3..9,
        text: "after".to_string(),
    };
    let request = EditTextRequest {
        edits: vec![edit],
        author: Author::Person,
    };
    edit_text(&workspace, &request).unwrap();

    read(&definitions);

    assert_eq!(rows(&definitions, "before").len(), 0);
    let after = rows(&definitions, "after");
    assert_eq!(after[0].name, "after");
    let version = Text::new("fn after() {}\n").version();
    assert_eq!(line_of(&after[0]).version, version);
}

#[test]
fn a_file_that_is_no_text_is_passed_over() {
    let (definitions, _workspace, disk) = unread(&[("b.txt", "here\n")]);
    disk.write_bytes("a.bin", b"here\xff\n");
    read(&definitions);

    assert_eq!(places(&definitions, "here"), [("b.txt".to_string(), 1)]);
}

#[test]
fn a_file_over_2_mb_is_searched() {
    let text = format!("fn a() {{}}\n{}here\n", " ".repeat(2_000_000));
    let rows = rows(&repository_of(&[("src/a.rs", &text)]), "here");

    assert_eq!(rows.len(), 1);
    assert_eq!((rows[0].name.as_str(), line_of(&rows[0]).number), ("", 2));
    assert_eq!(line_of(&rows[0]).piece, "here");
}

#[test]
fn before_the_first_reading_it_is_not_complete() {
    let (definitions, ..) = unread(&[("a.txt", "here\n")]);

    let before = found(&definitions, "here");
    assert_eq!((before.rows.len(), before.complete), (0, false));

    read(&definitions);
    let after = found(&definitions, "here");
    assert_eq!((after.rows.len(), after.complete), (1, true));
}

#[test]
fn an_ignored_file_is_not_searched() {
    let folder = TempDir::new().unwrap();
    fs::create_dir(folder.path().join(".git")).unwrap();
    fs::write(folder.path().join(".gitignore"), "built.txt\n").unwrap();
    fs::write(folder.path().join("a.txt"), "here\n").unwrap();
    fs::write(folder.path().join("built.txt"), "here\n").unwrap();
    let (workspace, _) = Workspace::real(folder.path().to_path_buf());
    let definitions = Definitions::real(Arc::new(workspace));
    read(&definitions);

    assert_eq!(places(&definitions, "here"), [("a.txt".to_string(), 1)]);
}
