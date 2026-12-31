//! `tool_server`: `find` and `search`, by which an agent finds code anywhere in the repository. The words of their
//! answers, and that they find what was written a moment ago.

mod support;

use std::sync::Arc;
use std::thread;

use serde_json::{Value, json};
use sorcerer_ide::agents::Grant;
use sorcerer_ide::agents::commands::open_session::{OpenSessionRequest, open_session};
use sorcerer_ide::agents::main::Agents;
use sorcerer_ide::definitions::commands::end_readings::end_readings;
use sorcerer_ide::definitions::commands::read_the_repository::read_the_repository;
use sorcerer_ide::definitions::commands::wait_for_a_reading::wait_for_a_reading;
use sorcerer_ide::definitions::main::Definitions;
use sorcerer_ide::documents::main::Documents;
use sorcerer_ide::tool_server::Tool;
use sorcerer_ide::tool_server::commands::call_tool::{CallToolRequest, ToolAnswer, call_tool};
use sorcerer_ide::tool_server::main::ToolServer;
use sorcerer_ide::workspace::SessionNumber;
use sorcerer_ide::workspace::commands::take_in_from_disk::{MoreWaits, take_in_from_disk};
use sorcerer_ide::workspace::main::{Announced, TestDisk, Workspace};
use support::{A_PATH, MovedClock, NOW_COMMENTED, VERSION_A, definitions_over};

const NOW_ID: &str = "106@5613ed51.76887934";
const NOW_CHANGED_ID: &str = "106@82d8e9cc.89d5d34a";

/// Line 1 is in no definition, and lines 4 to 6 are in the function.
const TAPS: &str = "use b::tap;\n\n\nfn tap_it() {\n    tap();\n    tap();\n}\n";

/// A tool server on a workspace whose disk holds version A, a session that may call every tool, and a thread that reads
/// the repository each time that a reading is due, and one that looks at the held files, as the program has them.
struct Room<'a> {
    server: &'a ToolServer,
    disk: &'a TestDisk,
    session: SessionNumber,
}

fn in_a_room(test: impl FnOnce(&Room)) {
    let (workspace, disk, announced) = Workspace::in_memory_announcing();
    disk.write(A_PATH, VERSION_A);
    let workspace = Arc::new(workspace);
    let agents = Arc::new(Agents::in_memory(Arc::new(MovedClock::at_seconds(1_000))));
    let definitions = definitions_over(&workspace);
    let may_call = Grant::of(Tool::ALL.map(Tool::name));
    let session = open_session(&agents, &OpenSessionRequest { may_call });
    let server = ToolServer::in_memory(
        Arc::clone(&workspace),
        agents,
        Arc::clone(&definitions),
        Arc::new(Documents::in_memory(Arc::clone(&workspace))),
    );
    thread::scope(|scope| {
        let _ended = EndsTheThreadsWhenDropped {
            definitions: &definitions,
            announced: &announced,
        };
        scope.spawn(|| {
            while wait_for_a_reading(&definitions).is_some() {
                read_the_repository(&definitions, |_| ()).unwrap();
            }
        });
        scope.spawn(|| {
            while let Some(heard) = announced.wait() {
                if heard.disk_changed && take_in_from_disk(&workspace) == Ok(MoreWaits::Yes) {
                    announced.nudge();
                }
            }
        });
        test(&Room {
            server: &server,
            disk: &disk,
            session,
        });
    });
}

/// It ends them also when a test panics, which would wait for the threads for ever otherwise.
struct EndsTheThreadsWhenDropped<'a> {
    definitions: &'a Definitions,
    announced: &'a Announced,
}

impl Drop for EndsTheThreadsWhenDropped<'_> {
    fn drop(&mut self) {
        end_readings(self.definitions);
        self.announced.end();
    }
}

impl Room<'_> {
    fn call(&self, tool: Tool, arguments: Value) -> ToolAnswer {
        let Value::Object(arguments) = arguments else {
            panic!("a test gives the arguments as an object");
        };
        let session = self.session;
        let request = CallToolRequest {
            session,
            tool,
            arguments,
        };
        call_tool(self.server, &request)
    }

    /// The text of a call that is not refused.
    fn text_of(&self, tool: Tool, arguments: Value) -> String {
        let answer = self.call(tool, arguments);
        assert!(!answer.refused, "refused: {}", answer.text);
        assert_eq!(answer.events, []);
        answer.text
    }

    fn found(&self, what: &str, name: &str) -> String {
        self.text_of(Tool::Find, json!({"what": what, "name": name}))
    }

    fn searched(&self, text: &str) -> String {
        self.text_of(Tool::Search, json!({"text": text}))
    }
}

