//! `definition_at` and `deletion_of` in `workspace`: which definition is around a byte, what it is called, and
//! which bytes go when it is deleted.

mod support;

use sorcerer_ide::kernel::hex_start::HexStart;
use sorcerer_ide::kernel::text::Text;
use sorcerer_ide::workspace::commands::delete_node::{DeleteNodeRequest, delete_node};
use sorcerer_ide::workspace::commands::edit_text::{EditTextRequest, edit_text};
use sorcerer_ide::workspace::commands::save_file::{SaveFileRequest, save_file};
use sorcerer_ide::workspace::main::{TestDisk, Workspace};
use sorcerer_ide::workspace::queries::definition_at::{DefinitionAtRequest, definition_at};
use sorcerer_ide::workspace::queries::definitions_holding::{
    DefinitionsHoldingRequest, definitions_holding,
};
use sorcerer_ide::workspace::queries::deletion_of::deletion_of;
use sorcerer_ide::workspace::queries::file_mark::file_mark;
use sorcerer_ide::workspace::queries::file_text::file_text;
use sorcerer_ide::workspace::queries::text_and_definitions::{
    TextAndDefinitionsRequest, text_and_definitions,
};
use sorcerer_ide::workspace::queries::unsaved_files::unsaved_files;
use sorcerer_ide::workspace::{
    Author, Definition, FilePath, HeldNode, ListedDefinition, Refusal, TextAndDefinitions,
    TextEdit, TimeOfTheVersion,
};
use support::{A_PATH, VERSION_A, held};

const RUST: &str = "src/small.rs";

fn file(path: &str) -> FilePath {
    FilePath::new(path).unwrap()
}

fn workspace_with(path: &str, text: &str) -> (Workspace, TestDisk) {
    let (workspace, disk) = Workspace::in_memory();
    disk.write(path, text);
    (workspace, disk)
}

/// The definition around the byte where `at` first stands in the text, as the workspace has it.
fn around(workspace: &Workspace, path: &str, at: &str) -> Result<Option<Definition>, Refusal> {
    let text = file_text(workspace, &file(path)).unwrap().text;
    around_byte(workspace, path, text.find(at).unwrap())
}

fn around_byte(
    workspace: &Workspace,
    path: &str,
    byte: usize,
) -> Result<Option<Definition>, Refusal> {
    let request = DefinitionAtRequest {
        file: file(path),
        version: file_text(workspace, &file(path)).unwrap().version,
        byte,
    };
    definition_at(workspace, &request)
}

/// The word, the name and the lines of the definition around `at` in `text`, as `fn now 35-37`.
fn called(path: &str, text: &str, at: &str) -> Option<String> {
    let (workspace, _disk) = workspace_with(path, text);
    let found = around(&workspace, path, at).unwrap()?;
    let (first, last) = found.lines;
    Some(format!("{} {} {first}-{last}", found.word, found.name))
}

fn assert_called(path: &str, text: &str, cases: &[(&str, Option<&str>)]) {
    for (at, expected) in cases {
        assert_eq!(
            called(path, text, at).as_deref(),
            *expected,
            "around {at:?}"
        );
    }
}

/// Types `text` in place of the first `old` in the file, and settles nothing.
fn type_over(workspace: &Workspace, path: &str, old: &str, text: &str) {
    let now = file_text(workspace, &file(path)).unwrap();
    let at = now.text.find(old).unwrap();
    let edit = TextEdit {
        file: file(path),
        version: held_version(&now.text),
        time: TimeOfTheVersion::Latest,
        range: at..at + old.len(),
        text: text.to_string(),
    };
    let request = EditTextRequest {
        edits: vec![edit],
        author: Author::Person,
    };
    edit_text(workspace, &request).unwrap();
}

fn held_version(text: &str) -> HexStart {
    HexStart::parse(&Text::new(text).version().to_string()).unwrap()
}

