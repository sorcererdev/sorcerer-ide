//! The programs that `agents` starts: their command line, their input, and what is heard of their output. No program is
//! started: the double has the real command line and the real reader, and each test writes the output.

mod support;

use std::sync::{Arc, Mutex};

use serde_json::{Value, json};
use sorcerer_ide::agents::commands::expect_session::expect_session;
use sorcerer_ide::agents::commands::start_program::{StartProgramRequest, start_program};
use sorcerer_ide::agents::commands::stop_program::stop_program;
use sorcerer_ide::agents::main::{Agents, StartedProgram, TestPrograms};
use sorcerer_ide::agents::{
    ConversationId, NotStarted, ProgramEnd, ProgramSaid, StopHow, ToolCalled, WhyFailed,
};
use support::MovedClock;

/// What a program prints first of all: folders, and the kind of the person's account.
const FIRST_MESSAGE: &str = r#"{"type":"system","subtype":"init","cwd":"/home/person/secret","apiKeySource":"none","tools":["Bash"]}
"#;

type AllHeard = Arc<Mutex<Vec<ProgramSaid>>>;

struct Room {
    agents: Agents,
    programs: TestPrograms,
    heard: AllHeard,
}

fn room() -> Room {
    let clock = Arc::new(MovedClock::at_seconds(1_000));
    let (agents, programs) = Agents::in_memory_with_programs(clock);
    let heard = AllHeard::default();
    Room {
        agents,
        programs,
        heard,
    }
}

impl Room {
    fn starts(&self, instruction: &str) -> Result<StartedProgram, NotStarted> {
        self.starts_from(None, instruction)
    }

    fn goes_on_from(&self, conversation: &ConversationId) -> StartedProgram {
        self.starts_from(Some(conversation.clone()), "x").unwrap()
    }

    fn starts_from(
        &self,
        goes_on_from: Option<ConversationId>,
        instruction: &str,
    ) -> Result<StartedProgram, NotStarted> {
        let request = StartProgramRequest {
            instruction: instruction.to_string(),
            ticket: expect_session(&self.agents, "task 1"),
            tools: vec!["nodes".to_string(), "read_node".to_string()],
            goes_on_from,
        };
        let heard = Arc::clone(&self.heard);
        let hear = Box::new(move |said| heard.lock().unwrap().push(said));
        start_program(&self.agents, request, hear)
    }

    fn heard(&self) -> Vec<ProgramSaid> {
        self.heard.lock().unwrap().clone()
    }
}

/// What is heard of one program that prints `output` and ends.
fn heard_of(output: impl AsRef<[u8]>) -> Vec<ProgramSaid> {
    let room = room();
    let _program = room.starts("x").unwrap();
    room.programs.prints(0, output);
    room.programs.ends(0);
    room.heard()
}

fn line(message: &Value) -> String {
    format!("{message}\n")
}

fn says(text: &str) -> String {
    line(
        &json!({"type": "assistant", "message": {"content": [{"type": "text", "text": text}]},
        "parent_tool_use_id": null, "session_id": "s"}),
    )
}

fn calls(tool: &str) -> String {
    line(&json!({"type": "assistant", "message": {"content": [
        {"type": "thinking", "thinking": "hm"},
        {"type": "tool_use", "id": "t", "name": tool, "input": {"text": "secret"}}]}}))
}

fn answers(text: &str) -> String {
    line(&json!({"type": "result", "subtype": "success", "is_error": false, "result": text}))
}

fn words(text: &str) -> ProgramSaid {
    ProgramSaid::Words(text.to_string())
}

fn answered(text: &str) -> ProgramSaid {
    ProgramSaid::Ended(ProgramEnd::Answered(text.to_string()))
}

fn failed(why: WhyFailed) -> ProgramSaid {
    ProgramSaid::Ended(ProgramEnd::Failed(why))
}

