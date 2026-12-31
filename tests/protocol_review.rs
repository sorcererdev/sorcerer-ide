//! What is to review on the wire: the list, what a person accepts and rejects of it, and the push that tells every
//! window which lines of a file are to review.

mod support;

use std::sync::Arc;

use sorcerer_ide::agents::main::{Agents, TestPrograms};
use sorcerer_ide::documents::main::Documents;
use sorcerer_ide::platform::adapters::fixed_clock::FixedClock;
use sorcerer_ide::protocol::commands::answer::answer;
use sorcerer_ide::protocol::commands::ask::ask;
use sorcerer_ide::protocol::commands::send::send;
use sorcerer_ide::protocol::main::{Protocol, Watched};
use sorcerer_ide::protocol::messages::{
    Answer, Message, Push, Reply, Request, WireAgent, WireAsked, WireBlock, WireHunk, WirePlace,
    WireRefusal, WireReviewGroup, WireReviewRow, WireRowIs, WireRowSeen,
};
use sorcerer_ide::review::commands::follow_changes::follow_changes;
use sorcerer_ide::review::commands::keep_review::keep_review;
use sorcerer_ide::review::commands::restore_review::restore_review;
use sorcerer_ide::review::main::{Review, TestStore};
use sorcerer_ide::workspace::commands::create_file::{CreateFileRequest, create_file};
use sorcerer_ide::workspace::commands::rename_file::{RenameFileRequest, rename_file};
use sorcerer_ide::workspace::commands::replace_node::{ReplaceNodeRequest, replace_node};
use sorcerer_ide::workspace::commands::save_file::{SaveFileRequest, save_file};
use sorcerer_ide::workspace::main::Workspace;
use sorcerer_ide::workspace::{Author, FilePath, SessionNumber};
use support::lines_of_nodes::{NodesRequest, nodes};
use support::task_core::{answers, connects, ticket_of};
use support::watched_core::{WatchedCore, next, next_ones, typed_at};
use support::{A_PATH, NOW_COMMENTED, VERSION_A, held};

const AGENT: Author = Author::Session(SessionNumber::FIRST);
/// The line that the agent puts at line 36 of version A.
const COMMENT: &str = "        // the time given\n";
const NEW: &str = "src/new.rs";

fn path(file: &str) -> FilePath {
    FilePath::new(file).unwrap()
}

/// `author` puts `text` in place of the function whose first line is `first_line` in version A's file.
fn replaces(workspace: &Workspace, author: Author, first_line: &str, text: &str) {
    let listed = NodesRequest {
        file: path(A_PATH),
        kind: Some("function_item".to_string()),
        lines: None,
    };
    let found = nodes(workspace, &listed).unwrap();
    let node = found
        .into_iter()
        .find(|node| node.first_line == first_line)
        .unwrap();
    let request = ReplaceNodeRequest {
        file: path(A_PATH),
        node: held(node.id),
        text: text.to_string(),
        author,
    };
    replace_node(workspace, &request).unwrap();
}

/// Session 1 puts a comment in `now`, as line 36.
fn comments_now(core: &WatchedCore) {
    replaces(
        &core.workspace,
        AGENT,
        "fn now(&self) -> SystemTime {",
        NOW_COMMENTED,
    );
}

/// A core in which session 1 has put a comment in `now`, and everybody was told.
fn with_a_comment() -> WatchedCore {
    let core = WatchedCore::in_memory();
    comments_now(&core);
    core.pass_on();
    core
}

fn groups(protocol: &Protocol) -> Vec<WireReviewGroup> {
    match answer(protocol, Request::ToReview) {
        Reply::Ok(Answer::ToReview { groups }) => groups,
        other => panic!("expected what is to review, got {other:?}"),
    }
}

fn rows(protocol: &Protocol) -> Vec<WireReviewRow> {
    let groups = groups(protocol).into_iter();
    groups.flat_map(|group| group.rows).collect()
}

fn rows_seen(protocol: &Protocol) -> Vec<WireRowSeen> {
    rows(protocol).iter().map(WireReviewRow::as_seen).collect()
}

fn reject(rows: Vec<WireRowSeen>) -> Request {
    Request::Reject {
        document: "main".to_string(),
        rows,
    }
}

