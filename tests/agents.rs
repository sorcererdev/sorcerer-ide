//! `agents`: the sessions connected now, and what each may call. The clock is moved by hand.

mod support;

use std::collections::BTreeSet;
use std::sync::Arc;
use std::time::Duration;

use sorcerer_ide::agents::commands::close_session::{CloseSessionRequest, close_session};
use sorcerer_ide::agents::commands::name_client::{NameClientRequest, name_client};
use sorcerer_ide::agents::commands::open_session::{OpenSessionRequest, open_session};
use sorcerer_ide::agents::main::Agents;
use sorcerer_ide::agents::queries::may_call::{MayCallRequest, may_call};
use sorcerer_ide::agents::queries::name_of_session::name_of_session;
use sorcerer_ide::agents::queries::sessions::sessions;
use sorcerer_ide::agents::{Client, Grant, Permission};
use sorcerer_ide::workspace::SessionNumber;
use support::MovedClock;

fn agents_on(clock: &Arc<MovedClock>) -> Agents {
    Agents::in_memory(Arc::clone(clock) as Arc<_>)
}

fn open_with(agents: &Agents, tools: &[&str]) -> SessionNumber {
    let may_call = Grant::of(tools.iter().copied());
    open_session(agents, &OpenSessionRequest { may_call })
}

fn open_any(agents: &Agents) -> SessionNumber {
    open_with(agents, &[])
}

fn numbers(agents: &Agents) -> Vec<u64> {
    sessions(agents)
        .iter()
        .map(|session| session.number.get())
        .collect()
}

fn may(agents: &Agents, session: SessionNumber, tool: &str) -> Permission {
    may_call(agents, &MayCallRequest { session, tool })
}

#[test]
fn numbers_are_given_in_order_and_never_reused() {
    let clock = Arc::new(MovedClock::at_seconds(1_000));
    let agents = agents_on(&clock);

    let first = open_any(&agents);
    let second = open_any(&agents);
    close_session(&agents, &CloseSessionRequest { session: second });
    let third = open_any(&agents);

    assert_eq!((first.get(), second.get(), third.get()), (1, 2, 3));
}

#[test]
fn close_removes_one() {
    let clock = Arc::new(MovedClock::at_seconds(1_000));
    let agents = agents_on(&clock);
    let first = open_any(&agents);
    let second = open_any(&agents);
    assert_eq!(numbers(&agents), vec![1, 2]);

    close_session(&agents, &CloseSessionRequest { session: first });

    assert_eq!(numbers(&agents), vec![2]);
    // Closing a session that is not connected, or naming one, does nothing.
    close_session(&agents, &CloseSessionRequest { session: first });
    let client = Client::cleaned("claude-code", "2.1");
    name_client(
        &agents,
        &NameClientRequest {
            session: first,
            client,
        },
    );
    assert_eq!(numbers(&agents), vec![second.get()]);
}

#[test]
fn seconds_connected_come_from_the_clock() {
    let clock = Arc::new(MovedClock::at_seconds(1_000));
    let agents = agents_on(&clock);
    open_any(&agents);

    clock.forward(185);
    assert_eq!(sessions(&agents)[0].connected_for, Duration::from_secs(185));

    clock.back(500);
    assert_eq!(sessions(&agents)[0].connected_for, Duration::ZERO);
}

#[test]
fn a_session_is_not_named_until_its_client_says_so() {
    let clock = Arc::new(MovedClock::at_seconds(1_000));
    let agents = agents_on(&clock);
    let session = open_any(&agents);
    assert_eq!(sessions(&agents)[0].client, None);

    let client = Client::cleaned("claude-code", "2.1.337");
    name_client(
        &agents,
        &NameClientRequest {
            session,
            client: client.clone(),
        },
    );

    assert_eq!(sessions(&agents)[0].client, Some(client));
}

#[test]
fn a_client_s_name_is_cleaned() {
    let dirty = Client::cleaned("claude\u{1b}[31m-code", "2.1.337");
    assert_eq!(dirty.name(), "claude31m-code");
    assert_eq!(dirty.version(), "2.1.337");

    let long = Client::cleaned(&"a".repeat(100), &"1".repeat(100));
    assert_eq!(long.name().chars().count(), 64);
    assert_eq!(long.version().chars().count(), 64);

    assert_eq!(Client::cleaned("a b\n", "1_0").version(), "10");
    assert_eq!(Client::cleaned("a b\n", "1_0").name(), "a b");
}

#[test]
fn a_session_may_call_only_what_it_was_given() {
    let clock = Arc::new(MovedClock::at_seconds(1_000));
    let agents = agents_on(&clock);
    let session = open_with(&agents, &["nodes", "read_node"]);

    assert_eq!(may(&agents, session, "nodes"), Permission::Allowed);
    assert_eq!(may(&agents, session, "read_node"), Permission::Allowed);
    assert_eq!(may(&agents, session, "replace_node"), Permission::Refused);
}

#[test]
fn a_closed_session_may_call_nothing() {
    let clock = Arc::new(MovedClock::at_seconds(1_000));
    let agents = agents_on(&clock);
    let session = open_with(&agents, &["nodes"]);
    close_session(&agents, &CloseSessionRequest { session });

    assert_eq!(may(&agents, session, "nodes"), Permission::Refused);
    let never_opened = SessionNumber::FIRST.next().next();
    assert_eq!(may(&agents, never_opened, "nodes"), Permission::Refused);
}

#[test]
fn a_closed_session_keeps_its_name() {
    let clock = Arc::new(MovedClock::at_seconds(1_000));
    let agents = agents_on(&clock);
    let named = open_with(&agents, &["nodes"]);
    let never_named = open_any(&agents);
    let client = Client::cleaned("claude-code", "2.1");
    name_client(
        &agents,
        &NameClientRequest {
            session: named,
            client,
        },
    );
    for session in [named, never_named] {
        close_session(&agents, &CloseSessionRequest { session });
    }

    assert_eq!(
        name_of_session(&agents, named).as_deref(),
        Some("claude-code 2.1")
    );
    assert_eq!(name_of_session(&agents, never_named), None);
    assert!(sessions(&agents).is_empty());
    assert_eq!(may(&agents, named, "nodes"), Permission::Refused);
}

#[test]
fn a_grant_is_a_set_of_names() {
    let grant = Grant::of(["nodes", "nodes", "save_file"]);
    let names: BTreeSet<&str> = ["nodes", "save_file"].into();
    assert_eq!(grant, Grant::of(names));
}

#[test]
fn cleaning_keeps_letters_of_any_script() {
    let client = Client::cleaned("caf\u{e9}", "\u{65e5}\u{672c}1");
    assert_eq!(client.name(), "caf\u{e9}");
    assert_eq!(client.version(), "\u{65e5}\u{672c}1");
}