#[test]
fn the_command_line_is_this() {
    let room = room();
    room.starts("x").unwrap();

    let arguments = &room.programs.started()[0].arguments;
    // The counted random bytes were asked for the ticket first, and then for the conversation.
    let servers = arguments[9].as_str();
    assert_eq!(
        arguments,
        &[
            "-p",
            "--output-format",
            "stream-json",
            "--verbose",
            "--include-partial-messages",
            "--tools",
            "",
            "--strict-mcp-config",
            "--mcp-config",
            servers,
            "--allowedTools",
            "mcp__sorcerer__nodes,mcp__sorcerer__read_node",
            "--disallowedTools",
            "mcp__easel",
            "--no-chrome",
            "--permission-mode",
            "dontAsk",
            "--permission-prompts",
            "none",
            "--disable-slash-commands",
            "--setting-sources",
            "user",
            "--settings",
            r#"{"disableAllHooks":true,"disableClaudeAiConnectors":true,"enableArtifact":false}"#,
            "--session-id",
            "00000000-0000-4000-8000-000000000002",
        ]
    );
    let servers: Value = serde_json::from_str(servers).unwrap();
    let bridge = json!({"alwaysLoad": true, "command": "/a b/sorcerer-ide",
        "args": ["tools", "--task", "00000000000000000000000000000001"]});
    assert_eq!(servers, json!({"mcpServers": {"sorcerer": bridge}}));
}

#[test]
fn the_instruction_is_no_argument() {
    let instruction = "-p \"x\"\n--tools Bash '$(id)' \u{0}é";
    let room = room();
    room.starts(instruction).unwrap();

    let started = &room.programs.started()[0];
    assert_eq!(started.input, instruction);
    let about_it = |argument: &&String| argument.contains("Bash") || argument.contains("$(id)");
    assert_eq!(started.arguments.iter().find(about_it), None);
}

/// It goes on in a copy, which has a name of its own.
#[test]
fn one_that_goes_on_names_the_earlier_conversation() {
    let room = room();
    let first = room.starts("x").unwrap();
    let second = room.goes_on_from(&first.conversation);

    let started = room.programs.started();
    let (flags, of_the_first) = (started[1].arguments.len(), started[0].arguments.len());
    assert_eq!(flags, of_the_first + 3);
    assert_ne!(second.conversation, first.conversation);
    assert_eq!(
        started[1].arguments[of_the_first - 2..],
        [
            "--session-id",
            &second.conversation.to_string(),
            "--resume",
            "00000000-0000-4000-8000-000000000002",
            "--fork-session",
        ]
    );
}

/// What is heard of a program that was to go on from an earlier conversation, prints `output` and ends.
fn heard_of_one_that_goes_on(output: impl AsRef<[u8]>) -> Vec<ProgramSaid> {
    let room = room();
    let earlier = ConversationId::read("9f0c4e00-0000-4000-8000-000000000001").unwrap();
    let _program = room.goes_on_from(&earlier);
    room.programs.prints(0, output);
    room.programs.ends(0);
    room.heard()
}

/// A conversation that is not there any more is refused before the first line that every other run has.
#[test]
fn a_conversation_that_is_gone_is_not_taken_up() {
    let refused = line(
        &json!({"type": "result", "subtype": "error_during_execution", "is_error": true,
        "errors": ["No conversation found with session ID: x"]}),
    );
    let not_taken_up = [failed(WhyFailed::NotTakenUp)];
    assert_eq!(heard_of_one_that_goes_on(&refused), not_taken_up);
    assert_eq!(heard_of_one_that_goes_on(""), not_taken_up);

    let begun = [FIRST_MESSAGE, &refused].concat();
    let of_the_service = [failed(WhyFailed::ServiceFailed)];
    assert_eq!(heard_of_one_that_goes_on(&begun), of_the_service);
    let no_answer = [failed(WhyFailed::NoAnswer)];
    assert_eq!(heard_of_one_that_goes_on(FIRST_MESSAGE), no_answer);
    let at_work = [says("I look."), refused.clone()].concat();
    let heard = heard_of_one_that_goes_on(&at_work);
    assert_eq!(heard.last(), of_the_service.last(), "it had begun");
    let limit = line(&json!({"type": "assistant", "error": "rate_limit"}));
    let limit = [limit, refused.clone()].concat();
    let reached = [failed(WhyFailed::LimitReached)];
    assert_eq!(heard_of_one_that_goes_on(limit), reached);

    assert_eq!(heard_of(refused), of_the_service, "it began anew");
}

#[test]
fn a_run_that_works() {
    let output = [
        FIRST_MESSAGE.to_string(),
        says("I look at it."),
        calls("mcp__sorcerer__nodes"),
        line(&json!({"type": "user", "message": {"content": [{"type": "tool_result"}]}})),
        calls("ToolSearch"),
        calls("Bash"),
        says("Done."),
        answers("Done. Should I add a test?"),
    ]
    .concat();
    assert_eq!(
        heard_of(output),
        [
            words("I look at it."),
            called("nodes", None),
            ProgramSaid::Called(ToolCalled::Other("Bash".to_string())),
            words("Done."),
            answered("Done. Should I add a test?"),
        ]
    );
}