fn refused(reply: Reply) -> WireRefusal {
    match reply {
        Reply::Refused(refusal) => refusal,
        other => panic!("expected a refusal, got {other:?}"),
    }
}

/// The push that says these lines of version A's file are to review after change `change`.
fn told(change: u64, lines: &[(usize, usize)]) -> Message {
    told_of(A_PATH, change, lines)
}

fn told_of(file: &str, change: u64, lines: &[(usize, usize)]) -> Message {
    Message::Push(Push::ToReview {
        file: file.to_string(),
        change,
        lines: lines.to_vec(),
        taken_out: vec![],
    })
}

/// The next message on `watched` that is no change of a block and no list.
fn next_but_changes(watched: &Watched) -> Message {
    loop {
        match next(watched) {
            Message::Push(Push::BlockChanged { .. } | Push::BlocksChanged { .. }) => {}
            other => return other,
        }
    }
}

fn text(core: &WatchedCore) -> String {
    let whole = Request::Nodes {
        file: A_PATH.to_string(),
        kind: Some("file".to_string()),
        lines: None,
    };
    let Reply::Ok(Answer::Nodes(lines)) = answer(&core.protocol, whole) else {
        panic!("the file has a node");
    };
    let read = Request::ReadNode {
        file: A_PATH.to_string(),
        node: lines[0].node.clone(),
    };
    match answer(&core.protocol, read) {
        Reply::Ok(Answer::NodeText(now)) => now.text,
        other => panic!("expected the text, got {other:?}"),
    }
}

// The list

#[test]
fn the_list_names_the_agent_the_definition_and_the_lines() {
    let core = with_a_comment();

    let listed = groups(&core.protocol);

    let row = &listed[0].rows[0];
    assert_eq!(row.seen.len(), 32);
    let expected = WireReviewGroup {
        task: None,
        by: vec![WireAgent {
            session: 1,
            client: None,
            first_change: 0,
            of_this_run: true,
        }],
        rows: vec![WireReviewRow {
            file: A_PATH.to_string(),
            change: 1,
            what: WireRowIs::Definition {
                word: "fn".to_string(),
                name: "now".to_string(),
            },
            lines: (35, 38),
            hunks: vec![WireHunk {
                number: 1,
                first_line: 36,
                new: vec![COMMENT.to_string()],
                old: vec![],
                // The row has this hunk alone.
                seen: row.seen.clone(),
            }],
            seen: row.seen.clone(),
        }],
    };
    assert_eq!(listed, [expected]);
}

#[test]
fn an_agent_of_an_earlier_run_is_told_apart() {
    let protocol = next_core_after_a_saved_comment().protocol;

    let listed = groups(&protocol);
    assert_eq!(listed.len(), 1);
    assert_eq!(
        (listed[0].by[0].session, listed[0].by[0].of_this_run),
        (1, false)
    );
}

/// The task's agent is session 1 of this run, and what is to review was written by session 1 of the run before.
#[test]
fn a_session_of_an_earlier_run_is_of_no_task() {
    let core = next_core_after_a_saved_comment();
    adds_the_whole(&core.protocol, A_PATH);
    let block = first_block(&core.protocol);
    let give = Request::GiveTask {
        document: "main".to_string(),
        block: block.number,
        version: block.version,
        last_change: block.last_change,
        finding: block.finding,
        range: (0, 0),
        instruction: "x".to_string(),
        asked: WireAsked::AChange,
    };
    let given = answer(&core.protocol, give);
    assert!(
        matches!(given, Reply::Ok(Answer::TaskGiven { .. })),
        "{given:?}"
    );

    let session = connects(&core.agents, ticket_of(&core.programs, 0));
    core.programs.prints(0, answers("Done."));
    core.programs.ends(0);

    assert_eq!(session, Some(SessionNumber::FIRST));
    let listed = groups(&core.protocol);
    assert_eq!((listed.len(), listed[0].by[0].session), (1, 1));
    assert_eq!(listed[0].task, None);
}