#[test]
fn a_definition_is_found_and_read() {
    in_a_room(|room| {
        let found = room.found("definitions", "now clock");
        assert_eq!(found, format!("fn FixedClock::now  {A_PATH}  {NOW_ID}"));

        let id = found.rsplit(' ').next().unwrap();
        let read = room.text_of(Tool::ReadNode, json!({"file": A_PATH, "node": id}));
        assert!(read.contains("fn now(&self) -> SystemTime {"), "{read}");
    });
}

#[test]
fn a_file_is_found_as_its_path() {
    in_a_room(|room| {
        room.disk.write("src/other.rs", "");

        assert_eq!(room.found("files", "fixed"), A_PATH);
        assert_eq!(room.found("files", "rs"), format!("src/other.rs\n{A_PATH}"));
    });
}

/// Neither by its name nor by its whole path, nor by a text in it.
#[test]
fn an_agents_find_is_given_no_ignored_file() {
    in_a_room(|room| {
        room.disk.write("conf/.env", "KEY=sesame\n");
        room.disk.ignore("conf/.env");

        for name in ["env", "conf/.env"] {
            assert_eq!(room.found("files", name), "no file has that name.");
        }
        assert_eq!(room.found("files", ""), A_PATH);
        assert_eq!(room.searched("sesame"), "no line has that text.");
        assert_eq!(room.disk.reads_of("conf/.env"), 0);
    });
}

/// Also where Git does not ignore the folder, as when a person has taken the file away that says so.
#[test]
fn find_and_search_do_not_name_the_notes() {
    in_a_room(|room| {
        room.disk
            .write(".sorcerer-ide/notes.md", "a sesame thought\n");

        assert_eq!(room.found("files", "notes"), "no file has that name.");
        assert_eq!(room.searched("sesame"), "no line has that text.");
    });
}

#[test]
fn a_text_is_found_and_its_definition_read() {
    in_a_room(|room| {
        let found = room.searched("self.time");
        assert_eq!(
            found,
            format!("{A_PATH}\n  36: self.time\n      in fn FixedClock::now, node {NOW_ID}")
        );

        let id = found.rsplit(' ').next().unwrap();
        let read = room.text_of(Tool::ReadNode, json!({"file": A_PATH, "node": id}));
        assert!(read.contains("fn now(&self) -> SystemTime {"), "{read}");
    });
}

/// The two files stand one below the other, and a line in no definition says what to call.
#[test]
fn lines_of_one_definition_name_it_once() {
    in_a_room(|room| {
        room.disk.write("src/taps.rs", TAPS);
        room.disk.write("src/z.txt", "a tap\n");
        let node = room.text_of(
            Tool::Nodes,
            json!({"file": "src/taps.rs", "kind": "function_item"}),
        );
        let id = node.split_whitespace().next().unwrap();

        assert_eq!(
            room.searched("tap"),
            format!(
                "src/taps.rs\n  1: use b::tap;\n      in no definition: use `nodes` with `lines` such as [1, 1]\n  \
                 4: fn tap_it() {{\n  5: tap();\n  6: tap();\n      in fn tap_it, node {id}\n\
                 src/z.txt\n  1: a tap\n      in no definition: use `nodes` with `lines` such as [1, 1]"
            )
        );
    });
}

#[test]
fn an_agent_finds_what_it_has_just_written() {
    in_a_room(|room| {
        assert_eq!(room.searched("the time given"), "no line has that text.");
        let written = room.call(
            Tool::ReplaceNode,
            json!({"file": A_PATH, "node": NOW_ID, "text": NOW_COMMENTED}),
        );
        assert!(!written.refused, "{}", written.text);

        let found = room.searched("the time given");

        let node = format!("in fn FixedClock::now, node {NOW_CHANGED_ID}");
        assert!(found.ends_with(&node), "{found}");
        assert_eq!(
            room.disk.read(A_PATH).unwrap(),
            VERSION_A,
            "it is not saved"
        );
    });
}

/// `find` still has the function that the file was last read with, and the tool that reads it says what to do.
#[test]
fn in_a_file_that_does_not_parse_a_line_is_in_no_definition() {
    in_a_room(|room| {
        assert_ne!(
            room.found("definitions", "now"),
            "no definition has that name."
        );
        let broken = format!("{{\n{VERSION_A}");
        room.disk.write(A_PATH, &broken);

        assert_eq!(
            room.searched("self.time"),
            format!(
                "{A_PATH}\n  37: self.time\n      in no definition: use `nodes` with `lines` such as [37, 37]"
            )
        );
        let found = room.found("definitions", "now");
        assert_eq!(found, format!("fn FixedClock::now  {A_PATH}  {NOW_ID}"));
        let read = room.call(Tool::ReadNode, json!({"file": A_PATH, "node": NOW_ID}));
        assert!(read.refused, "{}", read.text);
    });
}