/// What is left of `text` once the definition around `at` is deleted, by the edit that `deletion_of` gives. It is
/// the text that `delete_node` leaves, and nothing was changed by asking.
fn left_without(path: &str, text: &str, at: &str) -> Result<String, Refusal> {
    let (workspace, _disk) = workspace_with(path, text);
    let node = around(&workspace, path, at).unwrap().unwrap().node;
    let worked_out = deletion_of(&workspace, &file(path), &held(node));
    assert_eq!(unsaved_files(&workspace).unwrap(), []);
    let request = DeleteNodeRequest {
        file: file(path),
        node: held(node),
        author: Author::Person,
    };
    let deleted = delete_node(&workspace, &request);
    let worked_out = match (worked_out, deleted) {
        (Ok(worked_out), Ok(deleted)) => {
            assert_eq!(worked_out.lines, deleted.lines);
            worked_out
        }
        (worked_out, deleted) => {
            assert_eq!(worked_out.clone().unwrap_err(), deleted.unwrap_err());
            return Err(worked_out.unwrap_err());
        }
    };
    let mut left = text.to_string();
    left.replace_range(worked_out.edit.range, &worked_out.edit.text);
    assert_eq!(left, file_text(&workspace, &file(path)).unwrap().text);
    Ok(left)
}

// --- Rust ---

#[test]
fn the_definitions_of_version_a() {
    let cases = [
        ("self.time", Some("fn now 35-37")),
        ("Self { time }", Some("fn at 28-31")),
        ("/// A clock that always says", Some("fn at 28-31")),
        ("time: SystemTime,", Some("struct FixedClock 7-25")),
        ("impl FixedClock", Some("impl FixedClock 27-32")),
        ("impl Clock for", Some("impl Clock for FixedClock 34-38")),
        ("use std::time", None),
    ];
    assert_called(A_PATH, VERSION_A, &cases);
}

/// What `definitions_holding` calls each of the pairs of `lines`.
fn holding(
    workspace: &Workspace,
    path: &str,
    lines: &[(usize, usize)],
) -> Result<Vec<Option<String>>, Refusal> {
    let request = DefinitionsHoldingRequest {
        file: file(path),
        version: file_text(workspace, &file(path)).unwrap().version,
        lines: lines.to_vec(),
    };
    let found = definitions_holding(workspace, &request)?.into_iter();
    let called = |definition: Definition| format!("{} {}", definition.word, definition.name);
    Ok(found.map(|definition| definition.map(called)).collect())
}

fn assert_holding(workspace: &Workspace, path: &str, cases: &[((usize, usize), Option<&str>)]) {
    let lines: Vec<(usize, usize)> = cases.iter().map(|(lines, _)| *lines).collect();
    let found = holding(workspace, path, &lines).unwrap();
    for ((lines, expected), found) in cases.iter().zip(&found) {
        assert_eq!(found.as_deref(), *expected, "lines {lines:?}");
    }
    assert_eq!(found.len(), cases.len());
}

#[test]
fn the_smallest_definition_that_holds_both_lines_is_the_one() {
    let (workspace, _disk) = workspace_with(A_PATH, VERSION_A);
    let cases = [
        ((36, 36), Some("fn now")),
        ((35, 37), Some("fn now")),
        ((28, 30), Some("fn at")),
        ((30, 32), Some("impl FixedClock")),
        ((31, 35), None),
        ((3, 3), None),
        ((7, 25), Some("struct FixedClock")),
    ];
    assert_holding(&workspace, A_PATH, &cases);

    // Typed edits that wait are in it, and a line that nobody has is refused.
    type_over(&workspace, A_PATH, "fn now", "fn then");
    type_over(&workspace, A_PATH, "//! ", "//!\n//! ");
    assert_holding(&workspace, A_PATH, &[((36, 38), Some("fn then"))]);
    let no_such_range = Err(Refusal::NoSuchRange { file: file(A_PATH) });
    for lines in [(0, 1), (3, 2), (40, 41)] {
        assert_eq!(holding(&workspace, A_PATH, &[lines]), no_such_range);
    }
    type_over(&workspace, A_PATH, "self.time", "self.time(");
    let not_parsing = holding(&workspace, A_PATH, &[(1, 1)]);
    assert!(matches!(not_parsing, Err(Refusal::NotParsing { .. })));
}

