//! What an agent is told of all that the person has in the editor: the notes and the code buffer, as one text.

mod support;

use sorcerer_ide::documents::commands::fold_block::{FoldBlockRequest, fold_block};
use sorcerer_ide::documents::queries::document_text::document_text;
use sorcerer_ide::documents::queries::every_text::every_text;
use sorcerer_ide::documents::{BlockNumber, Fold, Place};
use sorcerer_ide::notes::ToMake::{self, ANote, AQuestion};
use sorcerer_ide::notes::commands::give_block::give_block;
use sorcerer_ide::notes::commands::make_here::{MakeHereRequest, make_here};
use sorcerer_ide::notes::commands::put_code::{PutCodeRequest, put_code};
use sorcerer_ide::notes::commands::write_answers::write_answers;
use sorcerer_ide::notes::queries::what_is_seen::what_is_seen;
use sorcerer_ide::workspace::commands::delete_file::{DeleteFileRequest, delete_file};
use support::blocks_core::{BlocksCore, notes_document};
use support::document_core::{FN_NOW, file};
use support::task_core::answers;
use support::{A_PATH, held};

const MOST: usize = 256 * 1024;

/// A name that is long enough to see that it is not told.
const SECRET: &str = "src/secret_of_the_person.rs";

fn opened(old: &str) -> BlocksCore {
    let core = BlocksCore::with_old_notes(old);
    core.opens();
    core
}

fn seen(core: &BlocksCore, asked_in: u64) -> String {
    what_is_seen(&core.notes, Some(BlockNumber(asked_in)))
}

fn puts_now(core: &BlocksCore, at: u64) -> u64 {
    puts(
        core,
        PutCodeRequest {
            at: Some(BlockNumber(at)),
            file: file(A_PATH),
            node: Some(held(core.tasks.core.node(A_PATH, FN_NOW).id)),
            byte: None,
        },
    )
}

/// Writes `path` and puts all of it under the block `at`.
fn puts_file(core: &BlocksCore, at: u64, path: &str, text: &str) -> u64 {
    core.tasks.core.disk.write(path, text);
    puts(
        core,
        PutCodeRequest {
            at: Some(BlockNumber(at)),
            file: file(path),
            node: None,
            byte: None,
        },
    )
}

fn puts(core: &BlocksCore, request: PutCodeRequest) -> u64 {
    put_code(&core.notes, &request).unwrap().block.number.0
}

fn makes(core: &BlocksCore, what: ToMake, at: Option<u64>, text: &str) -> u64 {
    let at = at.map(BlockNumber);
    let made = make_here(&core.notes, &MakeHereRequest { at, what }).unwrap();
    let number = made.block.number.0;
    core.types(number, text);
    number
}

/// Shows the whole of `path`, which is written first, in the code buffer.
fn shows_in_the_code(core: &BlocksCore, path: &str, text: &str) {
    core.tasks.core.disk.write(path, text);
    let added = core.tasks.core.try_to_add(path, None, Place::Bottom);
    added.unwrap();
}

/// `lines` lines of 100 bytes, each of them with `letter` alone.
fn long(letter: &str, lines: usize) -> String {
    format!("{}\n", letter.repeat(99)).repeat(lines)
}

#[test]
fn all_that_the_person_has_is_one_text() {
    let core = opened("the clock is read twice\n");
    puts_now(&core, 1);
    let asked = makes(&core, AQuestion, Some(1), "who calls this?\n");

    let expected = "\
What the person has in the editor, for context only.

The notes, in full:

note:
the clock is read twice

  code, src/platform/adapters/fixed_clock.rs, lines 35 to 37:
  fn now(&self) -> SystemTime {
      self.time
  }

  question, which is the one that you are asked:
  who calls this?

The code buffer, in full:

code, src/platform/adapters/fixed_clock.rs, lines 28 to 31:
/// A clock that always says `time`.
pub fn at(time: SystemTime) -> Self {
    Self { time }
}

code, src/platform/adapters/fixed_clock.rs, lines 35 to 37:
fn now(&self) -> SystemTime {
    self.time
}
";
    assert_eq!(seen(&core, asked), expected);
}

#[test]
fn a_task_is_the_one_that_is_given() {
    let core = opened("- [ ] read it once\n\n- [ ] later\n");

    let seen = seen(&core, 1);

    let given = "task, which is the one that you are given:\nread it once\n\ntask:\nlater\n";
    assert!(seen.contains(given), "{seen}");
}