#[test]
fn fifty_rows_are_told_and_that_there_are_more() {
    in_a_room(|room| {
        let line = format!("tap {}\n", "x".repeat(300));
        room.disk.write("notes.txt", &line.repeat(50));
        let all = room.searched("tap");
        assert!(all.ends_with("\nwhat ends in `\u{2026}` is cut"), "{all}");
        assert_eq!(all.matches(": tap ").count(), 50);

        room.disk.write("notes.txt", &line.repeat(60));
        let found = room.searched("tap");

        assert_eq!(found, format!("{all}\nmore than 50: give a longer text"));
        assert!(found.len() < 12_000, "{} bytes", found.len());

        let functions = |number| format!("fn tap_{number}() {{}}\n");
        room.disk
            .write("src/many.rs", &(0..60).map(functions).collect::<String>());
        let found = room.found("definitions", "tap");
        assert_eq!(found.lines().count(), 51);
        assert!(found.ends_with("\nmore than 50: give more of the name"));
    });
}

#[test]
fn nothing_found_says_so() {
    in_a_room(|room| {
        assert_eq!(
            room.found("definitions", "zzz"),
            "no definition has that name."
        );
        assert_eq!(room.found("files", "zzz"), "no file has that name.");
        assert_eq!(room.searched("zzz"), "no line has that text.");
        assert_eq!(room.searched(""), "no line has that text.");
    });
}

#[test]
fn an_unknown_what_is_refused() {
    in_a_room(|room| {
        let answer = room.call(Tool::Find, json!({"what": "functions", "name": "now"}));

        assert!(answer.refused);
        assert_eq!(
            answer.text,
            "`what` is `definitions` or `files`, and not `functions`."
        );
    });
}

#[test]
fn a_text_with_a_line_end_is_refused() {
    in_a_room(|room| {
        let answer = room.call(Tool::Search, json!({"text": "self.time\n"}));

        assert!(answer.refused);
        assert_eq!(
            answer.text,
            "`text` is looked for within one line, and this one has a line end. Give a text that is on one line."
        );
    });
}

/// The agent has replaced `now` and saved it, so the core holds the file. Then another program, such as `cargo fmt`,
/// writes it, and the core has no hint of that.
#[test]
fn a_held_file_that_another_program_wrote_is_searched_as_it_is_on_the_disk() {
    in_a_room(|room| {
        room.call(
            Tool::ReplaceNode,
            json!({"file": A_PATH, "node": NOW_ID, "text": NOW_COMMENTED}),
        );
        let saved = room.call(Tool::SaveFile, json!({"file": A_PATH}));
        assert!(!saved.refused, "{}", saved.text);
        let rewritten = VERSION_A.replace("fn now(", "fn just_now(");
        room.disk.write(A_PATH, &rewritten);

        assert_eq!(room.searched("the time given"), "no line has that text.");
        let found = room.found("definitions", "just_now");

        assert!(
            found.starts_with("fn FixedClock::just_now  "),
            "it is not the text held before: {found}"
        );
        let id = found.rsplit(' ').next().unwrap();
        let read = room.text_of(Tool::ReadNode, json!({"file": A_PATH, "node": id}));
        assert!(read.contains("fn just_now(&self)"), "{read}");
    });
}

/// What was read of it before is still found, so the answer names the file.
#[test]
fn a_file_that_could_not_be_read_is_named() {
    in_a_room(|room| {
        room.disk.write("src/taps.rs", TAPS);
        assert!(room.searched("tap_it").starts_with("src/taps.rs\n"));
        room.disk.write("src/taps.rs", "fn nothing() {}\n");
        room.disk.panic_when_read("src/taps.rs");
        let not_read =
            "could not be read just now, so what is found in it may be old or missing: src/taps.rs";

        assert_eq!(
            room.searched("nothing"),
            format!("no line has that text.\n{not_read}")
        );
        let found = room.found("definitions", "tap_it");
        assert!(found.ends_with(&format!("\n{not_read}")), "{found}");
        let of_files = room.found("files", "taps");
        assert!(!of_files.contains("could not be read"), "{of_files}");
    });
}

