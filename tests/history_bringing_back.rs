//! A person has an old version of a definition brought back: what is typed, what is refused, what an undo does, and what the
//! history says of it.

mod support;

use std::fs;

use sorcerer_ide::documents::commands::add_block::{AddBlockRequest, add_block};
use sorcerer_ide::documents::commands::redo::redo;
use sorcerer_ide::documents::commands::undo::undo;
use sorcerer_ide::documents::queries::document_text::document_text;
use sorcerer_ide::documents::queries::place_in_block::PlaceInBlockRequest;
use sorcerer_ide::documents::{BlockNow, DocumentName, Place};
use sorcerer_ide::history::commands::bring_back::{BringBackRequest, BroughtBack, bring_back};
use sorcerer_ide::history::queries::place_now::HistoryPlace;
use sorcerer_ide::history::queries::versions_at::{VersionsAtRequest, VersionsFound, versions_at};
use sorcerer_ide::history::{HistoryRefusal, How, VersionId};
use sorcerer_ide::kernel::hash::Hash;
use sorcerer_ide::kernel::hex_start::HexStart;
use sorcerer_ide::workspace::commands::edit_text::{EditTextRequest, edit_text};
use sorcerer_ide::workspace::queries::file_text::file_text;
use sorcerer_ide::workspace::{TextEdit, TimeOfTheVersion};
use support::fixed_clock::held;
use support::history_core::{HistoryCore, PERSON, file, said};
use support::kept_record::KeptRecord;
use support::lines_of_nodes::{NodesRequest, nodes};
use tempfile::TempDir;

const A: &str = "src/a.rs";
const B: &str = "src/b.rs";

const FIRST: &str = "fn one() {\n    1;\n}\n\nfn two() {\n    2;\n}\n";
const FN_ONE: &str = "fn one() {";

fn second() -> String {
    FIRST.replace("    1;\n", "    10;\n    11;\n")
}

/// `fn one` was `1;`, and is `10;` and `11;` since a save.
fn with_a_save() -> HistoryCore {
    let core = HistoryCore::over(&[(A, FIRST)]);
    saved(&core, A, &second());
    core
}

fn saved(core: &HistoryCore, path: &str, text: &str) {
    core.writes(PERSON, path, text);
    core.saves(path);
    core.has_the_line_kept();
}

/// A block of the first node of the file that begins with `first_line`, or of the whole file for an empty one.
fn shown(core: &HistoryCore, path: &str, first_line: &str) -> BlockNow {
    let every_node = NodesRequest {
        file: file(path),
        kind: None,
        lines: None,
    };
    let found = nodes(&core.workspace, &every_node).unwrap();
    let is_it = |line: &str| !first_line.is_empty() && line == first_line;
    let node = found.into_iter().filter(|node| node.kind != "file");
    let node = node
        .filter(|node| node.kind != "source_file" && node.kind != "document")
        .find(|node| is_it(&node.first_line));
    let request = AddBlockRequest {
        document: DocumentName::main(),
        file: file(path),
        node: node.map(|node| held(node.id)),
        at: None,
        place: Place::Bottom,
    };
    add_block(&core.documents, &request).unwrap().block
}

fn place_in(block: &BlockNow, byte: usize) -> PlaceInBlockRequest {
    PlaceInBlockRequest {
        document: DocumentName::main(),
        block: block.number,
        version: HexStart::parse(&block.version.to_string()).unwrap(),
        last_change: block.last_change,
        finding: block.finding,
        range: byte..byte,
    }
}

/// What a person has read who asked for the history at a place, and chooses from.
struct Read {
    place: PlaceInBlockRequest,
    found: VersionsFound,
}

fn read_at(core: &HistoryCore, block: &BlockNow, byte: usize) -> Read {
    let place = place_in(block, byte);
    let request = VersionsAtRequest {
        place: HistoryPlace::InABlock(place.clone()),
        most: 100,
    };
    let mut tries = (0..100).map(|_| versions_at(&core.history, &request).unwrap());
    let is_read = |found: &VersionsFound| !found.versions.is_empty();
    let found = tries.find(is_read).expect("there are versions");
    Read { place, found }
}

impl Read {
    fn id(&self, version: usize) -> VersionId {
        self.found.versions[version].version.id
    }

    fn brings_back(
        &self,
        core: &HistoryCore,
        version: usize,
    ) -> Result<BroughtBack, HistoryRefusal> {
        self.brings_back_id(core, self.id(version))
    }

    fn brings_back_id(
        &self,
        core: &HistoryCore,
        version: VersionId,
    ) -> Result<BroughtBack, HistoryRefusal> {
        let request = BringBackRequest {
            place: self.place.clone(),
            seen: self.found.seen,
            version,
        };
        bring_back(&core.history, &request)
    }
}

