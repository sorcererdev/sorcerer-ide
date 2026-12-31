//! The lines of the notes that are for an agent: marked by a key, given by a key, and answered while the person types on.

mod support;

use sorcerer_ide::protocol::messages::{Answer, Request, WireBlock};
use sorcerer_ide::workspace::SessionNumber;
use sorcerer_ide_view::buffers::Buffer;
use sorcerer_ide_view::color::colors::NoColors;
use sorcerer_ide_view::frame::Row;
use sorcerer_ide_view::keys::built_in::default_mapping;
use sorcerer_ide_view::sorcerer_ide;
use sorcerer_ide_view::view::View;
use support::by_hand::{answered, refused_by_an_older_core};
use support::two_buffers::{NOTES, TwoBuffers};
use support::{A_PATH, TestCore, block, document, head, press};

/// The two buffers with `text` as the notes, which are shown, and the cursor on their first line.
fn on_the_notes(text: &str) -> TwoBuffers {
    let core = TestCore::with_version_a();
    core.disk.write(NOTES, text);
    let mut two = TwoBuffers::over(core);
    two.press("space p");
    two
}

fn programs_started(two: &TwoBuffers) -> usize {
    two.core.task_agents.programs.started().len()
}

/// Whether the text of the notes has `text`, as `take_until` asks it.
fn has(text: &str) -> impl Fn(&View) -> bool + '_ {
    move |view| view.blocks()[0].text.contains(text)
}

fn status(two: &TwoBuffers) -> String {
    two.buffers.view().status().into_owned()
}

/// The text of the line with the cursor in the notes.
fn line_with_the_cursor(two: &TwoBuffers) -> String {
    let text = two.text_of_the_notes();
    let byte = head(two.view(Buffer::Notes));
    let start = text[..byte].rfind('\n').map_or(0, |end| end + 1);
    text[start..].lines().next().unwrap_or("").to_string()
}

/// The text of each row of code in the window. Their numbers may be others once lines came above them.
fn rows_shown(two: &TwoBuffers) -> Vec<String> {
    let text_of = |row: &Row| match row {
        Row::Line { runs, .. } => runs.iter().map(|run| run.text.as_str()).collect(),
        Row::Gap | Row::Header { .. } => String::new(),
    };
    two.buffers.frame().rows.iter().map(text_of).collect()
}

#[test]
fn space_t_on_a_blank_line_marks_it_and_types() {
    let mut two = on_the_notes("a wish\n   \nmore\n");

    two.press("j space t g o escape");

    assert_eq!(two.text_of_the_notes(), "a wish\n- [ ] go\nmore\n");
    assert_eq!(two.mode(), Some("normal"));
}

#[test]
fn in_notes_with_nothing_in_them_the_first_line_is_marked() {
    let mut two = TwoBuffers::over_version_a();

    two.press("space p space q w h y escape");

    assert_eq!(two.text_of_the_notes(), "- [?] why");
}

#[test]
fn space_q_on_a_written_line_opens_one_below() {
    let mut two = on_the_notes("- [ ] a task\n  more of it\n\nend\n");

    two.press("space q w h y escape");

    assert_eq!(
        two.text_of_the_notes(),
        "- [ ] a task\n  more of it\n- [?] why\n\nend\n"
    );
}

/// The mark and what was typed behind it are one change.
#[test]
fn one_undo_takes_a_marked_line_back() {
    let mut two = on_the_notes("a wish\n");
    two.press("space t g o escape");
    assert_eq!(two.text_of_the_notes(), "a wish\n- [ ] go\n");

    two.press("u");

    assert_eq!(two.text_of_the_notes(), "a wish\n");
}

#[test]
fn enter_on_a_note_gives_nothing_and_says_why() {
    let mut two = on_the_notes("why is it so?\n");

    two.press("enter");

    assert_eq!(
        status(&two),
        "a note is only for you: space q asks, space t makes a task"
    );
    assert_eq!(programs_started(&two), 0);
    assert_eq!(two.text_of_the_notes(), "why is it so?\n");
}