/// A definition that shares a line holds the lines that are all its own.
#[test]
fn a_line_that_two_definitions_share_is_in_neither() {
    let text = "fn a() {\n    one();\n} fn b() {}\nmod c { fn d() {} }\n";
    let (workspace, _disk) = workspace_with(RUST, text);
    let cases = [
        ((2, 2), Some("fn a")),
        ((1, 2), Some("fn a")),
        ((3, 3), None),
        ((4, 4), Some("mod c")),
    ];
    assert_holding(&workspace, RUST, &cases);
}

const EACH_KIND: &str = "\
pub(crate) const fn f<T>() {}
pub struct S<T>(T);
enum E { A }
union U { a: u8 }
const C: u8 = 1;
static mut D: u8 = 1;
type Short<T> = Vec<T>;
macro_rules! make { () => {}; }
mod inner {
    use std::fmt;
}
trait Speaks {
    type Word;
    const LOUD: bool;
    fn speak(&self);
}
unsafe impl<T: Copy> Iterator for S<T>
where
    T: Clone,
{
    type Item = T;
}
impl<T> S<Vec<T>> {}
extern \"C\" {
    fn abs(x: i32) -> i32;
}
make!();
";

#[test]
fn each_kind_of_rust_definition_has_its_word_and_its_name() {
    let cases = [
        ("f<T>()", Some("fn f 1-1")),
        ("S<T>(T)", Some("struct S 2-2")),
        ("A }", Some("enum E 3-3")),
        ("a: u8", Some("union U 4-4")),
        ("C: u8", Some("const C 5-5")),
        ("D: u8", Some("static D 6-6")),
        ("Vec<T>;", Some("type Short 7-7")),
        ("make {", Some("macro make 8-8")),
        ("use std", Some("mod inner 9-11")),
        ("trait Speaks", Some("trait Speaks 12-16")),
        ("Word", Some("type Word 13-13")),
        ("LOUD", Some("const LOUD 14-14")),
        ("speak(", Some("fn speak 15-15")),
        ("T: Clone", Some("impl Iterator for S<T> 17-22")),
        ("Item", Some("type Item 21-21")),
        ("impl<T> S", Some("impl S<Vec<T>> 23-23")),
        ("extern", None),
        ("abs", Some("fn abs 25-25")),
        ("make!();", None),
    ];
    assert_called(RUST, EACH_KIND, &cases);
}

const METHODS: &str = "\
impl D {
    /// Says a.
    #[inline]
    fn a() {
        let one = 1;
    } // the first

    fn b() {
        fn inside() {}
    }
}

#[test]
fn c() {}
";

/// The lines count, not the bytes: the indent before a method is the method's, and what leads it too.
#[test]
fn the_smallest_definition_whose_lines_hold_the_byte_is_the_one() {
    let a = Some("fn a 2-6");
    let cases = [
        ("/// Says", a),
        ("#[inline]", a),
        ("    fn a", a),
        ("one = 1", a),
        ("the first", a),
        ("\n    fn b", Some("impl D 1-11")),
        ("fn inside", Some("fn inside 9-9")),
        ("    }\n}", Some("fn b 8-10")),
        ("#[test]", Some("fn c 13-14")),
        ("\n#[test]", None),
    ];
    assert_called(RUST, METHODS, &cases);
}

/// Where definitions share a line only the bytes can tell them apart.
#[test]
fn of_two_definitions_on_one_line_the_byte_says_which() {
    let text = "mod a { fn b() {} }\nconst C: u8 = 1; const D: u8 = 2;\n";
    let cases = [
        ("b()", Some("fn b 1-1")),
        ("mod a", Some("mod a 1-1")),
        ("C: u8", Some("const C 2-2")),
        ("D: u8", Some("const D 2-2")),
    ];
    assert_called(RUST, text, &cases);
}