fn undoes(core: &HistoryCore) {
    undo(&core.documents, &DocumentName::main(), PERSON).unwrap();
    core.follows();
}

fn redoes(core: &HistoryCore) {
    redo(&core.documents, &DocumentName::main(), PERSON).unwrap();
    core.follows();
}

fn is_unsaved(core: &HistoryCore, path: &str) -> bool {
    file_text(&core.workspace, &file(path)).unwrap().unsaved
}

/// The texts of the blocks, top first.
fn texts_shown(core: &HistoryCore) -> Vec<String> {
    let document = document_text(&core.documents, &DocumentName::main()).unwrap();
    let blocks = document.blocks.into_iter();
    blocks.map(|block| block.text).collect()
}

/// The changes that were kept since the first save.
fn kept_since(core: &HistoryCore) -> Vec<String> {
    core.has_the_line_kept();
    core.versions.kept()[1..].iter().map(said).collect()
}

#[test]
fn an_old_version_is_the_text_of_the_definition_again_and_nothing_is_saved() {
    let core = with_a_save();
    let (one, _two) = (shown(&core, A, FN_ONE), shown(&core, A, "fn two() {"));

    let brought = read_at(&core, &one, 0).brings_back(&core, 1).unwrap();

    assert_eq!(core.text(A), FIRST);
    assert_eq!((brought.file, brought.line), (file(A), 1));
    assert_eq!(brought.typed.unwrap().files.len(), 1);
    assert_eq!(core.disk.read(A).unwrap(), second());
    assert!(is_unsaved(&core, A));
    assert_eq!(
        texts_shown(&core),
        ["fn one() {\n    1;\n}\n", "fn two() {\n    2;\n}\n"]
    );
}

#[test]
fn one_undo_takes_it_back_and_a_redo_makes_it_again() {
    let core = with_a_save();
    let one = shown(&core, A, FN_ONE);
    read_at(&core, &one, 0).brings_back(&core, 1).unwrap();
    core.follows();

    undoes(&core);
    assert_eq!(core.text(A), second());
    assert!(!is_unsaved(&core, A));

    redoes(&core);
    assert_eq!(core.text(A), FIRST);
}

/// The save after it has nothing more to keep.
#[test]
fn the_new_version_names_the_one_that_came_back_and_is_there_once() {
    let core = with_a_save();
    let one = shown(&core, A, FN_ONE);
    let read = read_at(&core, &one, 0);

    read.brings_back(&core, 1).unwrap();
    core.follows();
    core.saves(A);

    let expected = format!("Ann brought back: {A} {:?} -> {FIRST:?}", second());
    assert_eq!(kept_since(&core), [expected]);
    let kept = core.versions.kept();
    assert_eq!(kept[1].change.how, How::BroughtBack(read.id(1)));
}

/// Else the change would say that the person brought back what they had typed.
#[test]
fn what_was_typed_before_is_kept_first() {
    let core = with_a_save();
    let one = shown(&core, A, FN_ONE);
    let typed = second().replace("2;", "20;");
    core.writes(PERSON, A, &typed);

    read_at(&core, &one, 0).brings_back(&core, 1).unwrap();
    core.follows();

    let both = typed.replace("    10;\n    11;\n", "    1;\n");
    assert_eq!(core.text(A), both);
    let expected = [
        format!("Ann was built on: {A} {:?} -> {typed:?}", second()),
        format!("Ann brought back: {A} {typed:?} -> {both:?}"),
    ];
    assert_eq!(kept_since(&core), expected);
}

/// The undo is a change of its own, by the save after it.
#[test]
fn an_undo_after_it_is_told_as_one() {
    let core = with_a_save();
    let one = shown(&core, A, FN_ONE);
    read_at(&core, &one, 0).brings_back(&core, 1).unwrap();
    core.follows();
    undoes(&core);

    let expected = [
        format!("Ann brought back: {A} {:?} -> {FIRST:?}", second()),
        format!("Ann saved: {A} {FIRST:?} -> {:?}", second()),
    ];
    assert_eq!(kept_since(&core), expected);
}

#[test]
fn code_that_changed_since_the_list_was_read_is_refused() {
    let core = with_a_save();
    let one = shown(&core, A, FN_ONE);
    let read = read_at(&core, &one, 0);
    let changed = second().replace("11;", "12;");
    core.writes(core.agent(), A, &changed);

    let refused = read.brings_back(&core, 1).unwrap_err();

    assert_eq!(refused, HistoryRefusal::ChangedSinceRead);
    assert_eq!(
        refused.text(),
        "the code has changed since this list was read"
    );
    assert_eq!(core.text(A), changed);
}

