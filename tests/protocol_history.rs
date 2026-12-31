//! The history over the wire: what is asked, what is answered, the words of a refusal, and what the command line prints.

mod support;

use std::sync::Arc;

use sorcerer_ide::cli::queries::reply_text::reply_text;
use sorcerer_ide::kernel::hash::Hash;
use sorcerer_ide::protocol::commands::answer::answer;
use sorcerer_ide::protocol::main::Protocol;
use sorcerer_ide::protocol::messages::{
    Answer, Reply, Request, WireHistory, WireLineIs, WireVersion, WireVersionLine, WireWas,
};
use support::definitions_over::definitions_over;
use support::history_core::{HistoryCore, PERSON};
use support::review_over::review_over;
use support::tasks_over::tasks_over;

const A: &str = "src/a.rs";
const ONE: &str = "fn one() {\n    1;\n}\n";

/// A core in memory in which `fn one` was saved once, at 1,000 seconds, and typed in since. It is 1,185 now.
fn with_a_save_and_a_key() -> HistoryCore {
    let core = HistoryCore::over(&[(A, ONE)]);
    core.writes(PERSON, A, &ONE.replace("1;", "10;"));
    core.saves(A);
    core.has_the_line_kept();
    core.writes(PERSON, A, &ONE.replace("1;", "100;"));
    core.clock.forward(185);
    core
}

fn without_a_history(core: &HistoryCore) -> Protocol {
    Protocol::in_memory(
        Arc::clone(&core.workspace),
        Arc::clone(&core.agents),
        Arc::clone(&core.documents),
        definitions_over(&core.workspace),
        review_over(&core.workspace, &core.agents, &core.documents),
        tasks_over(&core.agents, &core.documents),
    )
}

fn protocol_over(core: &HistoryCore) -> Protocol {
    without_a_history(core).with_the_history(Arc::clone(&core.history))
}

/// The answer to a request that is written as JSON.
fn asked(protocol: &Protocol, line: &str) -> Reply {
    answer(protocol, serde_json::from_str(line).unwrap())
}

const AT_LINE_2: &str = r#"{"ask":"history_of_line","file":"src/a.rs","line":2,"most":100}"#;

fn history_of(protocol: &Protocol) -> WireHistory {
    match asked(protocol, AT_LINE_2) {
        Reply::Ok(Answer::History(history)) => *history,
        other => panic!("expected the versions, got {other:?}"),
    }
}

fn reason_of(reply: Reply) -> String {
    match reply {
        Reply::Refused(refusal) => refusal.reason,
        other => panic!("expected a refusal, got {other:?}"),
    }
}

#[test]
fn the_versions_are_given_with_their_times_and_who_and_how() {
    let core = with_a_save_and_a_key();

    let history = history_of(&protocol_over(&core));

    let line = serde_json::to_string(&history).unwrap();
    let id = |number: u8| format!("{number:064x}");
    let seen = Hash::of(&["fn one() {\n    100;\n}".as_bytes()]);
    let expected = format!(
        r#"{{"file":"src/a.rs","name":"one","kind":"function","seen":"{seen}","asked_at":1185,"now":{{"unsaved":true,"changed":[1,1]}},"versions":[{{"id":"{}","at":1000,"by":"Ann","how":"saved","changed":[1,1],"guess":false,"gone":false}},{{"id":"{}","at":1000,"how":"there when the history began","guess":false,"gone":false}}],"more":false}}"#,
        id(4),
        id(2)
    );
    assert_eq!(line, expected);
    assert_eq!(serde_json::from_str::<WireHistory>(&line).unwrap(), history);
}

#[test]
fn the_lines_of_a_version_are_given_by_its_id() {
    let core = with_a_save_and_a_key();
    let protocol = protocol_over(&core);
    let version = history_of(&protocol).versions[0].id.clone();

    let reply = answer(&protocol, Request::VersionLines { version });

    let Reply::Ok(Answer::VersionLines { lines, more }) = &reply else {
        panic!("expected the lines, got {reply:?}");
    };
    assert_eq!((lines.len(), *more), (4, 0));
    let printed = reply_text(&reply).text;
    assert_eq!(printed, "  fn one() {\n-     1;\n+     10;\n  }");
}

#[test]
fn a_version_that_is_not_there_is_refused() {
    let core = with_a_save_and_a_key();
    let protocol = protocol_over(&core);

    for version in ["9f".repeat(32), "no number".to_string()] {
        let refused = answer(&protocol, Request::VersionLines { version });
        assert_eq!(reason_of(refused), "no_such_version");
    }
}

#[test]
fn a_place_that_is_not_there_is_refused() {
    let core = with_a_save_and_a_key();
    let protocol = protocol_over(&core);

    let no_line = AT_LINE_2.replace(":2", ":99");
    assert_eq!(reason_of(asked(&protocol, &no_line)), "no_such_line");
    let no_block = r#"{"ask":"history","document":"main","block":7,"version":"f5742195","last_change":0,"byte":4,"most":9}"#;
    assert_eq!(reason_of(asked(&protocol, no_block)), "no_such_block");
}

