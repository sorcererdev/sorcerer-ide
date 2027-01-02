//! The tasks on the wire: giving, stopping and forgetting one, what every window is told, and that nothing private is in
//! any of it. The test itself does what the thread of the program does, and writes what the programs print.

mod support;

use serde_json::{Value, json};
use sorcerer_ide::agents::NotStarted;
use sorcerer_ide::protocol::commands::answer::answer;
use sorcerer_ide::protocol::commands::ask::ask;
use sorcerer_ide::protocol::commands::push_tasks::push_tasks;
use sorcerer_ide::protocol::messages::{
    Answer, Message, Push, Reply, Request, WireBlock, WirePlace, WireRefusal, WireReviewGroup,
    WireTask,
};
use sorcerer_ide::tasks::commands::stop_every_task::stop_every_task;
use sorcerer_ide::workspace::commands::replace_node::{ReplaceNodeRequest, replace_node};
use sorcerer_ide::workspace::{Author, FilePath, SessionNumber};
use support::lines_of_nodes::{NodesRequest, nodes};
use support::task_core::{answers, calls, connects, says, ticket_of};
use support::watched_core::{WatchedCore, next};
use support::{A_PATH, NOW_COMMENTED, VERSION_A, held};

const NODES: &str = "mcp__sorcerer__nodes";

/// A core whose document `main` has the whole of version A as block 1.
fn with_version_a() -> (WatchedCore, WireBlock) {
    let core = WatchedCore::in_memory();
    let document = "main".to_string();
    answer(
        &core.protocol,
        Request::Watch {
            document,
            progress: true,
        },
    );
    let the_file = Request::Nodes {
        file: A_PATH.to_string(),
        kind: Some("file".to_string()),
        lines: None,
    };
    let Reply::Ok(Answer::Nodes(found)) = answer(&core.protocol, the_file) else {
        panic!("the file has a node");
    };
    let add = Request::AddBlock {
        document: "main".to_string(),
        file: A_PATH.to_string(),
        node: Some(found[0].node.clone()),
        at: None,
        place: WirePlace::Bottom,
    };
    match answer(&core.protocol, add) {
        Reply::Ok(Answer::BlockAdded { block, .. }) => (core, block),
        other => panic!("expected the block, got {other:?}"),
    }
}

/// `instruction`, given with the cursor in `now`.
fn give(block: &WireBlock, instruction: &str) -> Request {
    let at = VERSION_A.find("self.time\n").unwrap();
    Request::GiveTask {
        document: "main".to_string(),
        block: block.number,
        version: block.version.clone(),
        last_change: block.last_change,
        finding: block.finding,
        range: (at, at),
        instruction: instruction.to_string(),
    }
}

fn given(core: &WatchedCore, request: Request) -> WireTask {
    match answer(&core.protocol, request) {
        Reply::Ok(Answer::TaskGiven { task }) => task,
        other => panic!("expected a task, got {other:?}"),
    }
}

fn refused(core: &WatchedCore, request: Request) -> WireRefusal {
    match answer(&core.protocol, request) {
        Reply::Refused(refusal) => refusal,
        other => panic!("expected a refusal, got {other:?}"),
    }
}

/// What is told of the tasks next: how many are at work, and all of them.
fn told(message: Message) -> (usize, Vec<WireTask>) {
    match message {
        Message::Push(Push::Tasks { working, tasks }) => (working, tasks),
        other => panic!("expected the tasks, got {other:?}"),
    }
}

/// The agent of the first task puts a comment in `now`, as `session`.
fn comments_now(core: &WatchedCore, session: SessionNumber) {
    let listed = NodesRequest {
        file: FilePath::new(A_PATH).unwrap(),
        kind: Some("function_item".to_string()),
        lines: Some((35, 37)),
    };
    let node = nodes(&core.workspace, &listed).unwrap()[0].id;
    let request = ReplaceNodeRequest {
        file: listed.file,
        node: held(node),
        text: NOW_COMMENTED.to_string(),
        author: Author::Session(session),
    };
    replace_node(&core.workspace, &request).unwrap();
    core.pass_on();
}

fn groups(core: &WatchedCore) -> Vec<WireReviewGroup> {
    match answer(&core.protocol, Request::ToReview) {
        Reply::Ok(Answer::ToReview { groups }) => groups,
        other => panic!("expected what is to review, got {other:?}"),
    }
}