#[test]
fn enter_on_a_question_gives_it_and_the_answer_comes_below() {
    let mut two = on_the_notes("- [?] who reads it?\nmore\n");

    two.press("enter");
    two.take_until(Buffer::Notes, has("- [?~1] who reads it?"));
    assert_eq!(programs_started(&two), 1);
    let told = two.core.task_agents.told(0);
    assert!(told.ends_with("The question:\nwho reads it?\n"), "{told}");

    two.core.task_agents.connects(0);
    two.core.task_agents.is_done(0, "Nobody does.");
    two.take_until(Buffer::Notes, has("Nobody"));

    assert_eq!(
        two.text_of_the_notes(),
        "- [?x1] who reads it?\n  Nobody does.\nmore\n"
    );
}

#[test]
fn a_line_at_work_is_not_given_twice() {
    let mut two = on_the_notes("- [?] who reads it?\n");
    two.press("enter");
    two.take_until(Buffer::Notes, |view| {
        has("[?~1]")(view) && view.frame().status.contains("1 task working")
    });

    two.press("enter");

    assert_eq!(status(&two), "the agent is at work on this line");
    assert_eq!(programs_started(&two), 1);
}

/// The person types on, also at the end of the very line below which the answer comes.
#[test]
fn an_answer_that_comes_leaves_the_cursor_and_what_is_typed() {
    let mut two = on_the_notes("- [?] who reads it?\n  and when\n");
    two.press("enter");
    two.take_until(Buffer::Notes, has("[?~1]"));
    two.core.task_agents.connects(0);
    two.press("j A space o n");

    two.core.task_agents.is_done(0, "Nobody.");
    two.take_until(Buffer::Notes, has("Nobody."));
    assert_eq!(line_with_the_cursor(&two), "  and when on");
    assert_eq!(two.mode(), Some("insert"));
    two.press("e escape");

    assert_eq!(
        two.text_of_the_notes(),
        "- [?x1] who reads it?\n  and when one\n  Nobody.\n"
    );
}

/// Letters that were pressed and not sent yet when the answer came are all there.
#[test]
fn letters_on_their_way_when_the_answer_comes_are_kept() {
    let mut two = on_the_notes("- [?] who reads it?\nnotes\n");
    two.press("enter");
    two.take_until(Buffer::Notes, has("[?~1]"));
    two.core.task_agents.connects(0);
    two.press("j A");

    two.press_at_once("a b c");
    two.core.task_agents.is_done(0, "Nobody.");
    two.press_at_once("d e");
    two.settle();
    two.take_until(Buffer::Notes, has("Nobody."));

    assert_eq!(
        two.text_of_the_notes(),
        "- [?x1] who reads it?\n  Nobody.\nnotesabcde\n"
    );
}

#[test]
fn an_answer_above_the_window_leaves_the_same_rows_shown() {
    let lines: String = (1..=60).map(|line| format!("line {line}\n")).collect();
    let mut two = on_the_notes(&format!("- [?] who?\n{lines}"));
    two.press("enter");
    two.take_until(Buffer::Notes, has("[?~1]"));
    two.core.task_agents.connects(0);
    two.press("4 0 G");
    let before = rows_shown(&two);

    two.core.task_agents.is_done(0, "One.\nTwo.\nThree.");
    two.take_until(Buffer::Notes, has("Three."));

    assert_eq!(rows_shown(&two), before);
}

/// Another run of the core gave the number: its agent is gone, and the line can be given again.
#[test]
fn a_line_that_was_given_in_an_earlier_run_is_given_again() {
    let mut two = on_the_notes("- [?~7] who reads it?\n");

    two.press("enter");
    two.take_until(Buffer::Notes, has("[?~1]"));

    assert_eq!(programs_started(&two), 1);
}

#[test]
fn enter_on_an_answered_question_says_where_the_answer_is() {
    let mut two = on_the_notes("- [?x1] who?\n  Nobody.\n");
    two.press("enter");
    assert_eq!(status(&two), "it is answered: the answer is below it");
    assert_eq!(programs_started(&two), 0);
}

