//! The blocks of the notes: made by a key, given to an agent by a key, and answered while the person types on.

mod support;

use sorcerer_ide::protocol::messages::{Answer, Request, WireBlock, WireRole};
use sorcerer_ide::workspace::queries::file_text::file_text;
use sorcerer_ide::workspace::{FilePath, SessionNumber};
use sorcerer_ide_view::buffers::Buffer;
use sorcerer_ide_view::color::colors::NoColors;
use sorcerer_ide_view::frame::Row;
use sorcerer_ide_view::keys::built_in::default_mapping;
use sorcerer_ide_view::sorcerer_ide;
use sorcerer_ide_view::view::View;
use support::by_hand::{answered, refused_by_an_older_core};
use support::two_buffers::{FIRST_NOTE, NOTES, TwoBuffers, some_block_has};
use support::{A_PATH, Chance, TestCore, block, document, head, press};

/// The two buffers with blocks made of `old`, the notes of an older core. They are shown, with the cursor in the first one.
fn on_the_notes(old: &str) -> TwoBuffers {
    let core = TestCore::with_version_a();
    core.disk.write(NOTES, old);
    let mut two = TwoBuffers::over(core);
    two.press("space p");
    two
}

fn programs_started(two: &TwoBuffers) -> usize {
    two.core.task_agents.programs.started().len()
}

fn status(two: &TwoBuffers) -> String {
    two.buffers.view().status().into_owned()
}

/// The text of the block of the notes that the cursor is in, and the byte where it is.
fn place_in_the_notes(two: &TwoBuffers) -> (String, usize) {
    let notes = two.view(Buffer::Notes);
    let at = notes.selections()[0].head();
    let mut blocks = notes.blocks().iter();
    let block = blocks.find(|block| block.number == at.block).unwrap();
    (block.text.clone(), at.byte)
}

/// The text of each row in the window.
fn rows_shown(two: &TwoBuffers) -> Vec<String> {
    let text_of = |row: &Row| match row {
        Row::Line { runs, .. } => runs.iter().map(|run| run.text.as_str()).collect(),
        Row::Gap | Row::Header { .. } => String::new(),
    };
    two.buffers.frame().rows.iter().map(text_of).collect()
}

// --- Making a block and leaving it ---

#[test]
fn a_block_is_made_below_and_typed_in() {
    for (key, made) in [
        ("o", "0 note: go"),
        ("q", "1 question open: go"),
        ("t", "1 task open: go"),
    ] {
        let mut two = on_the_notes("a wish\n");

        two.press(&format!("space {key} g o escape"));

        assert_eq!(two.listed_in_the_notes(), ["0 note: a wish", made]);
        assert_eq!(two.mode(), Some("normal"));
    }
}

#[test]
fn in_empty_notes_the_empty_note_becomes_the_question() {
    let mut two = TwoBuffers::over_version_a();

    two.press("space p space q w h y escape");

    assert_eq!(two.listed_in_the_notes(), ["0 question open: why"]);
}

/// What is typed before the core has made the block is for that block.
#[test]
fn letters_pressed_at_once_go_into_the_new_block() {
    let mut two = on_the_notes("a wish\n");

    two.press_at_once("space t g o escape");
    two.settle();

    assert_eq!(
        two.listed_in_the_notes(),
        ["0 note: a wish", "1 task open: go"]
    );
}

#[test]
fn undo_takes_back_what_was_typed_and_then_the_block() {
    let mut two = on_the_notes("a wish\n");
    two.press("space t g o escape");

    two.press("u");
    assert_eq!(
        two.listed_in_the_notes(),
        ["0 note: a wish", "1 task open: "]
    );
    two.press("u");
    two.take_what_has_come();
    assert_eq!(two.listed_in_the_notes(), ["0 note: a wish"]);
}

#[test]
fn backspace_in_an_empty_block_takes_it_out_and_goes_to_the_end_of_the_one_above() {
    let mut two = on_the_notes("a wish\n- [ ] go\n");
    two.press("space o x backspace");
    assert_eq!(two.view(Buffer::Notes).blocks().len(), 3);

    two.press("backspace");

    assert_eq!(
        two.listed_in_the_notes(),
        ["0 note: a wish", "0 task open: go"]
    );
    two.press("!");
    assert_eq!(two.text_of_the_notes(), "a wish!\n");
}