fn called(tool: &str, about: Option<&str>) -> ProgramSaid {
    ProgramSaid::Called(ToolCalled::OfTheCore {
        tool: tool.to_string(),
        about: about.map(str::to_string),
    })
}

/// A line that comes while the agent writes, as version 2.1.358 prints it.
fn partly(event: &Value) -> String {
    line(
        &json!({"type": "stream_event", "event": event, "parent_tool_use_id": null,
        "session_id": "s"}),
    )
}

fn begins(block: &Value) -> String {
    partly(&json!({"type": "content_block_start", "index": 0, "content_block": block}))
}

fn stops() -> String {
    partly(&json!({"type": "content_block_stop", "index": 0}))
}

fn goes_on(delta: &Value) -> String {
    partly(&json!({"type": "content_block_delta", "index": 0, "delta": delta}))
}

/// The text of `pieces`, as it is written. The whole of it comes right before the block stops.
fn says_in_pieces(pieces: &[&str]) -> String {
    let each = pieces
        .iter()
        .map(|piece| goes_on(&json!({"type": "text_delta", "text": piece})));
    let begins = begins(&json!({"type": "text", "text": ""}));
    [begins, each.collect(), says(&pieces.concat()), stops()].concat()
}

/// A call of `tool`, as it is written.
fn calls_in_pieces(tool: &str, input: &Value) -> String {
    let begins = begins(&json!({"type": "tool_use", "id": "t", "name": tool, "input": {}}));
    let part = goes_on(&json!({"type": "input_json_delta", "partial_json": "{\"fi"}));
    [begins, part, calls_with(tool, input), stops()].concat()
}

fn calls_with(tool: &str, input: &Value) -> String {
    line(&json!({"type": "assistant", "message": {"content": [
        {"type": "tool_use", "id": "t", "name": tool, "input": input}]}}))
}

fn piece(text: &str) -> ProgramSaid {
    ProgramSaid::Piece(text.to_string())
}

#[test]
fn what_it_does_is_told_as_it_does_it() {
    let output = [
        FIRST_MESSAGE.to_string(),
        partly(&json!({"type": "message_start", "message": {"content": []}})),
        says_in_pieces(&["I lo", "ok, né."]),
        calls_in_pieces(
            "mcp__sorcerer__read_node",
            &json!({"file": "src/clock.rs", "node": "1"}),
        ),
        partly(&json!({"type": "message_stop"})),
        says_in_pieces(&["Done."]),
    ]
    .concat();
    let expected = [
        ProgramSaid::BeginsToSpeak,
        piece("I lo"),
        piece("ok, né."),
        words("I look, né."),
        called("read_node", None),
        called("read_node", Some("src/clock.rs")),
        ProgramSaid::BeginsToSpeak,
        piece("Done."),
        words("Done."),
    ];

    let heard = heard_of(&output);
    assert_eq!(heard[..heard.len() - 1], expected);

    let room = room();
    room.starts("x").unwrap();
    for byte in output.as_bytes() {
        room.programs.prints(0, [*byte]);
    }
    assert_eq!(room.heard(), expected, "a byte at a time");
}

#[test]
fn a_thought_is_told_and_not_what_it_is() {
    let output = [
        begins(&json!({"type": "thinking", "thinking": ""})),
        goes_on(&json!({"type": "thinking_delta", "thinking": "secret"})),
        goes_on(&json!({"type": "signature_delta", "signature": "secret"})),
        stops(),
    ]
    .concat();
    let no_answer = failed(WhyFailed::NoAnswer);
    assert_eq!(heard_of(output), [ProgramSaid::Thinks, no_answer]);
}

/// A tool that is not the core's stops its task, so nobody waits for the whole call.
#[test]
fn another_tool_is_told_when_its_call_begins() {
    for (kind, tool) in [("tool_use", "Bash"), ("server_tool_use", "web_search")] {
        let output = begins(&json!({"type": kind, "id": "t", "name": tool, "input": {}}));
        let other = ProgramSaid::Called(ToolCalled::Other(tool.to_string()));
        assert_eq!(heard_of(output), [other, failed(WhyFailed::NoAnswer)]);
    }
}