#[test]
fn giving_a_task_is_answered_and_pushed() {
    let (core, block) = with_version_a();
    core.while_serving(|| {
        let watched = core.watching("main");
        let elsewhere = core.watching("notes");
        ask(&watched, &give(&block, "make now monotonic")).unwrap();
        let Message::Reply(Reply::Ok(Answer::TaskGiven { task })) = next(&watched) else {
            panic!("the task was not given");
        };
        // Its block is the first of the notes.
        assert!(matches!(
            next(&elsewhere),
            Message::Push(Push::BlocksChanged { .. })
        ));
        push_tasks(&core.protocol);
        assert_eq!(told(next(&watched)), (1, vec![task.clone()]));
        assert_eq!(told(next(&elsewhere)), (1, vec![task]));

        core.programs.prints(0, calls(NODES) + &answers("Done."));
        core.programs.ends(0);
        push_tasks(&core.protocol);
        let (working, tasks) = told(next(&watched));
        assert_eq!((working, tasks[0].state.as_str()), (0, "failed"));
    });
}

#[test]
fn a_task_in_json() {
    let (core, block) = with_version_a();
    let asked = json!({"ask": "give_task", "document": "main", "block": 1, "version": block.version,
        "last_change": 0, "range": [1_037, 1_037], "instruction": "make now monotonic"});
    let request = serde_json::from_value(asked).unwrap();
    let task = given(&core, request);
    let session = connects(&core.agents, ticket_of(&core.programs, 0)).unwrap();
    core.programs.prints(0, says("Hm.") + &calls(NODES));

    let expected = |state: &str, doing: Value, tool: Value, words: &str, session: Value| {
        json!({"number": 1, "title": "make now monotonic", "file": A_PATH, "lines": [35, 37],
            "instruction": "make now monotonic", "given_at": 0, "state": state, "tool": tool,
            "doing": doing, "why": null, "words": words, "session": session, "noted": true,
            "in_block": 1})
    };
    let reply = Reply::Ok(Answer::TaskGiven { task });
    let thinks = json!({"is": "thinks"});
    let starting = expected("starting", thinks, Value::Null, "", Value::Null);
    let in_json = json!({"ok": {"task_given": {"task": starting}}});
    assert_eq!(serde_json::to_value(reply).unwrap(), in_json);

    let push = core.while_serving(|| next_after_a_watch(&core));
    let calls_it = json!({"is": "calls", "tool": "nodes"});
    let session = json!(session.get());
    let working = expected("working", calls_it, json!("nodes"), "Hm.", session);
    let in_json = json!({"push": "tasks", "working": 1, "tasks": [working]});
    assert_eq!(serde_json::to_value(push).unwrap(), in_json);
}

/// What the program of a task may call, by the names on its command line.
fn may_change_files(core: &WatchedCore, program: usize) -> bool {
    let arguments = core.programs.started()[program].arguments.join(" ");
    arguments.contains("replace_node")
}

#[test]
fn a_task_is_a_change_and_a_question_only_reads() {
    let (core, block) = with_version_a();
    for ask in ["give_task", "ask_question"] {
        let asked = json!({"ask": ask, "document": "main", "block": 1, "version": block.version,
            "last_change": 0, "range": [1_037, 1_037], "instruction": "why now"});
        given(&core, serde_json::from_value(asked).unwrap());
    }

    assert!(may_change_files(&core, 0));
    assert!(!may_change_files(&core, 1));
}

/// The words are other than those of `give_task`, so a core from before the questions refuses it.
#[test]
fn a_question_in_json() {
    let question = Request::AskQuestion {
        document: "main".to_string(),
        block: 1,
        version: "5613ed51".to_string(),
        last_change: 0,
        finding: 0,
        range: (44, 44),
        instruction: "why now".to_string(),
    };
    let in_json = json!({"ask": "ask_question", "document": "main", "block": 1,
        "version": "5613ed51", "last_change": 0, "finding": 0, "range": [44, 44],
        "instruction": "why now"});
    assert_eq!(serde_json::to_value(question).unwrap(), in_json);
}

/// The task as a window reads it that was installed before one could be given at no code. It needs a file and two lines.
#[derive(Debug, serde::Deserialize)]
struct TaskToAnOlderWindow {
    file: String,
    lines: (usize, usize),
}