/// The protocol of a core that began after another in which session 1 put a comment in `now` and saved it.
fn next_core_after_a_saved_comment() -> CoreWithAStore {
    let store = TestStore::default();
    let (workspace, disk, announced) = Workspace::in_memory_announcing();
    disk.write(A_PATH, VERSION_A);
    let first_core = protocol_with(workspace, &store, |workspace| {
        replaces(
            workspace,
            AGENT,
            "fn now(&self) -> SystemTime {",
            NOW_COMMENTED,
        );
        let save = SaveFileRequest {
            file: None,
            author: AGENT,
        };
        save_file(workspace, &save).unwrap();
    });
    follow_changes(&first_core.review, &announced.take());
    keep_review(&first_core.review);
    let (workspace, next_disk) = Workspace::in_memory();
    next_disk.write(A_PATH, &VERSION_A.replace(NOW, NOW_COMMENTED));
    protocol_with(workspace, &store, |_| {})
}

struct CoreWithAStore {
    protocol: Protocol,
    review: Arc<Review>,
    agents: Arc<Agents>,
    programs: TestPrograms,
}

const NOW: &str = "fn now(&self) -> SystemTime {\n        self.time\n    }";

/// A protocol over `workspace` whose review has read `store`, once `first` was done to the workspace.
fn protocol_with(
    workspace: Workspace,
    store: &TestStore,
    first: impl FnOnce(&Workspace),
) -> CoreWithAStore {
    let workspace = Arc::new(workspace);
    let clock = Arc::new(FixedClock::at(std::time::SystemTime::UNIX_EPOCH));
    let (agents, programs) = Agents::in_memory_with_programs(Arc::clone(&clock) as Arc<_>);
    let agents = Arc::new(agents);
    let documents = Arc::new(Documents::in_memory(Arc::clone(&workspace)));
    let review = Arc::new(Review::in_memory_with(
        Arc::clone(&workspace),
        Arc::clone(&agents),
        Arc::clone(&documents),
        clock,
        store,
    ));
    let tasks = support::tasks_over(&agents, &documents);
    restore_review(&review).unwrap();
    first(&workspace);
    let definitions = support::definitions_over(&workspace);
    let protocol = Protocol::in_memory(
        workspace,
        Arc::clone(&agents),
        documents,
        definitions,
        Arc::clone(&review),
        tasks,
    );
    CoreWithAStore {
        protocol,
        review,
        agents,
        programs,
    }
}

// The push

#[test]
fn an_agents_change_is_told_with_its_lines_after_the_change_itself() {
    let core = WatchedCore::in_memory();

    let read = core.while_serving(|| {
        core.add_version_a("main");
        let watched = core.watching("main");
        comments_now(&core);
        core.pass_on();
        next_ones(&watched, 2)
    });

    assert!(
        matches!(&read[0], Message::Push(Push::BlockChanged { change, .. }) if change.number == 1),
        "{read:?}"
    );
    assert_eq!(read[1], told(1, &[(36, 36)]));
}

#[test]
fn a_window_on_another_document_is_told_too() {
    let core = WatchedCore::in_memory();

    let read = core.while_serving(|| {
        core.add_version_a("main");
        let other = core.watching("other");
        comments_now(&core);
        core.pass_on();
        next(&other)
    });

    assert_eq!(read, told(1, &[(36, 36)]));
}

/// The first change is of a file with nothing to review, so the next message is about the second.
#[test]
fn a_change_where_nothing_is_to_review_tells_nothing_of_it() {
    let core = WatchedCore::in_memory();

    let read = core.while_serving(|| {
        core.watching("main");
        let other = core.watching("other");
        replaces(
            &core.workspace,
            Author::Person,
            "fn now(&self) -> SystemTime {",
            "fn now(&self) -> SystemTime {\n        self.time // typed\n    }",
        );
        core.pass_on();
        replaces(
            &core.workspace,
            AGENT,
            "pub fn at(time: SystemTime) -> Self {",
            "pub fn at(time: SystemTime) -> Self {\n        FixedClock { time }\n    }",
        );
        core.pass_on();
        next(&other)
    });

    assert_eq!(read, told(2, &[(30, 30)]));
}

/// A person types in the one line that is to review.
#[test]
fn the_last_line_reviewed_by_typing_is_told_as_no_line() {
    let core = with_a_comment();

    let read = core.while_serving(|| {
        core.watching("main");
        let block = core.add_version_a("main");
        let watched = core.watching("main");
        let at = block.text.find("the time given").unwrap();
        ask(&watched, &typed_at(&block, at, "x")).unwrap();
        next(&watched);
        core.pass_on();
        next_but_changes(&watched)
    });

    assert_eq!(read, told(2, &[]));
}