/// An agent put two lines above, and nobody has followed that yet.
#[test]
fn a_change_elsewhere_in_the_file_does_not_matter() {
    let core = with_a_save();
    saved(&core, A, &second().replace("2;", "20;"));
    let two = shown(&core, A, "fn two() {");
    let read = read_at(&core, &two, 0);
    let above = TextEdit {
        file: file(A),
        version: HexStart::parse(&two.version.to_string()).unwrap(),
        time: TimeOfTheVersion::Latest,
        range: 0..0,
        text: "\n\n".to_string(),
    };
    let request = EditTextRequest {
        edits: vec![above],
        author: core.agent(),
    };
    edit_text(&core.workspace, &request).unwrap();

    let brought = read.brings_back(&core, 1).unwrap();

    assert_eq!(core.text(A), format!("\n\n{}", second()));
    assert_eq!(brought.line, 8);
}

/// The version was read for `fn one`, and by now `fn two` stands at the place.
#[test]
fn a_definition_that_is_gone_is_refused() {
    let core = with_a_save();
    let one = shown(&core, A, FN_ONE);
    let read = read_at(&core, &one, 0);
    let without = "\nfn two() {\n    2;\n}\n";
    core.writes(core.agent(), A, without);

    assert!(read.brings_back(&core, 1).is_err());
    assert_eq!(core.text(A), without);
}

#[test]
fn a_text_that_is_there_already_changes_nothing() {
    let core = with_a_save();
    let one = shown(&core, A, FN_ONE);
    core.follows();

    let brought = read_at(&core, &one, 0).brings_back(&core, 0).unwrap();

    assert_eq!(brought.typed, None);
    assert!(!is_unsaved(&core, A));
    assert_eq!(core.follows(), []);
}

/// The cursor is in no definition, so the list is that of the file, and so is what comes back.
#[test]
fn a_version_of_the_whole_file_is_the_whole_file() {
    let core = with_a_save();
    saved(&core, A, &second().replace("2;", "20;"));
    let whole = shown(&core, A, "");
    let between = second().find("\nfn two").unwrap();

    let read = read_at(&core, &whole, between);
    assert_eq!(read.found.of.name, "");
    read.brings_back(&core, 2).unwrap();

    assert_eq!(core.text(A), FIRST);
    undoes(&core);
    assert_eq!(core.text(A), second().replace("2;", "20;"));
}

/// A method in a block of its own keeps that block when a version of the `impl` around it comes back.
#[test]
fn what_is_the_same_stays_in_its_blocks() {
    let first = "struct S;\n\nimpl S {\n    fn a() {\n        1;\n    }\n\n    fn b() {\n        2;\n    }\n}\n";
    let core = HistoryCore::over(&[(A, first)]);
    let later = first.replace("1;", "10;");
    saved(&core, A, &later);
    let around = shown(&core, A, "impl S {");
    let read = read_at(&core, &around, 0);
    assert_eq!(read.found.kind, "impl");

    read.brings_back(&core, 1).unwrap();

    assert_eq!(core.text(A), first);
    assert_eq!(texts_shown(&core).concat(), &first["struct S;\n\n".len()..]);
}

/// `pub` comes back at the very first byte of the block, and is in it.
#[test]
fn what_comes_at_the_edge_of_a_block_is_in_it() {
    let first = "#[test]\nfn one() {}\n";
    let core = HistoryCore::over(&[("notes/a.txt", first)]);
    saved(&core, "notes/a.txt", "fn one() {}\n");
    let whole = shown(&core, "notes/a.txt", "");
    read_at(&core, &whole, 0).brings_back(&core, 1).unwrap();
    assert_eq!(texts_shown(&core), [first]);

    let first = "pub fn one() {\n    1;\n}\n";
    let core = HistoryCore::over(&[(A, first)]);
    saved(&core, A, "fn one() {\n    1;\n}\n");
    let one = shown(&core, A, FN_ONE);
    read_at(&core, &one, 0).brings_back(&core, 1).unwrap();
    assert_eq!(texts_shown(&core), [first]);
}

/// The last section had no line end then, and there is another one below it now.
#[test]
fn what_comes_back_is_not_joined_to_what_is_below_it() {
    let first = "# A\n\none";
    let core = HistoryCore::over(&[("a.md", first)]);
    let later = "# A\n\n1\n\n# B\n\ntwo\n";
    saved(&core, "a.md", later);
    let section = shown(&core, "a.md", "# A");
    let read = read_at(&core, &section, 0);

    read.brings_back(&core, 1).unwrap();

    let text = core.text("a.md");
    assert!(text.starts_with("# A\n\none\n"), "{text:?}");
    assert!(text.ends_with("# B\n\ntwo\n"), "{text:?}");
}