#[test]
fn backspace_in_an_empty_first_block_goes_to_the_one_below() {
    let mut two = on_the_notes("x\n- [ ] go\n");
    two.press("x i backspace n");
    assert_eq!(two.listed_in_the_notes(), ["0 task open: ngo"]);
}

/// The last block stays, and a block of the code is never taken out like this.
#[test]
fn backspace_takes_no_other_block_out() {
    let mut two = TwoBuffers::over_version_a();
    two.press("space p i backspace a");
    assert_eq!(two.listed_in_the_notes(), ["0 note: a"]);

    two.press("escape space p g g d G i backspace");
    assert_eq!(two.view(Buffer::Code).blocks().len(), 1);
}

#[test]
fn with_every_block_taken_out_the_keys_still_make_one() {
    let mut two = on_the_notes("a wish\n");
    two.press("space x");
    assert!(two.view(Buffer::Notes).blocks().is_empty());

    two.press("space t g o escape");

    assert_eq!(two.listed_in_the_notes(), ["0 task open: go"]);
}

/// None of these copies, and none types a digit.
const KEYS_BY_CHANCE: [&str; 25] = [
    "j",
    "j",
    "k",
    "i",
    "a",
    "o",
    "escape",
    "escape",
    "backspace",
    "backspace",
    "x",
    "d d",
    "d j",
    "u",
    "ctrl-r",
    "space o",
    "space q",
    "space x",
    "tab",
    "tab",
    "alt-j",
    "alt-k",
    "alt-h",
    "alt-l",
    "alt-l",
];

/// The text of block 1 is made of ones, that of block 2 of twos, and that of block 3 of threes. No key types one of these.
#[test]
fn no_keys_bring_the_text_of_one_block_into_another() {
    for seed in 0..40 {
        let mut chance = Chance(seed);
        let mut two = on_the_notes("11 1\n11\n- [ ] 22 2\n  22\n- [?] 33 3\n  33\n");
        for _ in 0..30 {
            let keys = KEYS_BY_CHANCE[chance.below(KEYS_BY_CHANCE.len())];
            if chance.is_one_in(3) {
                two.press_at_once(keys);
            } else {
                two.press(keys);
            }
        }
        two.settle();
        two.take_what_has_come();

        for block in two.view(Buffer::Notes).blocks() {
            assert_has_its_own_text(&two, block, seed);
        }
    }
}

fn assert_has_its_own_text(two: &TwoBuffers, block: &WireBlock, seed: u64) {
    let number = block.file.strip_prefix(".sorcerer-ide/blocks/").unwrap();
    let number = number.strip_suffix(".md").unwrap();
    let digits: String = block.text.chars().filter(char::is_ascii_digit).collect();
    let is_its_own = digits.chars().all(|digit| digit.to_string() == number);
    assert!(is_its_own, "seed {seed}: {block:?}");
    let file = FilePath::new(&block.file).unwrap();
    let in_the_file = file_text(&two.core.workspace, &file).unwrap().text;
    assert_eq!(block.text, in_the_file, "seed {seed}");
}

// --- Giving one and its answer ---

#[test]
fn enter_on_a_note_gives_nothing_and_says_why() {
    let mut two = on_the_notes("why is it so?\n");

    two.press("enter");

    assert_eq!(
        status(&two),
        "a note is only for you: space q asks, space t makes a task"
    );
    assert_eq!(programs_started(&two), 0);
}

#[test]
fn enter_on_an_empty_question_says_that_it_asks_for_nothing() {
    let mut two = on_the_notes("");
    two.press("space q escape enter");
    assert_eq!(programs_started(&two), 0);
    assert_ne!(status(&two), "");
    assert_eq!(two.listed_in_the_notes(), ["0 question open: "]);
}

#[test]
fn enter_on_a_question_gives_it_and_the_answer_comes_below() {
    let mut two = on_the_notes("- [?] who reads it?\nmore\n");

    two.press("enter");
    two.take_what_has_come();
    let given = ["0 question at_work: who reads it?", "0 note: more"];
    assert_eq!(two.listed_in_the_notes(), given);
    assert_eq!(programs_started(&two), 1);
    let told = two.core.task_agents.told(0);
    assert!(told.contains("who reads it?"), "{told}");

    two.core.task_agents.connects(0);
    two.core.task_agents.is_done(0, "Nobody does.");
    two.take_until(Buffer::Notes, some_block_has("Nobody"));

    let answered = [
        "0 question done: who reads it?",
        "1 answer: Nobody does.",
        "0 note: more",
    ];
    assert_eq!(two.listed_in_the_notes(), answered);
    assert_eq!(
        place_in_the_notes(&two),
        ("who reads it?\n".to_string(), 0),
        "the cursor stays"
    );
}