const TASK: &str = "- [ ] name it at_time\n";
const FN_AT: &str = "pub fn at(time: SystemTime) -> Self {";
const FN_AT_TIME: &str =
    "pub fn at_time(time: SystemTime) -> Self {\n        FixedClock { time }\n    }";

/// The notes with a task that is done, whose agent changed version A.
fn with_a_task_that_is_done() -> TwoBuffers {
    let mut two = on_the_notes(TASK);
    two.press("enter");
    two.take_until(Buffer::Notes, has("[~1]"));
    // The first session of the core, whose changes `agent_replaces` makes.
    assert_eq!(two.core.task_agents.connects(0), SessionNumber::FIRST);
    two.core.agent_replaces(A_PATH, FN_AT, FN_AT_TIME);
    two.core.task_agents.is_done(0, "It has another name.");
    two.take_until(Buffer::Notes, has("another name"));
    two
}

#[test]
fn enter_on_a_done_task_shows_its_code() {
    let mut two = with_a_task_that_is_done();
    assert_eq!(
        two.text_of_the_notes(),
        "- [x1] name it at_time\n  It has another name.\n"
    );

    two.press("enter");
    two.take_what_has_come();

    assert_eq!(two.buffers.shown(), Buffer::Code);
    let code = two.view(Buffer::Code);
    let at = head(code);
    assert!(
        code.blocks()[0].text[at..].starts_with("pub fn at_time"),
        "{at}"
    );
}

#[test]
fn enter_on_a_done_task_of_an_earlier_run_stays_and_says_so() {
    let mut two = on_the_notes("- [x1] name it at_time\n");

    two.press("enter");

    assert_eq!(two.buffers.shown(), Buffer::Notes);
    assert_eq!(
        status(&two),
        "what its agent changed is not known any more: space r has all that is to review"
    );
}

/// What the agent wrote into the notes is to review too, and is no code to go to.
#[test]
fn a_done_task_that_changed_no_code_says_so() {
    let mut two = on_the_notes(TASK);
    two.press("enter");
    two.take_until(Buffer::Notes, has("[~1]"));
    two.core.task_agents.connects(0);
    two.core.task_agents.is_done(0, "It had that name.");
    two.take_until(Buffer::Notes, has("that name"));

    two.press("enter");

    assert_eq!(two.buffers.shown(), Buffer::Code);
    assert_eq!(status(&two), "task 1 has left nothing to review");
}

/// The answer is a row of the panel. The notes are no block of the code, so its `enter` goes over to them.
#[test]
fn enter_in_the_panel_on_an_answer_goes_to_it_in_the_notes() {
    let mut two = on_the_notes("a plan\n\n- [?] who?\nend\n");
    two.press("j j enter");
    two.take_until(Buffer::Notes, has("[?~1]"));
    two.core.task_agents.connects(0);
    two.core.task_agents.is_done(0, "Nobody.");
    two.take_until(Buffer::Notes, has("Nobody."));
    two.press("g g space p space r j");

    two.press("enter");

    assert_eq!(two.buffers.shown(), Buffer::Notes);
    assert_eq!(line_with_the_cursor(&two), "  Nobody.");
    let code = two.view(Buffer::Code);
    assert_eq!(code.context("panel"), Some("closed"));
    assert_eq!(code.blocks().len(), 1);
}

// --- What was begun in the code ---

/// The code with the cursor on line 35, in `now`, and `text` as the notes, which were not shown yet.
fn in_now_with_notes(text: &str) -> TwoBuffers {
    let core = TestCore::with_version_a();
    core.disk.write(NOTES, text);
    let mut two = TwoBuffers::over(core);
    two.press("3 5 G");
    two
}

fn code_says(end: &str) -> impl Fn(&View) -> bool + '_ {
    move |view| view.frame().status.ends_with(end)
}