/// The words are other than those of `give_task`, so a core from before them refuses it. An older window has to read the
/// whole list of the tasks all the same, with this one in it.
#[test]
fn a_task_at_no_code_in_json() {
    let (core, block) = with_version_a();
    given(&core, give(&block, "x"));
    for (program, asked) in [(1, "a_change"), (2, "an_answer")] {
        let asked = json!({"ask": "give_at_no_code", "asked": asked, "instruction": "show me it"});
        let task = given(&core, serde_json::from_value(asked).unwrap());
        assert_eq!((task.file.as_str(), task.lines), ("", (0, 0)));
        assert_eq!(may_change_files(&core, program), program == 1);
    }

    let push = core.while_serving(|| next_after_a_watch(&core));
    let in_json = serde_json::to_value(push).unwrap();
    let tasks: Vec<TaskToAnOlderWindow> = serde_json::from_value(in_json["tasks"].clone()).unwrap();
    assert_eq!(tasks.len(), 3);
    assert_eq!((tasks[0].file.as_str(), tasks[0].lines), (A_PATH, (35, 37)));
    assert_eq!((tasks[2].file.as_str(), tasks[2].lines), ("", (0, 0)));
}

fn next_after_a_watch(core: &WatchedCore) -> Message {
    next(&core.watching("main"))
}

#[test]
fn a_new_window_is_told_of_the_tasks() {
    let (core, block) = with_version_a();
    let task = given(&core, give(&block, "x"));
    core.while_serving(|| {
        let (working, tasks) = told(next_after_a_watch(&core));
        assert_eq!((working, tasks), (1, vec![task]));
    });
}

#[test]
fn a_task_is_stopped_and_forgotten() {
    let (core, block) = with_version_a();
    core.programs.run_on_when_stopped();
    given(&core, give(&block, "x"));

    let stop = Request::StopTask { task: 1 };
    let forget = Request::ForgetTask { task: 1 };
    let stopping = Reply::Ok(Answer::TaskStopping);
    assert_eq!(answer(&core.protocol, stop.clone()), stopping);
    let refusal = refused(&core, forget.clone());
    assert_eq!(refusal.reason, "task_still_working");
    assert_eq!(refusal.text, "the task is still working");

    core.programs.ends(0);
    let forgotten = Reply::Ok(Answer::TaskForgotten);
    assert_eq!(answer(&core.protocol, forget.clone()), forgotten);
    assert_eq!(refused(&core, forget).reason, "no_such_task");
    assert_eq!(refused(&core, stop).reason, "no_such_task");
}

#[test]
fn each_refusal_has_its_reason() {
    let (core, block) = with_version_a();
    let reason = |request: Request| refused(&core, request).reason;

    assert_eq!(reason(give(&block, " \n")), "bad_instruction");
    for (why, expected) in [
        (NotStarted::NotFound, "program_not_found"),
        (NotStarted::Failed, "program_not_started"),
        (NotStarted::NotOnThisSystem, "not_on_this_system"),
    ] {
        core.programs.refuse_the_next(why);
        assert_eq!(reason(give(&block, "x")), expected);
    }
    let no_block = WireBlock {
        number: 9,
        ..block.clone()
    };
    assert_eq!(reason(give(&no_block, "x")), "no_such_block");
    let no_version = WireBlock {
        version: "zz".to_string(),
        ..block.clone()
    };
    assert_eq!(reason(give(&no_version, "x")), "bad_node");

    for _ in 0..4 {
        given(&core, give(&block, "x"));
    }
    assert_eq!(reason(give(&block, "x")), "too_many_tasks");
    stop_every_task(&core.tasks);
    assert_eq!(reason(give(&block, "x")), "closing");
}

/// A place outside the block is refused as one of a typed edit is.
#[test]
fn a_place_outside_the_block_is_refused() {
    let (core, block) = with_version_a();
    let end = VERSION_A.len();
    for place in [(end + 1, end + 1), (0, end + 1), (5, 4), (usize::MAX, 0)] {
        let mut request = give(&block, "x");
        if let Request::GiveTask { range, .. } = &mut request {
            *range = place;
        }
        let refusal = refused(&core, request);
        assert!(!refusal.text.is_empty(), "{place:?}");
    }
    assert_eq!(core.programs.started(), []);
}