// --- The other languages ---

#[test]
fn a_table_is_a_definition_in_toml() {
    let text = "top = 1\n\n# About it.\n[package]\nname = \"é\"\n\n[ a . \"b\" ] # why\nx = 1\n\n[[bin]]\ny = 2\n";
    let cases = [
        ("top", None),
        ("# About", Some("table [package] 3-5")),
        ("name", Some("table [package] 3-5")),
        ("x = 1", Some("table [ a . \"b\" ] 7-8")),
        ("bin", Some("table [[bin]] 10-11")),
        ("\n[package]", Some("table [package] 3-5")),
        ("\n[[bin]]", None),
    ];
    assert_called("Cargo.toml", text, &cases);
}

#[test]
fn a_section_with_a_heading_is_a_definition_in_markdown() {
    let text =
        "Above.\n\n# Title\n\nIt.\n\n## Goal ##\n\n- one\n\n### Deep `x`\n\nText.\n\n## Last\n";
    let cases = [
        ("Above", None),
        ("It.", Some("section Title 3-15")),
        ("one", Some("section Goal 7-13")),
        ("Text.", Some("section Deep `x` 11-13")),
        ("## Last", Some("section Last 15-15")),
    ];
    assert_called("docs/notes.md", text, &cases);
}

/// A heading that is underlined begins no section in the grammar, so its text is in the section above it.
#[test]
fn an_underlined_heading_is_no_section() {
    let text = "Title\n=====\n\nText.\n\n# T\n\nSub\n---\n\nMore.\n";
    let cases = [("Text.", None), ("More.", Some("section T 6-11"))];
    assert_called("docs/notes.md", text, &cases);
}

#[test]
fn the_other_languages_have_no_definitions() {
    assert_called("a.json", "{\"a\": {\"b\": 1}}\n", &[("b", None)]);
    assert_called("a.yml", "a:\n  b: 1\n", &[("b", None)]);
    assert_called("LICENSE", "All rights.\n", &[("All", None)]);
}

// --- What goes ---

#[test]
fn what_goes_is_what_delete_node_takes() {
    let methods = left_without(RUST, METHODS, "one = 1").unwrap();
    assert_eq!(
        methods,
        "impl D {\n    fn b() {\n        fn inside() {}\n    }\n}\n\n#[test]\nfn c() {}\n"
    );
    let windows = "impl D {\r\n    fn a() {}\r\n\r\n    fn b() {}\r\n}\r\n";
    assert_eq!(
        left_without(RUST, windows, "fn a").unwrap(),
        "impl D {\r\n    fn b() {}\r\n}\r\n"
    );
    let toml = "[a]\nx = 1\n\n[b]\ny = 1\n\n[c]\nz = 1\n";
    assert_eq!(
        left_without("a.toml", toml, "y = 1").unwrap(),
        "[a]\nx = 1\n\n[c]\nz = 1\n"
    );
    let markdown = "# T\n\nIt.\n\n## B\n\nb";
    assert_eq!(
        left_without("a.md", markdown, "## B").unwrap(),
        "# T\n\nIt.\n"
    );
}

#[test]
fn the_only_definition_of_a_file_leaves_it_empty() {
    assert_eq!(
        left_without(RUST, "/// A.\nfn a() {}\n", "a()").unwrap(),
        ""
    );
    assert_eq!(left_without(RUST, "fn a() {}", "a()").unwrap(), "");
}

#[test]
fn a_definition_that_shares_its_line_is_refused() {
    let shares = |refusal| matches!(refusal, Err(Refusal::SharesALine { .. }));
    assert!(shares(left_without(RUST, "mod a { fn b() {} }\n", "b()")));
    let two = "const A: u8 = 1; const B: u8 = 2;\n";
    assert!(shares(left_without(RUST, two, "B: u8")));
}