#[test]
fn a_block_says_which_lines_of_its_file_are_to_review() {
    let core = with_a_comment();

    let (added, read) = core.while_serving(|| {
        core.watching("main");
        let added = core.add_version_a("main");
        let text = Request::DocumentText {
            document: "main".to_string(),
        };
        (added, send(&core.protocol, &text).unwrap())
    });

    assert_eq!((added.to_review, added.taken_out), (vec![(36, 36)], vec![]));
    let Reply::Ok(Answer::Document(document)) = read else {
        panic!("expected the document, got {read:?}");
    };
    assert_eq!(document.blocks[0].to_review, [(36, 36)]);
}

/// The first block of `main`.
fn first_block(protocol: &Protocol) -> WireBlock {
    let text = Request::DocumentText {
        document: "main".to_string(),
    };
    match answer(protocol, text) {
        Reply::Ok(Answer::Document(document)) => document.blocks[0].clone(),
        other => panic!("expected the document, got {other:?}"),
    }
}

/// Puts the whole of `file` at the bottom of `main`.
fn adds_the_whole(protocol: &Protocol, file: &str) {
    let nodes = Request::Nodes {
        file: file.to_string(),
        kind: None,
        lines: Some((1, 1)),
    };
    let Reply::Ok(Answer::Nodes(lines)) = answer(protocol, nodes) else {
        panic!("expected the nodes");
    };
    let to_add = Request::AddBlock {
        document: "main".to_string(),
        file: file.to_string(),
        node: Some(lines[0].node.clone()),
        at: None,
        place: WirePlace::Bottom,
    };
    let added = answer(protocol, to_add);
    assert!(
        matches!(added, Reply::Ok(Answer::BlockAdded { .. })),
        "{added:?}"
    );
}

#[test]
fn a_block_has_no_marks_while_the_review_has_not_followed_its_last_change() {
    let core = with_a_comment();

    let (before, after) = core.while_serving(|| {
        core.watching("main");
        core.add_version_a("main");
        replaces(
            &core.workspace,
            AGENT,
            "pub fn at(time: SystemTime) -> Self {",
            "pub fn at(time: SystemTime) -> Self {\n        // One line more.\n        Self { time }\n    }",
        );
        let before = first_block(&core.protocol);
        core.pass_on();
        (before, first_block(&core.protocol))
    });

    assert_eq!((before.last_change, before.to_review), (2, vec![]));
    assert_eq!(after.to_review, [(30, 30), (37, 37)]);
}

#[test]
fn a_block_of_a_renamed_file_has_its_marks() {
    let core = with_a_comment();
    let request = RenameFileRequest {
        file: path(A_PATH),
        to: path(NEW),
        author: AGENT,
    };
    rename_file(&core.workspace, &request).unwrap();
    core.pass_on();

    adds_the_whole(&core.protocol, NEW);

    assert_eq!(first_block(&core.protocol).to_review, [(36, 36)]);
}

#[test]
fn a_block_of_the_next_core_has_the_marks_that_were_kept() {
    let protocol = next_core_after_a_saved_comment().protocol;

    adds_the_whole(&protocol, A_PATH);

    assert_eq!(first_block(&protocol).to_review, [(36, 36)]);
}

#[test]
fn lines_that_an_agent_only_took_out_are_told_by_their_place() {
    let core = WatchedCore::in_memory();

    let read = core.while_serving(|| {
        core.watching("main");
        let watched = core.watching("main");
        replaces(
            &core.workspace,
            AGENT,
            "fn now(&self) -> SystemTime {",
            "fn now(&self) -> SystemTime {\n    }",
        );
        core.pass_on();
        next(&watched)
    });

    let expected = Push::ToReview {
        file: A_PATH.to_string(),
        change: 1,
        lines: vec![],
        taken_out: vec![36],
    };
    assert_eq!(read, Message::Push(expected));
}

#[test]
fn a_renamed_file_is_told_at_both_paths() {
    let core = with_a_comment();

    let mut read = core.while_serving(|| {
        let watched = core.watching("main");
        let request = RenameFileRequest {
            file: path(A_PATH),
            to: path(NEW),
            author: AGENT,
        };
        rename_file(&core.workspace, &request).unwrap();
        core.pass_on();
        next_ones(&watched, 2)
    });

    read.sort_by_key(|message| *message == told_of(NEW, 1, &[(36, 36)]));
    assert_eq!(read, [told(0, &[]), told_of(NEW, 1, &[(36, 36)])]);
}