#[test]
fn a_block_at_work_is_not_given_twice() {
    let mut two = on_the_notes("- [?] who reads it?\n");
    two.press("enter");

    two.press("enter");

    assert_eq!(status(&two), "the agent of task 1 is at work on this");
    assert_eq!(programs_started(&two), 1);
}

/// Letters that were pressed and not sent yet when the answer came are all there, and go where the cursor was.
#[test]
fn letters_on_their_way_when_the_answer_comes_are_kept() {
    let mut two = on_the_notes("- [?] who reads it?\nnotes\n");
    two.press("enter");
    two.core.task_agents.connects(0);
    two.press("j A");

    two.press_at_once("a b c");
    two.core.task_agents.is_done(0, "Nobody.");
    two.press_at_once("d e");
    two.settle();
    two.take_until(Buffer::Notes, some_block_has("Nobody."));
    assert_eq!(two.mode(), Some("insert"));
    two.press("f escape");

    let after = [
        "0 question done: who reads it?",
        "1 answer: Nobody.",
        "0 note: notesabcdef",
    ];
    assert_eq!(two.listed_in_the_notes(), after);
}

#[test]
fn an_answer_above_the_window_leaves_the_same_rows_shown() {
    let lines: String = (1..=60).map(|line| format!("line {line}\n")).collect();
    let mut two = on_the_notes(&format!("- [?] who?\n{lines}"));
    two.press("enter");
    two.core.task_agents.connects(0);
    two.press("j 4 0 j");
    let before = rows_shown(&two);
    assert!(!before.iter().any(|row| row.contains("who?")));

    two.core.task_agents.is_done(0, "One.\nTwo.\nThree.");
    two.take_until(Buffer::Notes, some_block_has("Three."));

    assert_eq!(rows_shown(&two), before);
}

/// The answer is there to be read, and nobody has to accept it.
#[test]
fn an_answer_is_not_to_review() {
    let mut two = on_the_notes("- [?] who?\n");
    two.press("enter");
    two.core.task_agents.connects(0);
    two.core.task_agents.is_done(0, "Nobody.");
    two.take_until(Buffer::Notes, some_block_has("Nobody."));
    two.take_what_has_come();

    let said = two.buffers.frame_of(Buffer::Code).status;
    assert!(!said.contains("to review"), "{said}");
}

#[test]
fn enter_on_an_answered_question_says_where_the_answer_is() {
    let mut two = on_the_notes("- [?x1] who?\n  Nobody.\n");
    two.press("enter");
    assert_eq!(status(&two), "it is answered: the answer is below it");
    assert_eq!(programs_started(&two), 0);
}

/// The keys are those of any other question. That it was made on the answer says that it goes on.
#[test]
fn space_q_on_an_answer_goes_on_from_its_conversation() {
    let mut two = on_the_notes("- [?] who reads it?\n");
    two.press("enter");
    two.core.task_agents.connects(0);
    two.core.task_agents.is_done(0, "Nobody does.");
    two.take_until(Buffer::Notes, some_block_has("Nobody"));

    two.press("j space q w h y escape enter");

    two.take_what_has_come();

    let listed = [
        "0 question done: who reads it?",
        "1 answer: Nobody does.",
        "0 question at_work: why",
    ];
    assert_eq!(two.listed_in_the_notes(), listed);
    let started = two.core.task_agents.programs.started();
    let behind = |program: usize, flag: &str| {
        let arguments = &started[program].arguments;
        let at = arguments.iter().position(|argument| argument == flag);
        arguments[at.unwrap() + 1].clone()
    };
    assert_eq!(behind(1, "--resume"), behind(0, "--session-id"));
}

const TASK: &str = "- [ ] name it at_time\n";
const FN_AT: &str = "pub fn at(time: SystemTime) -> Self {";
const FN_AT_TIME: &str =
    "pub fn at_time(time: SystemTime) -> Self {\n        FixedClock { time }\n    }";