#[test]
fn what_is_none_of_ours_or_not_known_tells_nothing() {
    let begun = json!({"type": "content_block_start", "index": 0,
        "content_block": {"type": "text", "text": ""}});
    let of_another = json!({"type": "stream_event", "event": begun, "parent_tool_use_id": "t"});
    let output = [
        calls_in_pieces("ToolSearch", &json!({"query": "x"})),
        line(&of_another),
        line(&json!({"type": "stream_event"})),
        line(&json!({"type": "stream_event", "event": [7]})),
        partly(&json!({"type": "content_block_start", "content_block": "text"})),
        begins(&json!({"type": "a_new_one"})),
        begins(&json!({"type": "tool_use", "name": 7})),
        goes_on(&json!({"type": "text_delta", "text": 7})),
        partly(&json!({"type": "ping"})),
    ]
    .concat();
    assert_eq!(heard_of(output), [failed(WhyFailed::NoAnswer)]);
}

/// What is heard to be called with `input`, in a program that sends no parts.
fn called_about(tool: &str, input: &Value) -> Option<String> {
    let heard = heard_of(calls_with(&format!("mcp__sorcerer__{tool}"), input));
    match heard.into_iter().next() {
        Some(ProgramSaid::Called(ToolCalled::OfTheCore { about, .. })) => about,
        other => panic!("{other:?}"),
    }
}

#[test]
fn what_a_call_is_about_is_a_name_and_never_code() {
    let all = json!({"file": "src/a.rs", "text": "fn secret() {}", "name": "now", "node": "1"});
    for tool in [
        "nodes",
        "read_node",
        "replace_node",
        "insert_node",
        "create_file",
        "save_file",
    ] {
        let about = called_about(tool, &all);
        assert_eq!(about.as_deref(), Some("src/a.rs"), "{tool}");
    }
    assert_eq!(called_about("find", &all).as_deref(), Some("now"));
    let sought = called_about("search", &json!({"text": "self.time"}));
    assert_eq!(sought.as_deref(), Some("self.time"));
    for input in [
        json!({"text": "fn secret() {}"}),
        json!({"file": 7}),
        json!([]),
    ] {
        assert_eq!(called_about("create_file", &input), None);
    }
}

#[test]
fn what_a_call_is_about_is_one_line_of_200_characters() {
    let long = "é".repeat(300);
    let about = called_about("nodes", &json!({"file": long})).unwrap();
    assert_eq!(about, "é".repeat(200));
    let about = called_about("nodes", &json!({"file": "src/\n\r\u{1b}\u{0}a.rs"}));
    assert_eq!(about.as_deref(), Some("src/a.rs"));
}

/// Such a tool runs at the service behind the program, which names its call in another way.
#[test]
fn a_tool_of_the_service_counts_as_another_tool() {
    let called = line(&json!({"type": "assistant", "message": {"content": [
        {"type": "server_tool_use", "id": "t", "name": "web_search", "input": {}}]}}));
    let other = ToolCalled::Other("web_search".to_string());
    let no_answer = failed(WhyFailed::NoAnswer);
    assert_eq!(heard_of(called), [ProgramSaid::Called(other), no_answer]);
}

#[test]
fn nothing_of_the_first_message_is_told() {
    assert_eq!(
        heard_of(FIRST_MESSAGE),
        [failed(WhyFailed::NoAnswer)],
        "and the end has no answer"
    );
}

#[test]
fn broken_and_long_lines_are_skipped() {
    let mut output = b"{\"type\":\"assis\n[]\n\n\xff\xfe\nnull\n7\n{\"type\":\"other\"}\n".to_vec();
    output.extend(calls(&"long".repeat(17 * 1024 * 1024 / 4)).into_bytes());
    output.extend(line(&json!({"type": "assistant", "message": 5})).into_bytes());
    output.extend(answers("Done.").into_bytes());
    assert_eq!(heard_of(output), [answered("Done.")]);
}

#[test]
fn a_line_in_three_pieces_is_one() {
    let room = room();
    room.starts("x").unwrap();
    let text = says("né");
    // The second cut is inside the two bytes of the é.
    let cut = text.find('é').unwrap() + 1;
    let (start, end) = text.as_bytes().split_at(cut);

    room.programs.prints(0, &start[..5]);
    room.programs.prints(0, &start[5..]);
    assert_eq!(room.heard(), []);
    room.programs.prints(0, end);
    assert_eq!(room.heard(), [words("né")]);
}

