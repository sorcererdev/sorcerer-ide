//! Where a cursor or a selection in a block is: the file, the lines and the definition that a task is given at.

mod support;

use std::ops::Range;

use sorcerer_ide::documents::queries::place_in_block::{
    PlaceInBlockRequest, PlaceInFile, place_in_block,
};
use sorcerer_ide::documents::{BlockNow, DocumentName, DocumentsRefusal};
use sorcerer_ide::kernel::hex_start::HexStart;
use sorcerer_ide::workspace::Refusal;
use support::document_core::{Core, file};
use support::{A_PATH, VERSION_A};

/// The place of `range` in the text of `block`, as it was shown.
fn place(
    core: &Core,
    block: &BlockNow,
    range: Range<usize>,
) -> Result<PlaceInFile, DocumentsRefusal> {
    let request = PlaceInBlockRequest {
        document: DocumentName::main(),
        block: block.number,
        version: HexStart::parse(&block.version.to_string()).unwrap(),
        last_change: block.last_change,
        finding: block.finding,
        range,
    };
    place_in_block(&core.documents, &request)
}

/// The bytes of the lines from `first` to `last` of `text`, counted from 1, with the last line end.
fn bytes_of(text: &str, (first, last): (usize, usize)) -> Range<usize> {
    let up_to = |line: usize| text.split_inclusive('\n').take(line).map(str::len).sum();
    up_to(first - 1)..up_to(last)
}

/// The lines of the place, and the word and name of its definition.
fn in_short(place: &PlaceInFile) -> ((usize, usize), String) {
    let definition = place.definition.as_ref();
    let named = |of: &sorcerer_ide::workspace::Definition| format!("{} {}", of.word, of.name);
    (place.lines, definition.map(named).unwrap_or_default())
}

/// The core with a block of all of version A, and that block.
fn whole_file() -> (Core, BlockNow) {
    let core = Core::over(A_PATH, VERSION_A);
    let block = core.add(A_PATH, "file");
    let block = core.block(block);
    (core, block)
}

#[test]
fn the_place_of_a_selection() {
    let (core, block) = whole_file();
    let selected = |first, last| {
        let range = bytes_of(VERSION_A, (first, last));
        let place = place(&core, &block, range).unwrap();
        assert_eq!(place.file, file(A_PATH));
        in_short(&place)
    };

    assert_eq!(selected(36, 37), ((36, 37), "fn now".to_string()));
    let around_at = ((30, 32), "impl FixedClock".to_string());
    assert_eq!(selected(30, 32), around_at);
    assert_eq!(selected(31, 35), ((31, 35), String::new()));
}

#[test]
fn the_place_of_a_part_of_a_line_is_its_line() {
    let core = Core::with_at_and_now();
    let now = core.block(2);
    let time = now.text.find("time").unwrap();
    let on_its_line = place(&core, &now, time..time + 4).unwrap();
    assert_eq!(in_short(&on_its_line), ((36, 36), "fn now".to_string()));
}

#[test]
fn the_place_of_the_cursor_is_its_definition() {
    let core = Core::with_at_and_now();
    let place = place(&core, &core.block(2), 44..44).unwrap();
    assert_eq!(in_short(&place), ((35, 37), "fn now".to_string()));
}

#[test]
fn the_cursor_in_no_definition_is_on_its_line() {
    let (core, block) = whole_file();
    let above = place(&core, &block, 0..0).unwrap();
    assert_eq!(in_short(&above), ((1, 1), String::new()));
}

/// Another author has put a line above, and one edit in the file above the selection: the bytes asked for are still those
/// of the text that was shown.
#[test]
fn a_selection_is_found_where_its_bytes_are_now() {
    for in_a_whole_file in [true, false] {
        let core = Core::over(A_PATH, VERSION_A);
        let first_line = if in_a_whole_file {
            "file"
        } else {
            "fn now(&self) -> SystemTime {"
        };
        let block = core.add(A_PATH, first_line);
        let shown = core.block(block);
        let start = shown.text.find("self.time").unwrap();
        core.agent_types(A_PATH, 0..0, "// one\n// two\n");

        let place = place(&core, &shown, start..start + "self.time".len()).unwrap();
        assert_eq!(in_short(&place), ((38, 38), "fn now".to_string()));
    }
}

#[test]
fn typed_edits_that_wait_for_their_parse_are_seen() {
    let core = Core::with_at_and_now();
    let line_36 = core.block(2).text.find("self.time").unwrap();
    core.type_in(2, line_36..line_36, "self.log();\n        ");
    let now = core.block(2);
    let place = place(&core, &now, 0..now.text.len()).unwrap();
    assert_eq!(in_short(&place), ((35, 38), "fn now".to_string()));
}

#[test]
fn a_file_that_does_not_parse_has_only_lines() {
    let core = Core::with_at_and_now();
    let at = core.block(2).text.find("self").unwrap();
    core.type_in(2, at..at, "(");
    let now = core.block(2);
    let place = place(&core, &now, 44..44).unwrap();
    assert_eq!(in_short(&place), ((36, 36), String::new()));
}

#[test]
fn a_place_that_is_not_there_is_refused() {
    let core = Core::with_at_and_now();
    let shown = core.block(2);
    let length = shown.text.len();
    assert_eq!(
        place(&core, &shown, 0..length + 1),
        Err(DocumentsRefusal::OutsideTheBlock {
            block: shown.number
        })
    );
    let at = VERSION_A.find("self.time").unwrap();
    core.agent_types(A_PATH, at..at + 9, "todo!()");
    let start = shown.text.find("time").unwrap();
    let changed = Refusal::TextChanged { file: file(A_PATH) };
    let refused = place(&core, &shown, start..start + 4);
    assert_eq!(refused, Err(changed.into()));

    let (core, whole) = whole_file();
    let past_the_end = VERSION_A.len()..VERSION_A.len() + 1;
    let no_such_range = Refusal::NoSuchRange { file: file(A_PATH) };
    let refused = place(&core, &whole, past_the_end);
    assert_eq!(refused, Err(no_such_range.into()));
}