#[test]
fn what_is_asked_nowhere_in_the_notes_is_none_of_them() {
    let core = opened("- [?] why?\n");

    let seen = what_is_seen(&core.notes, None);

    assert!(seen.contains("\n\nquestion:\nwhy?\n"), "{seen}");
}

#[test]
fn a_blank_line_has_no_blanks_before_it() {
    let core = opened("one\n");
    makes(&core, AQuestion, Some(1), "first\n\nlast\n");

    let seen = what_is_seen(&core.notes, None);

    assert!(seen.contains("  question:\n  first\n\n  last\n"), "{seen}");
}

#[test]
fn what_is_folded_away_is_told_too() {
    let core = opened("one\n- [?] why?\n");
    puts_now(&core, 1);
    give_block(&core.notes, BlockNumber(2)).unwrap();
    core.tasks.connects(0).unwrap();
    core.tasks.programs.prints(0, answers("It is so."));
    core.tasks.programs.ends(0);
    core.follows();
    write_answers(&core.notes);
    for block in [1, 2] {
        let request = FoldBlockRequest {
            document: notes_document(),
            block: BlockNumber(block),
            fold: Fold::Folded,
        };
        fold_block(core.documents(), &request).unwrap();
    }
    let in_sight = document_text(core.documents(), &notes_document()).unwrap();
    assert_eq!(in_sight.blocks.len(), 2);

    let every = every_text(core.documents(), &notes_document()).unwrap();
    assert_eq!(every.len(), 4);
    let seen = what_is_seen(&core.notes, None);
    assert!(seen.contains("  fn now(&self)"), "{seen}");
    assert!(seen.contains("  answer:\n  It is so.\n"), "{seen}");
}

#[test]
fn what_was_taken_out_is_not_told() {
    let core = opened("one\n- [?] why?\n");
    core.takes_out(1);

    let seen = seen(&core, 2);

    assert!(!seen.contains("one\n"), "{seen}");
}

/// A line is typed above the code in the code buffer, and nothing is saved or followed.
#[test]
fn the_code_is_as_it_is_now() {
    let core = opened("one\n");
    puts_now(&core, 1);
    core.tasks.core.type_in(1, 0..0, "    // typed\n");
    core.types(1, "and ");

    let seen = what_is_seen(&core.notes, None);

    assert!(seen.contains("note:\nand one\n"), "{seen}");
    let now = "  code, src/platform/adapters/fixed_clock.rs, lines 36 to 38:\n  fn now";
    assert!(seen.contains(now), "{seen}");
    assert!(seen.contains("// typed\n"), "{seen}");
}

#[test]
fn code_that_is_gone_has_its_path_alone() {
    let core = opened("one\n");
    puts_file(&core, 1, "src/gone.rs", "fn gone() {}\n");
    let node = core.tasks.core.node("src/gone.rs", "file").id;
    let request = DeleteFileRequest {
        file: file("src/gone.rs"),
        node: held(node),
        author: sorcerer_ide::workspace::Author::Person,
    };
    delete_file(&core.tasks.core.workspace, &request).unwrap();

    let seen = what_is_seen(&core.notes, None);

    assert!(seen.contains("  code, src/gone.rs\n"), "{seen}");
}

// --- What no agent is told of ---

#[test]
fn code_that_git_ignores_is_in_neither_list() {
    let core = opened("one\n");
    puts_file(&core, 1, SECRET, "fn hidden() {}\n");
    shows_in_the_code(&core, SECRET, "fn hidden() {}\n");
    assert!(what_is_seen(&core.notes, None).contains("fn hidden"));

    core.tasks.core.disk.ignore(SECRET);

    let seen = what_is_seen(&core.notes, None);
    assert!(!seen.contains("secret_of"), "{seen}");
    assert!(!seen.contains("hidden"), "{seen}");
    assert!(seen.contains("note:\none\n"), "{seen}");
    assert!(seen.contains("fn now"), "{seen}");
}

#[test]
fn where_the_rules_cannot_be_told_no_code_is() {
    let core = opened("one\n");
    puts_now(&core, 1);

    core.tasks.core.disk.lose_the_rules_of_git();

    let expected = "What the person has in the editor, for context only.\n\n\
                    The notes, in full:\n\nnote:\none\n";
    assert_eq!(what_is_seen(&core.notes, None), expected);
}

// --- What is empty ---