/// The whole file is shown in block 1. Gives the JSON that asks for `id` at `fn one`, by a person who read `seen`.
fn bringing_back(protocol: &Protocol, seen: &str, id: &str) -> String {
    let add = r#"{"ask":"add_block","document":"main","file":"src/a.rs","place":"top"}"#;
    asked(protocol, add);
    let Reply::Ok(Answer::Document(document)) =
        asked(protocol, r#"{"ask":"document_text","document":"main"}"#)
    else {
        panic!("expected the document");
    };
    let block = &document.blocks[0];
    format!(
        r#"{{"ask":"bring_back","document":"main","block":{},"version":"{}","last_change":{},"byte":4,"seen":"{seen}","id":"{id}"}}"#,
        block.number, block.version, block.last_change
    )
}

#[test]
fn a_version_is_brought_back_and_the_reply_says_where_it_is() {
    let core = with_a_save_and_a_key();
    let protocol = protocol_over(&core);
    let history = history_of(&protocol);
    let ask = bringing_back(&protocol, &history.seen, &history.versions[1].id);

    let reply = asked(&protocol, &ask);

    let Reply::Ok(Answer::BroughtBack {
        file,
        line,
        group,
        changes,
    }) = &reply
    else {
        panic!("expected the text back, got {reply:?}");
    };
    assert_eq!((file.as_str(), *line, *group), (A, 1, Some(1)));
    assert_eq!(changes.len(), 1);
    assert_eq!(core.text(A), ONE);
    assert_eq!(reply_text(&reply).text, "brought back at src/a.rs:1");
    let again = serde_json::to_string(&reply).unwrap();
    assert_eq!(serde_json::from_str::<Reply>(&again).unwrap(), reply);
}

#[test]
fn what_cannot_be_brought_back_is_refused_with_its_reason() {
    let core = with_a_save_and_a_key();
    let protocol = protocol_over(&core);
    let history = history_of(&protocol);
    let (seen, id) = (history.seen.as_str(), history.versions[1].id.as_str());
    let typed = core.text(A);

    for (seen, id, reason) in [
        ("9f".repeat(16).as_str(), id, "changed_since_read"),
        ("", id, "changed_since_read"),
        (seen, "9f", "no_such_version"),
        (seen, "9f".repeat(32).as_str(), "no_such_version"),
    ] {
        let ask = bringing_back(&protocol, seen, id);
        assert_eq!(reason_of(asked(&protocol, &ask)), reason);
    }
    let ask = bringing_back(&protocol, seen, id);
    core.disk.ignore(A);
    assert_eq!(reason_of(asked(&protocol, &ask)), "never_kept");
    assert_eq!(core.text(A), typed);
}

#[test]
fn a_core_without_a_history_says_so() {
    let core = with_a_save_and_a_key();
    let refused = asked(&without_a_history(&core), AT_LINE_2);
    assert_eq!(reason_of(refused), "no_history");
}

#[test]
fn the_command_line_prints_each_version_on_a_line() {
    let core = with_a_save_and_a_key();
    let history = history_of(&protocol_over(&core));

    let printed = reply_text(&Reply::Ok(Answer::History(Box::new(history)))).text;

    let expected = "function one of src/a.rs\n  \
         not saved yet  +1 -1\n  \
         3 minutes ago  Ann  saved  +1 -1\n  \
         3 minutes ago  there when the history began";
    assert_eq!(printed, expected);
}

#[test]
fn the_command_line_says_what_is_not_as_usual() {
    let version = WireVersion {
        id: "9f".repeat(32),
        at: 1_000,
        by: None,
        how: "in a commit".to_string(),
        changed: None,
        was: Some(WireWas {
            file: "src/b.rs".to_string(),
            name: "now".to_string(),
        }),
        guess: true,
        gone: true,
    };
    let history = WireHistory {
        file: A.to_string(),
        name: String::new(),
        kind: String::new(),
        seen: String::new(),
        asked_at: 1_000 + 86_400,
        now: None,
        versions: vec![version],
        more: true,
        why: Some("the history is not kept now: the disk is full".to_string()),
    };

    let printed = reply_text(&Reply::Ok(Answer::History(Box::new(history)))).text;

    let expected = "src/a.rs\n  \
         the history is not kept now: the disk is full\n  \
         1 day ago  in a commit  deleted  was now of src/b.rs  a guess\n\
         there are older ones";
    assert_eq!(printed, expected);
}

#[test]
fn the_command_line_says_how_many_lines_are_left_out() {
    let line = WireVersionLine {
        is: WireLineIs::New,
        text: "one".to_string(),
    };
    let lines = Reply::Ok(Answer::VersionLines {
        lines: vec![line],
        more: 7,
    });
    assert_eq!(reply_text(&lines).text, "+ one\nand 7 more lines");
}