#[test]
fn space_q_in_the_code_asks_and_the_answer_stands_in_the_notes() {
    let mut two = in_now_with_notes("a wish\n");
    two.press("space q w h y");
    let frame = two.buffers.frame();
    assert_eq!(frame.choices.unwrap().label, "question: ");
    assert_eq!(frame.prompt.as_deref(), Some("why"));
    two.press("enter");
    two.take_until(Buffer::Code, code_says("1 task working"));
    let told = two.core.task_agents.told(0);
    assert!(told.contains("- lines: 35-37"), "{told}");
    assert!(told.ends_with("The question:\nwhy\n"), "{told}");

    two.core.task_agents.connects(0);
    two.core.task_agents.is_done(0, "It is so.");
    two.take_until(Buffer::Code, code_says("task 1 answered: space p"));
    // It stays there while the person goes on in the code.
    two.press("j k i escape");
    assert!(code_says("task 1 answered: space p")(
        two.view(Buffer::Code)
    ));

    two.press("space p");
    assert_eq!(
        two.text_of_the_notes(),
        "a wish\n- [?x1] why  @ src/platform/adapters/fixed_clock.rs:35\n  It is so.\n"
    );
    two.press("space p");
    assert!(code_says("main  1 block")(two.view(Buffer::Code)));
}

/// The cursor of new notes is at their first byte, where the line would else begin.
#[test]
fn the_first_words_in_empty_notes_stay_out_of_the_line_of_the_code() {
    let mut two = in_now_with_notes("");
    two.press("space q w h y enter space p");
    two.take_until(Buffer::Notes, has("why"));
    two.press("i h e l l o escape");
    two.core.task_agents.connects(0);
    two.core.task_agents.is_done(0, "It is so.");
    two.take_until(Buffer::Notes, has("It is so."));
    assert_eq!(
        two.text_of_the_notes(),
        "hello\n- [?x1] why  @ src/platform/adapters/fixed_clock.rs:35\n  It is so.\n"
    );
}

#[test]
fn enter_on_a_question_of_the_code_goes_to_its_place() {
    let mut two = in_now_with_notes("");
    two.press("space q w h y enter");
    two.core.task_agents.connects(0);
    two.core.task_agents.is_done(0, "It is so.");
    two.take_until(Buffer::Code, code_says("space p"));

    two.press("g g space p j enter");

    assert_eq!(two.buffers.shown(), Buffer::Code);
    let code = two.view(Buffer::Code);
    assert!(code.blocks()[0].text[head(code)..].starts_with("fn now(&self)"));
}

#[test]
fn enter_on_a_done_task_of_the_code_goes_to_what_it_changed() {
    let mut two = in_now_with_notes("");
    two.press("space t n a m e space i t enter");
    assert_eq!(
        two.core.task_agents.connects(0),
        SessionNumber::FIRST,
        "the changes below are of its session"
    );
    two.core.agent_replaces(A_PATH, FN_AT, FN_AT_TIME);
    two.core.task_agents.is_done(0, "It has another name.");
    two.press("space p");
    two.take_until(Buffer::Notes, has("another name"));

    two.press("j enter");
    two.take_what_has_come();

    let code = two.view(Buffer::Code);
    assert!(code.blocks()[0].text[head(code)..].starts_with("pub fn at_time"));
}

/// The start page with empty notes, where `keys` give an instruction. The agent of that has connected.
fn given_on_the_start_page(keys: &str) -> TwoBuffers {
    let mut two = in_now_with_notes("");
    two.press("space X");
    two.press(keys);
    assert_eq!(two.core.task_agents.connects(0), SessionNumber::FIRST);
    two
}