#[test]
fn a_definition_that_changed_since_is_refused() {
    let (workspace, _disk) = workspace_with(A_PATH, VERSION_A);
    let node = around(&workspace, A_PATH, "self.time")
        .unwrap()
        .unwrap()
        .node;
    let now = |node| deletion_of(&workspace, &file(A_PATH), &held(node));
    assert_eq!(now(node).unwrap().lines, (35, 37));

    type_over(&workspace, A_PATH, "//! ", "//!  ");
    assert_eq!(now(node).unwrap().lines, (35, 37));
    type_over(&workspace, A_PATH, "self.time", "self.time.clone()");
    assert!(matches!(now(node), Err(Refusal::NodeChanged { .. })));
    type_over(&workspace, A_PATH, "    fn now", "    // fn now");
    assert!(matches!(now(node), Err(Refusal::NotParsing { .. })));
}

// --- The text as it is now ---

/// The typed edits wait: nobody settled the file. The definition is that of the text as typed, and it still waits.
#[test]
fn the_definition_is_that_of_the_text_as_typed() {
    let (workspace, _disk) = workspace_with(A_PATH, VERSION_A);
    type_over(&workspace, A_PATH, "fn now", "fn then");
    let found = around(&workspace, A_PATH, "self.time").unwrap().unwrap();
    assert_eq!(found.name, "then");
    let node: HeldNode = held(found.node);
    let worked_out = deletion_of(&workspace, &file(A_PATH), &node).unwrap();
    assert_eq!(worked_out.lines, (35, 37));
}

#[test]
fn a_text_that_does_not_parse_has_no_definitions_to_name() {
    let (workspace, _disk) = workspace_with(A_PATH, VERSION_A);
    type_over(&workspace, A_PATH, "self.time", "self.time(");
    let typed_broken = Refusal::NotParsing {
        file: file(A_PATH),
        author: Some(Author::Person),
    };
    assert_eq!(around(&workspace, A_PATH, "self.time"), Err(typed_broken));

    let (workspace, _disk) = workspace_with(RUST, "fn a( {}\n");
    let broken_from_the_start = Refusal::NotParsing {
        file: file(RUST),
        author: None,
    };
    assert_eq!(
        broken_from_the_start.text(),
        "src/small.rs does not parse as it stands."
    );
    assert_eq!(around(&workspace, RUST, "a("), Err(broken_from_the_start));
}

#[test]
fn a_byte_of_another_text_or_of_none_is_refused() {
    let (workspace, _disk) = workspace_with(RUST, "// é\nfn a() {}\n");
    let before = file_text(&workspace, &file(RUST)).unwrap().version;
    for byte in [4, 100] {
        assert_eq!(
            around_byte(&workspace, RUST, byte),
            Err(Refusal::NoSuchRange { file: file(RUST) })
        );
    }
    assert_eq!(around_byte(&workspace, RUST, 16), Ok(None));

    type_over(&workspace, RUST, "a()", "b()");
    let request = DefinitionAtRequest {
        file: file(RUST),
        version: before,
        byte: 0,
    };
    assert_eq!(
        definition_at(&workspace, &request),
        Err(Refusal::TextChanged { file: file(RUST) })
    );
}

// --- The definitions of one file, to find by name ---------------------------------------------------

/// The text of a file and its definitions, for a text of any length.
fn read(workspace: &Workspace, path: &str) -> Result<TextAndDefinitions, Refusal> {
    read_parsing_up_to(workspace, path, usize::MAX)
}

fn read_parsing_up_to(
    workspace: &Workspace,
    path: &str,
    longest_parsed: usize,
) -> Result<TextAndDefinitions, Refusal> {
    let request = TextAndDefinitionsRequest {
        file: file(path),
        longest_parsed,
    };
    text_and_definitions(workspace, &request)
}

