//! `agents`: the sessions connected now, and what each may call. The clock is moved by hand.

mod support;

use std::collections::BTreeSet;
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use sorcerer_ide::agents::commands::claim_session::{ClaimSessionRequest, claim_session};
use sorcerer_ide::agents::commands::close_session::{CloseSessionRequest, close_session};
use sorcerer_ide::agents::commands::expect_no_more::expect_no_more;
use sorcerer_ide::agents::commands::expect_session::expect_session;
use sorcerer_ide::agents::commands::name_client::{NameClientRequest, name_client};
use sorcerer_ide::agents::commands::open_session::{OpenSessionRequest, open_session};
use sorcerer_ide::agents::main::Agents;
use sorcerer_ide::agents::queries::may_call::{MayCallRequest, may_call};
use sorcerer_ide::agents::queries::name_of_session::name_of_session;
use sorcerer_ide::agents::queries::session_of_ticket::session_of_ticket;
use sorcerer_ide::agents::queries::sessions::sessions;
use sorcerer_ide::agents::queries::who_is_session::who_is_session;
use sorcerer_ide::agents::{Claimed, Client, Grant, Permission, Ticket};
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

fn claims(agents: &Agents, session: SessionNumber, ticket: &Ticket) -> Claimed {
    let ticket = ticket.clone();
    claim_session(agents, &ClaimSessionRequest { session, ticket })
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
fn a_ticket_is_good_for_one_session() {
    let agents = agents_on(&Arc::new(MovedClock::at_seconds(1_000)));
    let ticket = expect_session(&agents, "task 2  don't touch `now`");
    let [of_the_task, other] = [open_any(&agents), open_any(&agents)];

    assert_eq!(session_of_ticket(&agents, &ticket), None);
    assert_eq!(claims(&agents, of_the_task, &ticket), Claimed::Yes);
    assert_eq!(claims(&agents, other, &ticket), Claimed::No);
    assert_eq!(session_of_ticket(&agents, &ticket), Some(of_the_task));
    assert_eq!(name_of_session(&agents, other), None);

    // Its client says what it is only later, and the name stays that of the task.
    let client = Client::cleaned("claude-code", "2.1");
    let session = of_the_task;
    name_client(&agents, &NameClientRequest { session, client });
    let name = name_of_session(&agents, of_the_task);
    assert_eq!(name.as_deref(), Some("task 2  don't touch `now`"));
}

#[test]
fn a_ticket_that_is_not_given_out_is_good_for_nothing() {
    let agents = agents_on(&Arc::new(MovedClock::at_seconds(1_000)));
    let session = open_any(&agents);
    let withdrawn = expect_session(&agents, "task 1");
    expect_no_more(&agents, &withdrawn);
    let made_up = Ticket::read(&"f".repeat(32)).unwrap();
    for ticket in [withdrawn, made_up] {
        assert_eq!(claims(&agents, session, &ticket), Claimed::No);
    }

    let good = expect_session(&agents, "task 2");
    let gone = open_any(&agents);
    close_session(&agents, &CloseSessionRequest { session: gone });
    assert_eq!(claims(&agents, gone, &good), Claimed::No);
    assert_eq!(claims(&agents, session, &good), Claimed::Yes);
    expect_no_more(&agents, &good);
    assert_eq!(session_of_ticket(&agents, &good), None);
    assert_eq!(name_of_session(&agents, session).as_deref(), Some("task 2"));
}

#[test]
fn two_claims_at_once_give_one_session() {
    let agents = &agents_on(&Arc::new(MovedClock::at_seconds(1_000)));
    for _ in 0..50 {
        let ticket = &expect_session(agents, "task 1");
        let both = [open_any(agents), open_any(agents)];
        let claimed = std::thread::scope(|scope| {
            both.map(|session| scope.spawn(move || claims(agents, session, ticket)))
                .map(|claim| claim.join().unwrap())
        });
        let taken = claimed.iter().filter(|claim| **claim == Claimed::Yes);
        assert_eq!(taken.count(), 1);
    }
}

#[test]
fn a_ticket_is_not_shown_to_a_developer_and_two_are_never_the_same() {
    let agents = Agents::real(Path::new("/r"));
    let [first, second] = [(); 2].map(|()| expect_session(&agents, "task 1"));
    assert_ne!(first, second);
    assert_eq!(first.digits().len(), 32);
    assert_eq!(format!("{first:?}"), "Ticket(..)");
    assert_eq!(Ticket::read(first.digits()), Some(first));
}

/// The client `name` of `session` says what it is.
fn says(agents: &Agents, session: SessionNumber, name: &str) {
    let client = Client::cleaned(name, "2.1");
    name_client(agents, &NameClientRequest { session, client });
}

#[test]
fn a_session_of_a_task_is_still_known_by_its_program() {
    let agents = agents_on(&Arc::new(MovedClock::at_seconds(1_000)));
    let ticket = expect_session(&agents, "task 2  don't touch `now`");
    let session = open_any(&agents);
    assert_eq!(claims(&agents, session, &ticket), Claimed::Yes);

    says(&agents, session, "claude-code");

    let who = who_is_session(&agents, session).unwrap();
    assert_eq!(who.program, "claude-code");
    let name = name_of_session(&agents, session);
    assert_eq!(name.as_deref(), Some("task 2  don't touch `now`"));
}

#[test]
fn two_sessions_of_one_program_are_two() {
    let agents = agents_on(&Arc::new(MovedClock::at_seconds(1_000)));
    let [first, second] = [(); 2].map(|()| {
        let session = open_any(&agents);
        says(&agents, session, "claude-code");
        who_is_session(&agents, session).unwrap()
    });

    assert_eq!(first.program, second.program);
    assert_ne!(first.drawn, second.drawn);
}

#[test]
fn who_a_session_is_is_known_after_it_closed() {
    let agents = agents_on(&Arc::new(MovedClock::at_seconds(1_000)));
    let session = open_any(&agents);
    says(&agents, session, "claude-code");
    let who = who_is_session(&agents, session);

    close_session(&agents, &CloseSessionRequest { session });
    says(&agents, session, "another");

    assert_eq!(who_is_session(&agents, session), who);
    assert_eq!(who.unwrap().program, "claude-code");
    assert_eq!(who_is_session(&agents, session.next()), None);
}

#[test]
fn a_program_that_never_said_its_name_is_an_agent() {
    let agents = agents_on(&Arc::new(MovedClock::at_seconds(1_000)));
    let session = open_any(&agents);
    let program = || who_is_session(&agents, session).unwrap().program;

    assert_eq!(program(), "agent");
    says(&agents, session, "  ");
    assert_eq!(program(), "agent");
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