#[test]
fn a_group_has_its_task() {
    let (core, block) = with_version_a();
    given(&core, give(&block, "x"));
    let session = connects(&core.agents, ticket_of(&core.programs, 0)).unwrap();
    comments_now(&core, session);
    assert_eq!(groups(&core)[0].task, None, "nothing was heard of it yet");

    core.programs.prints(0, answers("Done."));
    core.programs.ends(0);
    let listed = groups(&core);
    assert_eq!((listed.len(), listed[0].task), (1, Some(1)));
    let name = listed[0].by[0].client.as_deref();
    assert_eq!(name, Some("task 1  x"));

    answer(&core.protocol, Request::ForgetTask { task: 1 });
    let listed = groups(&core);
    assert_eq!((listed.len(), listed[0].task), (1, None));
}

/// An agent of the person's own terminal is of no task, and neither is a group of two agents.
#[test]
fn a_group_of_another_agent_has_no_task() {
    let (core, block) = with_version_a();
    given(&core, give(&block, "x"));
    let session = connects(&core.agents, ticket_of(&core.programs, 0)).unwrap();
    core.programs.prints(0, calls(NODES));
    let other = session.next();
    comments_now(&core, other);
    assert_eq!(groups(&core)[0].task, None);
}

/// The first never connected. The second is connected still.
#[test]
fn an_end_with_no_answer_says_what_is_known_of_the_tools() {
    let (core, block) = with_version_a();
    for _ in 0..2 {
        given(&core, give(&block, "x"));
    }
    connects(&core.agents, ticket_of(&core.programs, 1)).unwrap();
    core.programs.ends(0);
    core.programs.ends(1);

    let (_, tasks) = told(core.while_serving(|| next_after_a_watch(&core)));
    let why = tasks.iter().map(|task| task.why.as_deref().unwrap());
    let expected = [
        "the agent lost, or never had, the tools of the core",
        "claude ended with no answer",
    ];
    assert_eq!(why.collect::<Vec<_>>(), expected);
}

#[test]
fn a_refused_stop_stops_no_task() {
    let (core, block) = with_version_a();
    given(&core, give(&block, "x"));
    let session = connects(&core.agents, ticket_of(&core.programs, 0)).unwrap();
    comments_now(&core, session);
    let stop = Request::Stop { discard: false };
    assert_eq!(refused(&core, stop).reason, "unsaved");
    assert_eq!(core.programs.stops(0), []);
}

/// The program prints a folder, an account and its ticket, in the places where it may say them, and then fails.
#[test]
fn the_messages_have_nothing_private() {
    let (core, block) = with_version_a();
    let mut said = Vec::new();
    let mut hear = |reply: Reply| said.push(serde_json::to_string(&reply).unwrap());
    let ticket = {
        hear(answer(&core.protocol, give(&block, "x")));
        ticket_of(&core.programs, 0).digits().to_string()
    };
    let conversation = core.programs.started()[0]
        .arguments
        .iter()
        .skip_while(|argument| *argument != "--session-id")
        .nth(1)
        .unwrap()
        .clone();
    let private = format!("/home/somebody someone@example.com {ticket}");
    let first = json!({"type": "system", "subtype": "init", "cwd": private, "session_id": private});
    let fault = json!({"type": "assistant", "error": "authentication_failed",
        "message": {"content": [{"type": "text", "text": private}]}});
    let last = json!({"type": "result", "is_error": true, "result": private});
    core.programs
        .prints(0, format!("{first}\n{fault}\n{last}\n"));
    core.programs.ends(0);

    hear(answer(&core.protocol, Request::Sessions));
    let watch = Request::DocumentText {
        document: "main".to_string(),
    };
    hear(answer(&core.protocol, watch));
    let push = core.while_serving(|| next_after_a_watch(&core));
    let (_, tasks) = told(push.clone());
    let why = tasks[0].why.as_deref();
    assert_eq!(why, Some("not logged in: run claude in a terminal"));
    said.push(serde_json::to_string(&push).unwrap());
    for word in ["/home", "somebody", "example.com", &ticket, &conversation] {
        assert!(said.iter().all(|text| !text.contains(word)), "{word}");
    }
}