// Accept

#[test]
fn accepted_rows_leave_the_list_and_every_window_is_told() {
    let core = with_a_comment();
    let seen = rows_seen(&core.protocol);

    let (reply, told_after, told_other) = core.while_serving(|| {
        let [watched, other] = [core.watching("main"), core.watching("other")];
        ask(&watched, &Request::Accept { rows: seen.clone() }).unwrap();
        (next(&watched), next(&watched), next(&other))
    });

    let accepted = Answer::Accepted {
        done: seen,
        changed: vec![],
    };
    assert_eq!(reply, Message::Reply(Reply::Ok(accepted)));
    assert_eq!([told_after, told_other], [told(1, &[]), told(1, &[])]);
    assert_eq!(groups(&core.protocol), []);
}

#[test]
fn a_row_that_changed_since_it_was_read_is_named_and_stays() {
    let core = with_a_comment();
    let seen = rows_seen(&core.protocol);
    replaces(
        &core.workspace,
        AGENT,
        "fn now(&self) -> SystemTime {",
        "fn now(&self) -> SystemTime {\n        // another\n        self.time\n    }",
    );

    let reply = answer(&core.protocol, Request::Accept { rows: seen.clone() });

    let accepted = Answer::Accepted {
        done: vec![],
        changed: seen,
    };
    assert_eq!(reply, Reply::Ok(accepted));
    assert_eq!(rows(&core.protocol).len(), 1);
}

/// The review caught up with the agent's second change to answer. The thread that joins has nothing to tell of it then,
/// so the answer does.
#[test]
fn an_accept_tells_what_it_caught_up_with() {
    let core = with_a_comment();
    let seen = rows_seen(&core.protocol);

    let read = core.while_serving(|| {
        let watched = core.watching("main");
        replaces(
            &core.workspace,
            Author::Person,
            "fn now(&self) -> SystemTime {",
            "fn now(&self) -> SystemTime {\n        self.time\n    }",
        );
        send(&core.protocol, &Request::Accept { rows: seen }).unwrap();
        core.pass_on();
        next(&watched)
    });

    assert_eq!(read, told(2, &[]));
}

// Reject

#[test]
fn a_reject_puts_the_old_lines_back_and_an_undo_lists_them_again() {
    let core = with_a_comment();
    let seen = rows_seen(&core.protocol);
    let with_the_comment = text(&core);

    let (reply, told_after, texts) = core.while_serving(|| {
        core.add_version_a("main");
        let watched = core.watching("main");
        ask(&watched, &reject(seen.clone())).unwrap();
        let (reply, told_after) = (next(&watched), next_but_changes(&watched));
        core.pass_on();
        let rejected = text(&core);
        let document = "main".to_string();
        send(&core.protocol, &Request::Undo { document }).unwrap();
        core.pass_on();
        (reply, told_after, [rejected, text(&core)])
    });

    let Message::Reply(Reply::Ok(Answer::Rejected {
        done,
        changed,
        refused,
        group,
        changes,
    })) = reply
    else {
        panic!("expected what was rejected, got {reply:?}");
    };
    assert_eq!((done, changed, refused), (seen, vec![], vec![]));
    assert_eq!((group, changes.len()), (Some(1), 1));
    assert_eq!(told_after, told(2, &[]));
    assert_eq!(texts, [VERSION_A.to_string(), with_the_comment]);
    assert_eq!(rows(&core.protocol)[0].hunks[0].new, [COMMENT]);
}

#[test]
fn a_reject_of_a_new_file_takes_it_away_and_is_no_group() {
    let core = WatchedCore::in_memory();
    let request = CreateFileRequest {
        file: path(NEW),
        text: "fn a() {}\n".to_string(),
        author: AGENT,
    };
    create_file(&core.workspace, &request).unwrap();
    core.pass_on();
    let new = rows(&core.protocol).remove(0);
    assert_eq!(new.what, WireRowIs::NewFile);

    let (reply, told_after) = core.while_serving(|| {
        let watched = core.watching("main");
        let reply = send(&core.protocol, &reject(vec![new.as_seen()])).unwrap();
        next(&watched);
        core.pass_on();
        (reply, next(&watched))
    });

    let rejected = Answer::Rejected {
        done: vec![new.as_seen()],
        changed: vec![],
        refused: vec![],
        group: None,
        changes: vec![],
    };
    assert_eq!(reply, Reply::Ok(rejected));
    assert_eq!(told_after, told_of(NEW, 0, &[]));
    assert_eq!(groups(&core.protocol), []);
}