/// The definitions of a file that parses.
fn definitions_read(workspace: &Workspace, path: &str) -> Vec<ListedDefinition> {
    read(workspace, path).unwrap().definitions.unwrap()
}

/// They are given as `now inside FixedClock, fn`.
fn listed(workspace: &Workspace, path: &str) -> Vec<String> {
    let as_a_line = |one: ListedDefinition| match one.inside {
        Some(around) => format!("{} inside {around}, {}", one.name, one.word),
        None => format!("{}, {}", one.name, one.word),
    };
    let definitions = definitions_read(workspace, path);
    definitions.into_iter().map(as_a_line).collect()
}

fn listed_of(path: &str, text: &str) -> Vec<String> {
    listed(&workspace_with(path, text).0, path)
}

#[test]
fn the_list_has_the_definitions_in_the_order_of_the_file() {
    let (workspace, _disk) = workspace_with(A_PATH, VERSION_A);

    let expected = [
        "FixedClock, struct",
        "FixedClock, impl",
        "at inside FixedClock, fn",
        "Clock for FixedClock, impl",
        "now inside FixedClock, fn",
    ];
    assert_eq!(listed(&workspace, A_PATH), expected);
    let now = definitions_read(&workspace, A_PATH).remove(4);
    let around_now = around(&workspace, A_PATH, "self.time").unwrap().unwrap();
    assert_eq!(now.node, around_now.node);
}

/// Those that go when it is deleted: a comment and an attribute above it are on them.
#[test]
fn the_lines_of_a_listed_definition_are_those_of_its_block() {
    let (workspace, disk) = workspace_with(A_PATH, VERSION_A);
    let now = definitions_read(&workspace, A_PATH).remove(4);
    assert_eq!(now.lines, (35, 37));

    disk.write(
        RUST,
        "use a::b;\n\n/// Says it.\n#[inline]\nfn a() {\n    b();\n}\n",
    );
    let a = definitions_read(&workspace, RUST).remove(0);
    assert_eq!(a.lines, (3, 7));
}

#[test]
fn one_read_gives_the_text_and_the_definitions() {
    let (workspace, disk) = workspace_with(A_PATH, VERSION_A);

    let read = read(&workspace, A_PATH).unwrap();

    assert_eq!(read.text, VERSION_A);
    assert_eq!(read.version, Text::new(VERSION_A).version());
    assert_eq!(read.definitions.unwrap().len(), 5);
    assert_eq!(disk.reads_of(A_PATH), 1);
}

#[test]
fn a_text_that_is_too_long_is_not_parsed() {
    let (workspace, disk, parses) = Workspace::in_memory_counting_parses();
    disk.write(RUST, "fn a() {}\n");

    let too_long = read_parsing_up_to(&workspace, RUST, 9).unwrap();
    assert_eq!(too_long.text, "fn a() {}\n");
    assert_eq!(too_long.definitions, Some(Vec::new()));
    assert_eq!(parses.so_far(), 0);

    let just_fits = read_parsing_up_to(&workspace, RUST, 10).unwrap();
    assert_eq!(just_fits.definitions.unwrap().len(), 1);
}

#[test]
fn one_that_shares_its_line_is_left_out() {
    assert_eq!(listed_of(RUST, "mod a { fn b() {} }\n"), ["a, mod"]);
}