/// The file was given the line ends of Windows since.
#[test]
fn the_line_ends_are_those_that_the_file_has_now() {
    let core = with_a_save();
    let of_windows = second().replace('\n', "\r\n");
    saved(&core, A, &of_windows);
    let one = shown(&core, A, FN_ONE);
    let read = read_at(&core, &one, 0);
    let oldest = read.found.versions.len() - 1;

    read.brings_back(&core, oldest).unwrap();

    assert_eq!(core.text(A), FIRST.replace('\n', "\r\n"));
}

#[test]
fn a_file_that_git_ignores_now_brings_nothing_back() {
    let core = with_a_save();
    let one = shown(&core, A, FN_ONE);
    let read = read_at(&core, &one, 0);
    core.disk.ignore(A);

    let refused = read.brings_back(&core, 1).unwrap_err();

    let why = "Git ignores this file, so it has no history";
    assert_eq!(refused.text(), why);
    assert_eq!(core.text(A), second());
}

#[test]
fn a_version_that_is_not_there_brings_nothing_back() {
    let core = with_a_save();
    let one = shown(&core, A, FN_ONE);
    let read = read_at(&core, &one, 0);
    let version = VersionId::new([9; 32]);

    let refused = read.brings_back_id(&core, version).unwrap_err();

    assert_eq!(refused, HistoryRefusal::NoSuchVersion { version });
    assert_eq!(core.text(A), second());
}

/// `fn one` was taken out, saved, and written again. In between it had no text.
#[test]
fn the_end_of_a_definition_has_no_text_to_bring_back() {
    let core = with_a_save();
    saved(&core, A, "fn two() {\n    2;\n}\n");
    saved(&core, A, &second());
    let one = shown(&core, A, FN_ONE);
    let read = read_at(&core, &one, 0);
    let versions = &read.found.versions;
    let end = versions.iter().position(|one| one.version.is_gone).unwrap();

    let refused = read.brings_back(&core, end).unwrap_err();

    assert_eq!(refused, HistoryRefusal::IsTheEnd);
    assert_eq!(core.text(A), second());
}

/// Two are called `one`. That one is brought back which the person asked at, and the other stays.
#[test]
fn of_several_of_one_name_only_the_one_asked_at_changes() {
    let two_ones = |first: &str, last: &str| {
        format!(
            "#[cfg(a)]\nfn one() {{\n    {first};\n}}\n\n#[cfg(b)]\nfn one() {{\n    {last};\n}}\n"
        )
    };
    let core = HistoryCore::over(&[(A, &two_ones("1", "2"))]);
    let later = two_ones("1", "20");
    saved(&core, A, &later);
    let whole = shown(&core, A, "");
    let read = read_at(&core, &whole, later.find("20").unwrap());
    assert_eq!(read.found.of.name, "one#2");

    read.brings_back(&core, 1).unwrap();

    assert_eq!(core.text(A), two_ones("1", "2"));
}

/// Over the real record, which knows a function again that went to another file, and refuses a change that names no version.
#[test]
fn a_function_that_moved_gets_its_text_from_the_file_it_was_in() {
    let folder = TempDir::new().unwrap();
    let (histories, root) = (folder.path().join("histories"), folder.path().join("root"));
    fs::create_dir(&root).unwrap();
    let sum = "fn sum(all: &[u64]) -> u64 {\n    let mut sum = 0;\n    for one in all {\n        sum += one;\n    }\n    sum\n}\n";
    let core = HistoryCore::over_a_record(&[(A, sum), (B, "fn b() {}\n")], &histories, &root);
    let later = sum.replace("= 0", "= 1");
    saved(&core, A, &later);
    core.renames(PERSON, A, "src/c.rs");
    core.has_the_line_kept();
    let block = shown(&core, "src/c.rs", "fn sum(all: &[u64]) -> u64 {");
    let read = read_at(&core, &block, 0);
    let oldest = read.found.versions.len() - 1;

    let brought = read.brings_back(&core, oldest).unwrap();
    core.follows();
    core.saves("src/c.rs");
    core.has_the_line_kept();

    assert_eq!(brought.file, file("src/c.rs"));
    assert_eq!(core.text("src/c.rs"), sum);
    let versions = KeptRecord::of(&histories, &root).versions("src/c.rs");
    let expected = format!("src/c.rs: Ann brought back {sum:?}");
    assert_eq!(versions.last(), Some(&expected), "{versions:#?}");
    assert_eq!(versions.iter().filter(|one| **one == expected).count(), 1);
}

/// The list says of which text it is.
#[test]
fn what_was_read_is_named_by_its_hash() {
    let core = with_a_save();
    let one = shown(&core, A, FN_ONE);
    let read = read_at(&core, &one, 0);
    let text = "fn one() {\n    10;\n    11;\n}";
    assert_eq!(read.found.seen, Hash::of(&[text.as_bytes()]));
}