/// The old path of the renamed file is taken by another one.
#[test]
fn a_row_that_cannot_be_turned_back_says_why_and_stays() {
    let core = WatchedCore::in_memory();
    let rename = RenameFileRequest {
        file: path(A_PATH),
        to: path(NEW),
        author: AGENT,
    };
    rename_file(&core.workspace, &rename).unwrap();
    let another = CreateFileRequest {
        file: path(A_PATH),
        text: "fn b() {}\n".to_string(),
        author: Author::Person,
    };
    create_file(&core.workspace, &another).unwrap();
    core.pass_on();
    let renamed = rows(&core.protocol).remove(0);
    let from = A_PATH.to_string();
    assert_eq!(renamed.what, WireRowIs::Renamed { from });

    let reply = answer(&core.protocol, reject(vec![renamed.as_seen()]));

    let Reply::Ok(Answer::Rejected { done, refused, .. }) = reply else {
        panic!("expected what was rejected, got {reply:?}");
    };
    assert_eq!(done, []);
    assert_eq!(refused[0].row, renamed.as_seen());
    assert_eq!(refused[0].refusal.reason, "already_there");
    assert_eq!(rows(&core.protocol), [renamed]);
}

#[test]
fn a_reject_in_no_document_is_refused_and_changes_nothing() {
    let core = with_a_comment();
    let request = Request::Reject {
        document: "other".to_string(),
        rows: rows_seen(&core.protocol),
    };

    let refusal = refused(answer(&core.protocol, request));

    assert_eq!(refusal.reason, "no_such_document");
    assert_eq!(rows(&core.protocol).len(), 1);
}

// What the messages hold

#[test]
fn a_row_with_other_digits_or_another_path_is_refused() {
    let core = with_a_comment();
    let seen = rows_seen(&core.protocol).remove(0);
    let short = WireRowSeen {
        seen: "5613ed51".to_string(),
        ..seen.clone()
    };
    let outside = WireRowSeen {
        file: "../a.rs".to_string(),
        ..seen
    };

    let accept = |row| refused(answer(&core.protocol, Request::Accept { rows: vec![row] }));
    let digits = accept(short.clone());
    let rejected = refused(answer(&core.protocol, reject(vec![short])));

    assert_eq!(digits.reason, "bad_row");
    assert_eq!(rejected, digits);
    assert!(digits.text.contains("`5613ed51`") && digits.text.contains(A_PATH));
    assert_eq!(accept(outside).reason, "path_outside_the_root");
    assert_eq!(rows(&core.protocol).len(), 1);
}

#[test]
fn the_messages_are_lines_of_json() {
    let row = WireRowSeen {
        file: "a.rs".to_string(),
        hunks: vec![1, 3],
        seen: "ab".repeat(16),
    };
    let push = Push::ToReview {
        file: "a.rs".to_string(),
        change: 4,
        lines: vec![(36, 37)],
        taken_out: vec![40],
    };

    let line = |request: &Request| serde_json::to_string(request).unwrap();
    let pushed = serde_json::to_string(&push).unwrap();

    assert_eq!(line(&Request::ToReview), r#"{"ask":"to_review"}"#);
    let digits = &row.seen;
    let of_the_row = format!(r#"{{"file":"a.rs","hunks":[1,3],"seen":"{digits}"}}"#);
    let request = reject(vec![row]);
    let expected = format!(r#"{{"ask":"reject","document":"main","rows":[{of_the_row}]}}"#);
    assert_eq!(line(&request), expected);
    assert_eq!(
        pushed,
        r#"{"push":"to_review","file":"a.rs","change":4,"lines":[[36,37]],"taken_out":[40]}"#
    );
    let read: Message = serde_json::from_str(&pushed).unwrap();
    assert_eq!(read, Message::Push(push));
}
