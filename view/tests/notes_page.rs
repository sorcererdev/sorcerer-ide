//! The page that the notes show while there is no block in them, and the keys that begin the first one.

mod support;

use sorcerer_ide::protocol::messages::{Answer, Request};
use sorcerer_ide_view::buffers::Buffer;
use sorcerer_ide_view::color::colors::NoColors;
use sorcerer_ide_view::input::Input;
use sorcerer_ide_view::keys::built_in::default_mapping;
use sorcerer_ide_view::keys::mapping::Mapping;
use sorcerer_ide_view::keys::mapping_at_start::mapping_at_start;
use sorcerer_ide_view::link::core_link::CoreLink;
use sorcerer_ide_view::start_page::{StartPage, StartPart};
use sorcerer_ide_view::view::View;
use support::by_hand::{answered, refused};
use support::two_buffers::{FIRST_NOTE, TwoBuffers};
use support::{document, press};

/// The page beside the code.
const PICTURE: [&str; 9] = [
    "notes: think here,",
    "and give work to agents",
    "",
    "i         write a note",
    "space q   ask a question",
    "space t   give a task",
    "space a   put code here",
    "ctrl-h    to the code",
    "space ?   all keys",
];

/// The code and the notes side by side, with the keys in the notes, which have no block.
fn on_the_empty_notes() -> TwoBuffers {
    let mut two = TwoBuffers::over_version_a();
    two.buffers.take(Input::Width { columns: 121 });
    two.press("space v ctrl-l");
    two
}

fn page_of(two: &TwoBuffers, buffer: Buffer) -> Option<StartPage> {
    two.buffers.frame_of(buffer).start_page
}

fn texts(page: &StartPage) -> Vec<String> {
    let lines = page.lines.iter();
    lines
        .map(|line| line.iter().map(|run| run.text.as_str()).collect())
        .collect()
}

#[test]
fn notes_with_no_block_say_what_they_are_for() {
    let two = on_the_empty_notes();

    let page = page_of(&two, Buffer::Notes).expect("the page is shown");

    assert_eq!(texts(&page), PICTURE);
    assert!(page.width <= 40, "{}", page.width);
    assert_eq!(two.buffers.frame().cursor, None);
    assert_eq!(two.core.disk.read(FIRST_NOTE), None);
}

/// With one pane `ctrl-h` leads nowhere.
#[test]
fn alone_the_page_names_the_key_that_goes_over() {
    let mut two = TwoBuffers::over_version_a();
    two.press("space p");

    let page = page_of(&two, Buffer::Notes).expect("the page is shown");

    assert!(texts(&page).contains(&"space p   to the code".to_string()));
}

/// Notes that are there are on their way then.
#[test]
fn there_is_no_page_before_the_notes_have_come() {
    let mut notes = View::opening_the_notes(Box::new(NoColors), default_mapping());
    notes.take(Input::Resize { rows: 20 });
    notes.take(document(vec![]));
    assert!(notes.next_request().is_some());

    assert_eq!(notes.frame().start_page, None);
}

#[test]
fn the_pane_without_the_keys_has_a_faint_purpose() {
    let mut two = on_the_empty_notes();
    let first = |two: &TwoBuffers| page_of(two, Buffer::Notes).unwrap().lines[0][0].is;
    assert_eq!(first(&two), StartPart::Purpose);

    two.press("ctrl-h");

    assert_eq!(first(&two), StartPart::PurposeAside);
}

#[test]
fn what_is_typed_at_once_on_the_page_is_in_the_first_note() {
    for begins in ["i", "a", "o"] {
        let mut two = on_the_empty_notes();

        two.press_at_once(&format!("{begins} h e l l o"));
        two.settle();

        assert_eq!(two.listed_in_the_notes(), ["0 note: hello"], "{begins}");
        assert_eq!(page_of(&two, Buffer::Notes), None);
    }
}

#[test]
fn the_page_comes_back_when_the_first_note_is_undone() {
    let mut two = on_the_empty_notes();
    two.press("i h i escape");

    two.press("u u");
    two.take_what_has_come();

    assert!(page_of(&two, Buffer::Notes).is_some());
    assert!(two.core.disk.read(FIRST_NOTE).is_some());
}

#[test]
fn with_a_note_there_the_keys_do_what_they_did() {
    let mut two = on_the_empty_notes();
    two.press("i o n e escape");

    two.press("o t w o escape a ! escape");

    assert_eq!(two.listed_in_the_notes(), ["0 note: one\ntwo!"]);
}

#[test]
fn what_is_asked_in_the_code_takes_the_page_away() {
    let mut two = on_the_empty_notes();
    two.press("ctrl-h space q w h y enter");

    two.take_until(Buffer::Notes, |view| !view.blocks().is_empty());

    assert_eq!(two.listed_in_the_notes(), ["0 question at_work: why"]);
    assert_eq!(page_of(&two, Buffer::Notes), None);
}

/// The view of the notes by hand, which has asked the core to open them.
fn that_asked_for_the_notes(mapping: Mapping) -> View {
    let mut notes = View::opening_the_notes(Box::new(NoColors), mapping);
    notes.take(Input::Resize { rows: 20 });
    notes.take(document(vec![]));
    assert_eq!(notes.next_request(), Some(Request::OpenNoteBlocks));
    notes
}

/// There can be notes that the core could not open, so nothing says that there are none.
#[test]
fn refused_notes_show_no_page_and_begin_no_note() {
    let mut notes = that_asked_for_the_notes(default_mapping());

    notes.take(refused("not_utf8"));

    assert_eq!(notes.frame().start_page, None);
    assert_eq!(notes.status(), "no.");
    press(&mut notes, "i");
    assert_eq!(notes.next_request(), None);
}

/// Both clicks come before the core has made the note.
#[test]
fn a_click_away_and_back_loses_nothing_of_what_was_typed() {
    let mut two = on_the_empty_notes();
    two.press_at_once("i h e");
    let to_make = two.buffers.next_request(Buffer::Notes).unwrap();
    two.link(Buffer::Notes).ask(&to_make).unwrap();

    two.buffers.go_by_a_click(Buffer::Code);
    two.buffers.go_by_a_click(Buffer::Notes);
    two.settle();

    assert_eq!(two.listed_in_the_notes(), ["0 note: he"]);
}

/// `space f` goes over too, and then does more than that.
#[test]
fn an_action_without_a_key_of_its_own_is_named_as_it_is_typed() {
    let own = "name = \"test\"\nparent = \"vim\"\n[[layer]]\nkeys.\"space p\" = false\n";
    let (mapping, _) = mapping_at_start(Some(own));
    let mut notes = that_asked_for_the_notes(mapping);
    notes.take(answered(Answer::NoteBlocksOpen));
    assert!(notes.next_request().is_some());
    notes.take(document(vec![]));

    let page = notes.frame().start_page.expect("the page is shown");

    let lines = texts(&page);
    assert!(
        lines.contains(&":other_buffer   to the code".to_string()),
        "{lines:?}"
    );
}