/// Its line in the notes has no place, and `enter` goes to what the agent showed for it.
#[test]
fn enter_on_a_done_task_of_the_start_page_goes_to_what_its_agent_brought() {
    let mut two = given_on_the_start_page("space t s h o w space i t enter");
    // The core knows the session of a task from what its program says: without it the block would be of no task.
    two.core.task_agents.calls(0, "add_blocks");
    let brought = two.core.agent_brings(A_PATH, FN_AT, "makes a clock");
    two.core.task_agents.is_done(0, "There it is.");
    two.press("space p");
    two.take_until(Buffer::Notes, has("There it is."));
    assert_eq!(
        two.text_of_the_notes(),
        "\n- [x1] show it\n  There it is.\n"
    );

    two.press("j enter");
    two.take_what_has_come();

    assert_eq!(two.buffers.shown(), Buffer::Code);
    let code = two.view(Buffer::Code);
    assert_eq!(code.selections()[0].head().block, brought.0);
    assert_eq!(code.frame().status, "task 1 brought 1 block");
}

#[test]
fn enter_on_a_done_task_of_the_start_page_that_left_nothing_says_so() {
    let mut two = given_on_the_start_page("space t g o enter");
    two.core.task_agents.is_done(0, "There is none.");
    two.press("space p");
    two.take_until(Buffer::Notes, has("There is none."));

    two.press("j enter");

    assert_eq!(two.buffers.shown(), Buffer::Code);
    assert_eq!(status(&two), "task 1 has left nothing to review");
}

/// It has no place in the code to go to, as one that was asked in the notes has none.
#[test]
fn enter_on_an_answered_question_of_the_start_page_says_where_the_answer_is() {
    let mut two = given_on_the_start_page("space q w h y enter");
    two.core.task_agents.is_done(0, "It is so.");
    two.press("space p");
    two.take_until(Buffer::Notes, has("It is so."));

    two.press("j enter");

    assert_eq!(two.buffers.shown(), Buffer::Notes);
    assert_eq!(status(&two), "it is answered: the answer is below it");
}

/// An earlier run gave the same number for something else.
#[test]
fn a_done_line_of_an_earlier_run_is_not_that_of_a_task_of_the_code() {
    let mut two = in_now_with_notes("- [x1] tidy up  @ src/a.rs:35\n");
    two.press("space q w h y enter space p g g enter");
    assert_eq!(two.buffers.shown(), Buffer::Notes);
    assert!(status(&two).starts_with("what its agent changed is not known"));
}

/// A person who never looked at the notes has none made, and the answer is with the task.
#[test]
fn with_no_notes_the_answer_is_in_the_panel() {
    let mut two = TwoBuffers::over_version_a();
    two.press("space q w h y enter");
    two.core.task_agents.connects(0);
    two.core.task_agents.is_done(0, "It is so.");
    two.take_until(Buffer::Code, code_says("task 1 answered: space r"));
    assert_eq!(two.core.disk.read(NOTES), None);

    two.press("space r q");
    assert!(code_says("main  1 block")(two.view(Buffer::Code)));
}

/// A core that serves since before the notes knows neither of their two requests.
#[test]
fn the_notes_on_an_older_core() {
    let says = "the core is older than this window and cannot do that: restart it";
    let mut notes = View::opening_the_notes(Box::new(NoColors), default_mapping());
    notes.take(document(vec![]));
    assert_eq!(notes.next_request(), Some(Request::OpenNotes));
    notes.take(refused_by_an_older_core("open_notes"));
    assert_eq!(notes.status(), says);
    assert_eq!(notes.next_request(), None);

    let mut notes = View::opening_the_notes(Box::new(NoColors), default_mapping());
    let in_the_notes = WireBlock {
        file: NOTES.to_string(),
        ..block(1, "- [?] why\n")
    };
    notes.take(document(vec![in_the_notes]));
    let _ = notes.next_request();
    let file = NOTES.to_string();
    notes.take(answered(Answer::NotesOpen { file }));
    press(&mut notes, "enter");
    let request = notes.next_request();
    assert!(
        matches!(request, Some(Request::GiveLine { .. })),
        "{request:?}"
    );
    notes.take(refused_by_an_older_core("give_line"));
    assert_eq!(notes.status(), says);
    assert_eq!(notes.blocks()[0].text, "- [?] why\n");
}