#[test]
fn an_empty_list_is_left_out_with_its_heading() {
    let core = opened("one\n");
    core.tasks.core.take_all_out();
    let seen = what_is_seen(&core.notes, None);
    assert!(seen.contains("The notes, in full:"), "{seen}");
    assert!(!seen.contains("The code buffer"), "{seen}");

    let core = BlocksCore::new();
    let never_opened = what_is_seen(&core.notes, None);
    core.opens();
    let empty = what_is_seen(&core.notes, None);
    assert_eq!(never_opened, empty);
    assert!(!empty.contains("The notes"), "{empty}");
    assert!(empty.contains("The code buffer, in full:"), "{empty}");

    core.tasks.core.take_all_out();
    assert_eq!(what_is_seen(&core.notes, None), "");
}

#[test]
fn a_note_with_nothing_in_it_is_not_told() {
    let core = opened("one\n");
    makes(&core, ANote, None, " \n");

    let seen = what_is_seen(&core.notes, None);

    assert_eq!(seen.matches("note:").count(), 1, "{seen}");
}

// --- 256 KiB at most ---

#[test]
fn just_within_256_kib_all_is_told() {
    let core = opened("one\n- [?] why?\n");
    shows_in_the_code(&core, "src/big.rs", &long("/", 2_615));

    let seen = seen(&core, 2);

    assert!(seen.len() > 255 * 1024 && seen.len() <= MOST);
    assert!(seen.contains("The code buffer, in full:"));
}

#[test]
fn where_it_is_more_the_code_buffer_has_no_text() {
    let core = opened("one\n- [?] why?\n");
    puts_now(&core, 1);
    shows_in_the_code(&core, "src/big.rs", &long("/", 2_700));

    let seen = seen(&core, 2);

    assert!(seen.len() < 1_000, "{seen}");
    assert!(seen.contains("The notes, in full:"), "{seen}");
    assert!(seen.contains("  fn now(&self)"), "the notes have theirs");
    let code = "The code buffer, which is too long to have its text here:\n\n\
                code, src/platform/adapters/fixed_clock.rs, lines 28 to 31\n\n\
                code, src/platform/adapters/fixed_clock.rs, lines 35 to 37\n\n\
                code, src/big.rs, lines 1 to 2700\n";
    assert!(seen.ends_with(code), "{seen}");
}

/// The question stands between the fifth and the sixth note, and each has 50 KiB.
#[test]
fn where_that_is_not_enough_the_farthest_notes_go() {
    let core = BlocksCore::new();
    core.opens();
    for letter in ["a", "b", "c", "d", "e", "f", "g", "h", "i", "j"] {
        makes(&core, ANote, None, &long(letter, 512));
    }
    let asked = makes(&core, AQuestion, Some(5), "why?");

    let seen = seen(&core, asked);

    assert!(seen.len() <= MOST);
    assert!(seen.contains("The notes:\n\n5 notes are left out\n\nnote:\nccc"));
    for (letter, is_told) in [("b", false), ("c", true), ("g", true), ("h", false)] {
        assert_eq!(seen.contains(&letter.repeat(99)), is_told, "{letter}");
    }
    assert!(seen.contains("which is the one that you are asked:\n  why?\n"));
    assert!(seen.contains("code, src/platform/adapters/fixed_clock.rs, lines 35 to 37\n"));
}

/// What is asked in the code will stand below all notes.
#[test]
fn with_no_question_in_the_notes_the_last_ones_stay() {
    let core = BlocksCore::new();
    core.opens();
    for letter in ["a", "b", "c", "d", "e", "f"] {
        makes(&core, ANote, None, &long(letter, 512));
    }

    let seen = what_is_seen(&core.notes, None);

    assert!(seen.contains("1 note is left out\n\nnote:\nbbb"));
    assert!(seen.contains(&"f".repeat(99)));
}

/// The agent still hears which code is meant, and reads that itself.
#[test]
fn code_in_the_notes_that_is_too_long_has_its_place() {
    let core = opened("one\n");
    let code = puts_file(&core, 1, "src/big.rs", &long("/", 2_700));
    let asked = makes(&core, AQuestion, Some(code), "what is it for?");

    let seen = seen(&core, asked);

    assert!(seen.len() < 1_000, "{seen}");
    assert!(seen.contains("The notes:\n\nnote:\none\n"), "{seen}");
    assert!(
        seen.contains("  code, src/big.rs, lines 1 to 2700\n\n    question,"),
        "{seen}"
    );
}