#[test]
fn the_last_of_several_results_counts_and_needs_no_line_end() {
    let output = format!("{}{}", answers("first"), answers("second").trim_end());
    assert_eq!(heard_of(output), [answered("second")]);
}

#[test]
fn an_end_without_a_result_is_no_answer() {
    let output = format!("{}{}", says("I beg"), r#"{"type":"result","is_err"#);
    assert_eq!(
        heard_of(output),
        [words("I beg"), failed(WhyFailed::NoAnswer)]
    );
}

/// The text beside a fault is the program's own, and may name an account: it is not told.
#[test]
fn each_fault_has_its_kind() {
    let kinds = [
        ("authentication_failed", WhyFailed::NotLoggedIn),
        ("rate_limit", WhyFailed::LimitReached),
        ("billing_error", WhyFailed::LimitReached),
        ("server_error", WhyFailed::ServiceFailed),
        ("a_new_one", WhyFailed::ServiceFailed),
    ];
    let error = json!({"type": "result", "subtype": "success", "is_error": true,
        "result": "person@example.org is not logged in"});
    for (word, kind) in kinds {
        let fault = json!({"type": "assistant", "error": word, "message": {"content": [
            {"type": "text", "text": "person@example.org is not logged in"}]}});
        let output = [line(&fault), line(&error)].concat();
        assert_eq!(heard_of(output), [failed(kind)], "{word}");
    }
    assert_eq!(heard_of(line(&error)), [failed(WhyFailed::ServiceFailed)]);
    let without_text = line(&json!({"type": "result", "is_error": false}));
    assert_eq!(heard_of(without_text), [failed(WhyFailed::ServiceFailed)]);
}

#[test]
fn a_program_that_is_not_there_is_not_heard() {
    let room = room();
    room.programs.refuse_the_next(NotStarted::NotFound);
    let refused = room.starts("x");
    assert_eq!(refused.err(), Some(NotStarted::NotFound));
    assert_eq!(room.heard(), []);
}

#[test]
fn one_that_is_stopped_ends_once() {
    let room = room();
    let program = room.starts("x").unwrap();
    stop_program(&program, StopHow::EndTheTurn);
    stop_program(&program, StopHow::AtOnce);
    room.programs.ends(0);
    assert_eq!(room.heard(), [failed(WhyFailed::NoAnswer)]);
    let stops = [StopHow::EndTheTurn, StopHow::AtOnce];
    assert_eq!(room.programs.stops(0), stops);
}

/// Nothing is run here: only the folders are looked at.
#[cfg(unix)]
#[test]
fn only_absolute_folders_of_the_path_count() {
    use std::ffi::OsString;
    use std::os::unix::fs::PermissionsExt;
    use std::path::{Path, PathBuf};

    use sorcerer_ide::agents::main::program_on_the_path;

    let folder = tempfile::TempDir::new().unwrap();
    let in_folder = |name: &str| folder.path().join(name);
    for name in ["is_a_folder/claude", "not_to_be_run", "first", "second"] {
        std::fs::create_dir_all(in_folder(name)).unwrap();
    }
    for (name, mode) in [
        ("not_to_be_run", 0o644),
        ("first", 0o755),
        ("second", 0o755),
    ] {
        let file = in_folder(name).join("claude");
        std::fs::write(&file, "").unwrap();
        std::fs::set_permissions(&file, PermissionsExt::from_mode(mode)).unwrap();
    }
    let path_of = |folders: &[PathBuf]| -> OsString { std::env::join_paths(folders).unwrap() };
    let without = ["missing", "is_a_folder", "not_to_be_run"].map(in_folder);
    assert_eq!(program_on_the_path(&path_of(&without), "claude"), None);

    let here = std::env::current_dir().unwrap();
    let up: PathBuf = here.components().skip(1).map(|_| "..").collect();
    let relative = up.join(in_folder("second").strip_prefix("/").unwrap());
    assert!(relative.join("claude").is_file());
    let mut folders = vec![PathBuf::new(), Path::new(".").to_path_buf(), relative];
    assert_eq!(program_on_the_path(&path_of(&folders), "claude"), None);

    folders.extend(without);
    folders.extend(["first", "second"].map(in_folder));
    let found = program_on_the_path(&path_of(&folders), "claude");
    assert_eq!(found, Some(in_folder("first").join("claude")));
}