#[test]
fn of_many_files_that_could_not_be_read_three_are_named() {
    in_a_room(|room| {
        for number in 1..=5 {
            let path = format!("src/f{number}.rs");
            room.disk.write(&path, "fn a() {}\n");
            room.disk.panic_when_read(&path);
        }

        assert_eq!(
            room.searched("zzz"),
            "no line has that text.\ncould not be read just now, so what is found in them may be old or missing: \
             src/f1.rs, src/f2.rs, src/f3.rs and 2 more"
        );
    });
}

/// Only a row of the answer begins on a new line, whatever a file has in it.
#[test]
fn no_text_of_a_file_looks_like_a_row() {
    in_a_room(|room| {
        let odd =
            "tap one\r  7: fake\u{2028}      in fn real\u{2029}\u{85}\u{b}\u{c}\u{1b}[2K\0end\n";
        room.disk.write("notes.txt", odd);
        room.disk
            .write("notes.md", "# Tap\r  9: fake\u{2028}more\n\ntext\n");
        room.disk.write("src/tap\n  1 fake.rs", "");

        let found = room.searched("tap one");
        assert_eq!(
            found,
            "notes.txt\n  1: tap one\u{fffd}  7: fake\u{fffd}      in fn real\
             \u{fffd}\u{fffd}\u{fffd}\u{fffd}\u{fffd}[2K\u{fffd}end\n      \
             in no definition: use `nodes` with `lines` such as [1, 1]"
        );
        let heading = room.found("definitions", "tap");
        assert_eq!(heading.lines().count(), 1, "{heading}");
        assert!(!heading.contains(['\r', '\u{2028}']), "{heading:?}");
        assert_eq!(room.found("files", "fake.rs"), "src/tap\u{fffd}  1 fake.rs");
    });
}

/// Each file has a heading of 100,000 characters of 4 bytes, and a long path. An id is never cut.
#[test]
fn an_answer_is_short_whatever_the_files_have() {
    in_a_room(|room| {
        let folder = "deep/".repeat(60);
        let heading = format!("# tap {}\n\ntext\n", "\u{1f600}".repeat(100_000));
        for number in 0..60 {
            room.disk
                .write(&format!("{folder}notes{number}.md"), &heading);
        }

        for found in [
            room.searched("tap"),
            room.found("definitions", "tap"),
            room.found("files", "notes"),
        ] {
            assert!(found.len() < 21_000, "{} bytes", found.len());
            assert!(found.contains("\u{2026}"), "a name is cut");
            assert!(found.contains("\nwhat ends in `\u{2026}` is cut\nmore than "));
        }
        let found = room.found("definitions", "tap");
        let rows = found.lines().filter(|line| line.starts_with("section "));
        let ids: Vec<&str> = rows.map(|row| row.rsplit("  ").next().unwrap()).collect();
        assert!(ids.len() > 10, "{} rows", ids.len());
        for id in &ids {
            let form = id.split(['@', '.']).map(str::len).collect::<Vec<_>>();
            assert_eq!(form[1..], [8, 8], "{id}");
        }
        assert!(found.contains(&format!("\nmore than {}: give more of the name", ids.len())));
    });
}

/// `nodes` with all the lines between two that are far from each other would list far too much.
#[test]
fn far_lines_in_no_definition_are_not_one_range() {
    in_a_room(|room| {
        let between = "fn a() {}\n".repeat(100);
        room.disk
            .write("src/far.rs", &format!("use tap;\n{between}use tap;\n"));

        assert_eq!(
            room.searched("tap"),
            "src/far.rs\n  1: use tap;\n  102: use tap;\n      \
             in no definition: use `nodes` with `lines` such as [1, 1]"
        );
    });
}

/// The core is stopping, or its first reading failed. The call does not wait for a reading that never comes.
#[test]
fn a_repository_that_was_never_read_says_that_there_may_be_more() {
    in_a_room(|room| {
        let (workspace, _disk) = Workspace::in_memory();
        let workspace = Arc::new(workspace);
        let agents = Arc::new(Agents::in_memory(Arc::new(MovedClock::at_seconds(1_000))));
        let may_call = Grant::of(["search"]);
        let session = open_session(&agents, &OpenSessionRequest { may_call });
        let definitions = support::definitions_nobody_reads(&workspace);
        let documents = Arc::new(Documents::in_memory(Arc::clone(&workspace)));
        let server = ToolServer::in_memory(workspace, agents, definitions, documents);
        let room = Room {
            server: &server,
            disk: room.disk,
            session,
        };

        assert_eq!(
            room.searched("now"),
            "no line has that text.\nthe repository was not read to its end, so there may be more"
        );
    });
}