#[test]
fn enter_on_a_done_task_shows_its_code() {
    let mut two = on_the_notes(TASK);
    two.press("enter");
    // The first session of the core, whose changes `agent_replaces` makes.
    assert_eq!(two.core.task_agents.connects(0), SessionNumber::FIRST);
    two.core.agent_replaces(A_PATH, FN_AT, FN_AT_TIME);
    two.core.task_agents.is_done(0, "It has another name.");
    two.take_the_answer_of_the_task("another name");

    two.press("enter");
    two.take_what_has_come();

    assert_eq!(two.buffers.shown(), Buffer::Code);
    assert!(text_at_the_cursor(&two).starts_with("pub fn at_time"));
}

/// The text of the one block of the code from the cursor on.
fn text_at_the_cursor(two: &TwoBuffers) -> String {
    let code = two.view(Buffer::Code);
    code.blocks()[0].text[head(code)..].to_string()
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

#[test]
fn a_done_task_that_changed_no_code_says_so() {
    let mut two = on_the_notes(TASK);
    two.press("enter");
    two.core.task_agents.connects(0);
    two.core.task_agents.is_done(0, "It had that name.");
    two.take_the_answer_of_the_task("that name");

    two.press("enter");

    assert_eq!(two.buffers.shown(), Buffer::Code);
    assert_eq!(status(&two), "task 1 has left nothing to review");
}

// --- What was begun in the code ---

/// The code with the cursor on line 35, in `now`, and blocks made of `old` as the notes, which were not shown yet.
fn in_now_with_notes(old: &str) -> TwoBuffers {
    let core = TestCore::with_version_a();
    core.disk.write(NOTES, old);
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
    two.take_until(Buffer::Code, code_says("✦ 1 at work"));
    let told = two.core.task_agents.told(0);
    assert!(told.contains("- lines: 35-37"), "{told}");

    two.core.task_agents.connects(0);
    two.core.task_agents.is_done(0, "It is so.");
    two.take_until(Buffer::Code, code_says("task 1 answered: space p"));
    // It stays there while the person goes on in the code.
    two.press("j k i escape");
    assert!(code_says("task 1 answered: space p")(
        two.view(Buffer::Code)
    ));

    two.press("space p");
    let listed = [
        "0 note: a wish",
        "0 question done: why",
        "1 answer: It is so.",
    ];
    assert_eq!(two.listed_in_the_notes(), listed);
    two.press("space p");
    assert!(code_says("main  1 block")(two.view(Buffer::Code)));
}

#[test]
fn enter_on_a_question_of_the_code_goes_to_its_place() {
    let mut two = in_now_with_notes("a wish\n");
    two.press("space q w h y enter");
    two.core.task_agents.connects(0);
    two.core.task_agents.is_done(0, "It is so.");
    two.take_until(Buffer::Code, code_says("space p"));

    two.press("g g space p j enter");

    assert_eq!(two.buffers.shown(), Buffer::Code);
    assert!(text_at_the_cursor(&two).starts_with("fn now(&self)"));
}

/// An earlier run of the core asked it, and nothing of that run is known but the place.
#[test]
fn enter_on_what_was_asked_at_the_code_long_ago_goes_to_the_place() {
    let old = format!("- [x9] tidy up  @ {A_PATH}:35\n");
    let mut two = on_the_notes(&old);

    two.press("enter");

    assert_eq!(two.buffers.shown(), Buffer::Code);
    assert!(text_at_the_cursor(&two).starts_with("fn now(&self)"));
}

/// No block shows the place any more, so one is added.
#[test]
fn enter_brings_the_code_of_the_place_back() {
    let old = format!("- [?x9] why?  @ {A_PATH}:35\n");
    let mut two = on_the_notes(&old);
    two.press("space p space X space p");

    two.press("enter");

    let code = two.view(Buffer::Code);
    assert_eq!(code.blocks().len(), 1);
    assert_eq!(code.blocks()[0].file, A_PATH);
}

#[test]
fn enter_on_a_done_task_of_the_code_goes_to_what_it_changed() {
    let mut two = in_now_with_notes("a wish\n");
    two.press("space t n a m e space i t enter");
    assert_eq!(two.core.task_agents.connects(0), SessionNumber::FIRST);
    two.core.agent_replaces(A_PATH, FN_AT, FN_AT_TIME);
    two.core.task_agents.is_done(0, "It has another name.");
    two.press("space p");
    two.take_the_answer_of_the_task("another name");

    two.press("j enter");
    two.take_what_has_come();

    assert!(text_at_the_cursor(&two).starts_with("pub fn at_time"));
}

/// The start page with a note, where `keys` give an instruction. The agent of that has connected.
fn given_on_the_start_page(keys: &str) -> TwoBuffers {
    let mut two = in_now_with_notes("a wish\n");
    two.press("space X");
    two.press(keys);
    assert_eq!(two.core.task_agents.connects(0), SessionNumber::FIRST);
    two
}

/// It has no place, and `enter` goes to what the agent showed for it.
#[test]
fn enter_on_a_done_task_of_the_start_page_goes_to_what_its_agent_brought() {
    let mut two = given_on_the_start_page("space t s h o w space i t enter");
    // The core knows the session of a task from what its program says: without it the block would be of no task.
    two.core.task_agents.calls(0, "add_blocks");
    let brought = two.core.agent_brings(A_PATH, FN_AT, "makes a clock");
    two.core.task_agents.is_done(0, "There it is.");
    two.press("space p");
    two.take_the_answer_of_the_task("There it is.");

    two.press("j enter");
    two.take_what_has_come();

    assert_eq!(two.buffers.shown(), Buffer::Code);
    let code = two.view(Buffer::Code);
    assert_eq!(code.selections()[0].head().block, brought.0);
    assert_eq!(code.frame().status, "task 1 brought 1 block");
}

/// It has no place in the code to go to, as one that was asked in the notes has none.
#[test]
fn enter_on_an_answered_question_of_the_start_page_says_where_the_answer_is() {
    let mut two = given_on_the_start_page("space q w h y enter");
    two.core.task_agents.is_done(0, "It is so.");
    two.press("space p");
    two.take_until(Buffer::Notes, some_block_has("It is so."));

    two.press("j enter");

    assert_eq!(two.buffers.shown(), Buffer::Notes);
    assert_eq!(status(&two), "it is answered: the answer is below it");
}

/// Asking in the code begins the notes.
#[test]
fn what_is_asked_before_the_notes_were_seen_is_answered_there() {
    let mut two = TwoBuffers::over_version_a();
    two.press("space q w h y enter");
    two.core.task_agents.connects(0);
    two.core.task_agents.is_done(0, "It is so.");
    two.take_until(Buffer::Code, code_says("task 1 answered: space p"));

    two.press("space p");

    let listed = ["0 question done: why", "1 answer: It is so."];
    assert_eq!(two.listed_in_the_notes(), listed);
    assert!(code_says("main  1 block")(two.view(Buffer::Code)));
}

// --- An older core ---

const IS_OLDER: &str = "the core is older than this window and cannot do that: restart it";

#[test]
fn an_older_core_cannot_open_the_blocks() {
    let mut notes = View::opening_the_notes(Box::new(NoColors), default_mapping());
    notes.take(document(vec![]));
    assert_eq!(notes.next_request(), Some(Request::OpenNoteBlocks));

    notes.take(refused_by_an_older_core("open_note_blocks"));

    assert_eq!(notes.status(), IS_OLDER);
    assert_eq!(notes.next_request(), None);
}

/// The core was started again, and is an older one now.
#[test]
fn an_older_core_gives_no_block() {
    let mut notes = with_a_question_by_hand();

    press(&mut notes, "enter");

    assert_eq!(notes.next_request(), Some(Request::GiveBlock { block: 1 }));
    notes.take(refused_by_an_older_core("give_block"));
    assert_eq!(notes.status(), IS_OLDER);
    assert_eq!(notes.blocks()[0].text, "why\n");
}

/// A view of the notes with one open question, which the test says for the core.
fn with_a_question_by_hand() -> View {
    let question = WireRole {
        kind: "question".to_string(),
        depth: 0,
        folded: false,
        state: Some("open".to_string()),
        at: None,
        why: None,
        place: None,
        changed: 0,
        sent: None,
    };
    let question = WireBlock {
        file: FIRST_NOTE.to_string(),
        role: Some(Box::new(question)),
        ..block(1, "why\n")
    };
    let mut notes = View::opening_the_notes(Box::new(NoColors), default_mapping());
    notes.take(document(vec![]));
    notes.next_request();
    notes.take(answered(Answer::NoteBlocksOpen));
    notes.next_request();
    notes.take(document(vec![question]));
    notes
}