#[test]
fn the_name_around_a_method() {
    let text = "impl<T: Copy> Iterator for List<T> where T: Eq {\n    fn next() {}\n}\n\
                impl<T> crate::Tree<T> {\n    fn len() {}\n}\n\
                impl A /* why */ {\n    fn a() {}\n}\n\
                impl X for <B as Y>::Z {\n    fn z() {}\n}\n\
                fn free() {\n    fn within() {}\n}\n\
                mod tests {\n    mod deep {\n        fn works() {}\n    }\n}\n";
    let expected = [
        "Iterator for List<T>, impl",
        "next inside List, fn",
        "crate::Tree<T>, impl",
        "len inside crate::Tree, fn",
        "A /* why */, impl",
        "a inside A, fn",
        "X for <B as Y>::Z, impl",
        "z inside <B as Y>::Z, fn",
        "free, fn",
        "within inside free, fn",
        "tests, mod",
        "deep inside tests, mod",
        "works inside deep, fn",
    ];
    assert_eq!(listed_of(RUST, text), expected);

    let sections = "# T\n\n## B\n\nb\n";
    assert_eq!(listed_of("a.md", sections), ["T, section", "B, section"]);
    let tables = "[a]\nb = 1\n\n[a.c]\nd = 1\n";
    assert_eq!(listed_of("a.toml", tables), ["[a], table", "[a.c], table"]);
}

#[test]
fn a_held_file_is_listed_as_it_was_typed() {
    let (workspace, disk) = workspace_with(RUST, "fn a() {}\n");
    type_over(&workspace, RUST, "fn a", "fn b");
    let reads = disk.reads_of(RUST);

    assert_eq!(listed(&workspace, RUST), ["b, fn"]);
    assert_eq!(read(&workspace, RUST).unwrap().text, "fn b() {}\n");
    assert_eq!(disk.reads_of(RUST), reads);

    type_over(&workspace, RUST, "()", "((");
    let broken = read(&workspace, RUST).unwrap();
    assert_eq!(broken.definitions, None);
    assert_eq!(broken.text, "fn b(( {}\n");
}

#[test]
fn a_file_with_no_text_and_one_that_does_not_parse() {
    let (workspace, disk) = workspace_with(RUST, "fn a( {}\n");
    disk.write_bytes("src/picture.rs", &[0xff, 0xfe]);

    let broken = read(&workspace, RUST).unwrap();
    assert_eq!(broken.definitions, None);
    assert_eq!(broken.text, "fn a( {}\n");
    let picture = read(&workspace, "src/picture.rs");
    assert!(matches!(picture, Err(Refusal::NotUtf8 { .. })));
    let gone = read(&workspace, "src/gone.rs");
    assert!(matches!(gone, Err(Refusal::NoSuchFile { .. })));
}

#[test]
fn a_language_without_definitions_is_read_and_not_parsed() {
    let (workspace, disk, parses) = Workspace::in_memory_counting_parses();
    disk.write("a.json", "{\"a\": 1}\n");

    let read = read(&workspace, "a.json").unwrap();

    assert_eq!(read.text, "{\"a\": 1}\n");
    assert_eq!(read.definitions, Some(Vec::new()));
    assert_eq!(parses.so_far(), 0);
}

/// Where the file had been opened, the second listing would not read it.
#[test]
fn it_stays_closed() {
    let (workspace, disk) = workspace_with(RUST, "fn a() {}\n");

    listed(&workspace, RUST);
    let after_one = disk.reads_of(RUST);
    listed(&workspace, RUST);

    assert_eq!(disk.reads_of(RUST), 2 * after_one);
}

#[test]
fn what_changes_a_mark() {
    let (workspace, disk) = workspace_with(RUST, "fn a() {}\n");
    let mark = || file_mark(&workspace, &file(RUST)).unwrap();
    let at_first = mark();
    assert!(at_first.is_some());
    assert_eq!(mark(), at_first);

    disk.write(RUST, "fn b() {}\n");
    let written = mark();
    assert_ne!(written, at_first);
    assert_eq!(disk.reads_of(RUST), 0);

    type_over(&workspace, RUST, "fn b", "fn c");
    let typed = mark();
    assert_ne!(typed, written);
    let save = SaveFileRequest {
        file: None,
        author: Author::Person,
    };
    save_file(&workspace, &save).unwrap();
    assert_eq!(mark(), typed);

    disk.delete("src/other.rs");
    assert_eq!(file_mark(&workspace, &file("src/other.rs")), Ok(None));
}
