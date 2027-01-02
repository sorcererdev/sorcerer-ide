//! The pushes on a connection that watches a document (§5.5 of the window design): what is told
//! between replies, to whom, and in what order. Everything is in memory over version A of
//! `fixed_clock.rs`; the test itself passes on what the workspace announces.

mod support;

use sorcerer_ide::documents::DocumentEvent;
use sorcerer_ide::kernel::hex_start::HexStart;
use sorcerer_ide::protocol::commands::answer::answer;
use sorcerer_ide::protocol::commands::ask::ask;
use sorcerer_ide::protocol::commands::next_message::next_message;
use sorcerer_ide::protocol::commands::next_reply::next_reply;
use sorcerer_ide::protocol::commands::push::push;
use sorcerer_ide::protocol::commands::send::send;
use sorcerer_ide::protocol::messages::{
    Answer, LinkError, Message, Push, Reply, Request, WhoWatches, WireBlockChange, WireNode,
    WirePlace,
};
use sorcerer_ide::workspace::commands::delete_file::{DeleteFileRequest, delete_file};
use sorcerer_ide::workspace::commands::replace_node::{ReplaceNodeRequest, replace_node};
use sorcerer_ide::workspace::commands::take_in_from_disk::{MoreWaits, take_in_from_disk};
use sorcerer_ide::workspace::{Author, FilePath, HeldNode, SessionNumber};
use support::lines_of_nodes::{NodesRequest, nodes};
use support::watched_core::{
    WatchedCore, assert_a_client_can_close_its_connection,
    assert_an_added_block_reaches_every_watcher, assert_closed_watchers_can_watch_again,
    assert_each_reply_came_before_its_push, changes_of_1_kib, next, next_ones,
    read_while_typing_200_edits, summary, typed_at,
};
use support::{A_PATH, NOW_COMMENTED, VERSION_A, held};
/// A connection that watches `document` and hears no progress.
fn watching(document: &str) -> WhoWatches {
    WhoWatches {
        document: document.to_string(),
        progress: false,
    }
}

/// The most lines that may wait for a connection.
const MOST_WAITING: usize = 10_000;

fn document_text(document: &str) -> Request {
    Request::DocumentText {
        document: document.to_string(),
    }
}

fn is_a_document(message: &Message) -> bool {
    matches!(message, Message::Reply(Reply::Ok(Answer::Document(_))))
}

fn change_in(message: Message) -> WireBlockChange {
    match message {
        Message::Push(Push::BlockChanged { document, change }) => {
            assert_eq!(document, "main");
            change
        }
        other => panic!("expected the push of a change, got {other:?}"),
    }
}

#[test]
fn two_watchers_see_each_others_edits_in_order() {
    let core = WatchedCore::in_memory();

    let (first, second) = core.while_serving(|| {
        let block = core.add_version_a("main");
        let [first, second] = [core.watching("main"), core.watching("main")];
        ask(&first, &typed_at(&block, 1037, "(")).unwrap();
        let mut read_first = vec![next(&first)];
        core.pass_on();
        ask(&second, &typed_at(&block, 1037, ")")).unwrap();
        let read_second = [next(&second), next(&second)];
        core.pass_on();
        read_first.extend([next(&first), next(&first)]);
        let read_second: Vec<_> = read_second.into_iter().chain([next(&second)]).collect();
        (read_first, read_second)
    });

    let summaries = |read: &[Message]| read.iter().map(summary).collect::<Vec<_>>();
    assert_eq!(summaries(&first), ["typed 1", "pushed 1", "pushed 2"]);
    assert_eq!(summaries(&second), ["pushed 1", "typed 2", "pushed 2"]);
}

#[test]
fn a_reply_comes_before_the_push_its_edit_caused() {
    let core = WatchedCore::in_memory();

    let read = core.while_serving(|| read_while_typing_200_edits(&core));

    assert_each_reply_came_before_its_push(&read);
}

#[test]
fn an_agents_change_reaches_a_watcher() {
    let core = WatchedCore::in_memory();

    let told = core.while_serving(|| {
        core.add_version_a("main");
        let watched = core.watching("main");
        let digits = |digits: &str| HexStart::parse(digits).unwrap();
        let request = ReplaceNodeRequest {
            file: FilePath::new(A_PATH).unwrap(),
            node: HeldNode {
                position: 106,
                version: digits("5613ed51"),
                hash: digits("76887934"),
            },
            text: NOW_COMMENTED.to_string(),
            author: Author::Session(SessionNumber::FIRST),
        };
        replace_node(&core.workspace, &request).unwrap();
        core.pass_on();
        change_in(next(&watched))
    });

    assert_eq!((told.block, told.number), (1, 1));
    assert_eq!(told.author, "session 1");
    assert!(told.old.starts_with("5613ed51"), "{}", told.old);
    assert_eq!(told.new.len(), 32);
}

#[test]
fn a_change_from_the_command_line_reaches_a_watcher_once() {
    let core = WatchedCore::in_memory();

    let (told, after) = core.while_serving(|| {
        core.add_version_a("main");
        let watched = core.watching("main");
        let replace = Request::ReplaceNode {
            file: A_PATH.to_string(),
            node: WireNode {
                position: 106,
                version: "5613ed51".to_string(),
                hash: "76887934".to_string(),
            },
            text: NOW_COMMENTED.to_string(),
        };
        send(&core.protocol, &replace).unwrap();
        core.pass_on();
        core.pass_on();
        ask(&watched, &document_text("main")).unwrap();
        (change_in(next(&watched)), next(&watched))
    });

    assert_eq!(told.author, "person");
    assert!(is_a_document(&after), "{after:?}");
}

#[test]
fn a_save_reaches_a_watcher() {
    let core = WatchedCore::in_memory();

    let (typed, saved, pushed) = core.while_serving(|| {
        let block = core.add_version_a("main");
        let watched = core.watching("main");
        ask(&watched, &typed_at(&block, 1037, "(")).unwrap();
        let save = Request::SaveDocument {
            document: "main".to_string(),
        };
        ask(&watched, &save).unwrap();
        let (typed, saved) = (next(&watched), next(&watched));
        core.pass_on();
        (typed, saved, [next(&watched), next(&watched)])
    });

    assert_eq!(summary(&typed), "typed 1");
    assert!(
        matches!(&saved, Message::Reply(Reply::Ok(Answer::DocumentSaved { files })) if files.len() == 1),
        "{saved:?}"
    );
    assert_eq!(summary(&pushed[0]), "pushed 1");
    let json = serde_json::to_value(&pushed[1]).unwrap();
    assert_eq!(json["push"], "file_saved");
    assert_eq!(json["document"], "main");
    assert_eq!(json["file"], A_PATH);
    assert_eq!(json["author"], "person");
    let version = json["version"].as_str().unwrap();
    assert!(version.starts_with("769010e9") && version.len() == 32);
}

#[test]
fn a_watcher_of_another_document_gets_nothing() {
    let core = WatchedCore::in_memory();

    let read = core.while_serving(|| {
        let elsewhere = core.watching("notes");
        let block = core.add_version_a("main");
        let watched = core.watching("main");
        ask(&watched, &typed_at(&block, 1037, "(")).unwrap();
        next(&watched);
        core.pass_on();
        assert_eq!(summary(&next(&watched)), "pushed 1");
        ask(&elsewhere, &document_text("notes")).unwrap();
        next(&elsewhere)
    });

    assert!(is_a_document(&read), "{read:?}");
}

#[test]
fn a_one_shot_connection_gets_no_push() {
    let core = WatchedCore::in_memory();

    let (asked, refused) = core.while_serving(|| {
        push(&core.protocol, changes_of_1_kib(3));
        let asked = send(&core.protocol, &document_text("main"));
        push(&core.protocol, changes_of_1_kib(3));
        (asked, send(&core.protocol, &document_text("Main!")))
    });

    assert!(matches!(asked, Ok(Reply::Ok(Answer::Document(_)))));
    assert!(matches!(refused, Ok(Reply::Refused(_))));
}

#[test]
fn next_reply_skips_pushes() {
    let core = WatchedCore::in_memory();

    let (reply, messages) = core.while_serving(|| {
        let [skipping, reading] = [core.watching("main"), core.watching("main")];
        push(&core.protocol, changes_of_1_kib(2));
        for watched in [&skipping, &reading] {
            ask(watched, &document_text("main")).unwrap();
        }
        let messages = [next(&reading), next(&reading), next(&reading)];
        (next_reply(&skipping, None), messages)
    });

    assert!(matches!(reply, Ok(Some(Reply::Ok(Answer::Document(_))))));
    assert_eq!(summary(&messages[0]), "pushed 1");
    assert_eq!(summary(&messages[1]), "pushed 2");
    assert!(is_a_document(&messages[2]), "{:?}", messages[2]);
}

#[test]
fn a_watcher_that_never_reads_is_closed_and_holds_up_nobody() {
    let core = WatchedCore::in_memory();

    let (read, closed, answered) = core.while_serving(|| {
        let [idle, reading] = [core.watching("main"), core.watching("main")];
        let mut first = changes_of_1_kib(MOST_WAITING + 1);
        let others = first.split_off(1);
        push(&core.protocol, first);
        assert_eq!(summary(&next(&reading)), "pushed 1");
        push(&core.protocol, others);
        let read = next_ones(&reading, MOST_WAITING);
        // The core takes one thing at a time, so once this is answered it has made every push.
        let answered = send(&core.protocol, &document_text("main"));
        (read, next_message(&idle, None), answered)
    });

    let in_order = (2..=MOST_WAITING + 1).map(|number| format!("pushed {number}"));
    assert!(read.iter().map(summary).eq(in_order));
    assert_eq!(closed, Err(LinkError::NoCore));
    assert!(matches!(answered, Ok(Reply::Ok(Answer::Document(_)))));
}

/// 70 replies of 1 MiB each are more than the 64 MiB that may wait, and far fewer than 10,000 lines.
#[test]
fn a_client_that_asks_without_reading_is_closed_before_its_replies_pile_up() {
    let core = WatchedCore::in_memory();
    let one_mib = format!("// {}\n", "x".repeat(1024 * 1024));

    let (closed, read) = core.while_serving(|| {
        let block = core.add_version_a("main");
        let [idle, reading] = [core.watching("main"), core.watching("main")];
        ask(&reading, &typed_at(&block, 0, &one_mib)).unwrap();
        assert_eq!(summary(&next(&reading)), "typed 1");
        for _ in 0..70 {
            ask(&idle, &document_text("main")).unwrap();
        }
        let read = (0..70).all(|_| {
            ask(&reading, &document_text("main")).unwrap();
            is_a_document(&next(&reading))
        });
        // The core takes one thing at a time, so it has answered the idle one too.
        (next_message(&idle, None), read)
    });

    assert_eq!(closed.map(|_| "a message"), Err(LinkError::NoCore));
    assert!(read);
}

#[test]
fn closed_watchers_can_watch_again() {
    assert_closed_watchers_can_watch_again(&WatchedCore::in_memory());
}

#[test]
fn a_client_can_close_its_connection() {
    assert_a_client_can_close_its_connection(&WatchedCore::in_memory());
}

#[test]
fn a_message_longer_than_all_that_may_wait_still_arrives() {
    let core = WatchedCore::in_memory();
    let mut events = changes_of_1_kib(2);
    let DocumentEvent::BlockChanged { change, .. } = &mut events[0] else {
        panic!("expected a change of a block");
    };
    change.edits[0].text = "x".repeat(65 * 1024 * 1024);

    let read = core.while_serving(|| {
        let watched = core.watching("main");
        push(&core.protocol, events);
        // The core takes one thing at a time, so once this is answered both are waiting.
        send(&core.protocol, &document_text("main")).unwrap();
        next_ones(&watched, 2)
    });

    assert_eq!(
        read.iter().map(summary).collect::<Vec<_>>(),
        ["pushed 1", "pushed 2"]
    );
}

/// The long one stands between two short ones, all three unread.
#[test]
fn a_message_longer_than_all_that_may_wait_arrives_behind_another() {
    let core = WatchedCore::in_memory();
    let mut events = changes_of_1_kib(3);
    let DocumentEvent::BlockChanged { change, .. } = &mut events[1] else {
        panic!("expected a change of a block");
    };
    change.edits[0].text = "x".repeat(65 * 1024 * 1024);

    let read = core.while_serving(|| {
        let watched = core.watching("main");
        push(&core.protocol, events);
        // The core takes one thing at a time, so once this is answered all three are waiting.
        send(&core.protocol, &document_text("main")).unwrap();
        next_ones(&watched, 3)
    });

    assert_eq!(
        read.iter().map(summary).collect::<Vec<_>>(),
        ["pushed 1", "pushed 2", "pushed 3"]
    );
}

#[test]
fn a_window_that_watches_and_then_reads_the_document_misses_nothing() {
    let core = WatchedCore::in_memory();

    let (text, told) = core.while_serving(|| {
        let block = core.add_version_a("main");
        let typing = core.watching("main");
        let opening = core.watching("main");
        ask(&typing, &typed_at(&block, 1037, "(")).unwrap();
        next(&typing);
        ask(&opening, &document_text("main")).unwrap();
        let text = next(&opening);
        ask(&typing, &typed_at(&block, 1037, ")")).unwrap();
        next(&typing);
        core.pass_on();
        (text, [next(&opening), next(&opening)])
    });

    let Message::Reply(Reply::Ok(Answer::Document(document))) = text else {
        panic!("expected the document, got {text:?}");
    };
    // The text holds change 1 already, and says so: its push is one to skip, and the next is not.
    assert_eq!(document.blocks[0].last_change, 1);
    assert_eq!(told.map(|push| summary(&push)), ["pushed 1", "pushed 2"]);
}

#[test]
fn a_push_is_marked_as_one_and_a_reply_is_not() {
    let [event] = <[_; 1]>::try_from(changes_of_1_kib(1)).unwrap();
    let core = WatchedCore::in_memory();

    let read = core.while_serving(|| {
        let watched = core.watching("main");
        push(&core.protocol, vec![event]);
        next(&watched)
    });

    let json = serde_json::to_string(&read).unwrap();
    assert!(
        json.starts_with(
            r#"{"push":"block_changed","document":"main","change":{"block":1,"number":1,"#
        ),
        "{json}"
    );
    assert_eq!(serde_json::from_str::<Message>(&json).unwrap(), read);
    let reply = Message::Reply(Reply::Ok(Answer::Stopped));
    let json = serde_json::to_string(&reply).unwrap();
    assert_eq!(json, r#"{"ok":"stopped"}"#);
    assert_eq!(serde_json::from_str::<Message>(&json).unwrap(), reply);
}

#[test]
fn block_lost_is_one_line_of_json() {
    let lost = Push::BlockLost {
        document: "main".to_string(),
        block: 1,
        list: 1,
    };

    let line = serde_json::to_string(&lost).unwrap();

    assert_eq!(
        line,
        r#"{"push":"block_lost","document":"main","block":1,"list":1}"#
    );
    assert!(lost.is_for(&watching("main")) && !lost.is_for(&watching("other")));
    assert_eq!(
        serde_json::from_str::<Message>(&line).unwrap(),
        Message::Push(lost)
    );
}

#[test]
fn blocks_changed_is_one_line_of_json() {
    let core = WatchedCore::in_memory();
    let block = core.while_serving(|| core.add_version_a("main"));
    let changed = Push::BlocksChanged {
        document: "main".to_string(),
        list: 1,
        order: vec![2, 1],
        blocks: vec![block.clone()],
        by: None,
    };

    let line = serde_json::to_string(&changed).unwrap();

    let block = serde_json::to_string(&block).unwrap();
    let expected = format!(
        r#"{{"push":"blocks_changed","document":"main","list":1,"order":[2,1],"blocks":[{block}]}}"#
    );
    assert_eq!(line, expected);
    assert!(changed.is_for(&watching("main")) && !changed.is_for(&watching("other")));
    assert_eq!(
        serde_json::from_str::<Message>(&line).unwrap(),
        Message::Push(changed)
    );
}

#[test]
fn a_document_has_the_number_of_its_list_in_json() {
    let core = WatchedCore::in_memory();

    let read = core.while_serving(|| {
        core.add_version_a("main");
        send(&core.protocol, &document_text("main")).unwrap()
    });

    let line = serde_json::to_string(&read).unwrap();
    assert!(
        line.starts_with(r#"{"ok":{"document":{"name":"main","list":1,"blocks":[{"#),
        "{line}"
    );
    assert_eq!(serde_json::from_str::<Reply>(&line).unwrap(), read);
}

/// As an older core writes them.
#[test]
fn a_line_with_no_number_of_the_list_reads_as_0() {
    let lines = [
        r#"{"push":"block_lost","document":"main","block":1}"#,
        r#"{"push":"blocks_changed","document":"main","order":[],"blocks":[]}"#,
        r#"{"ok":{"document":{"name":"main","blocks":[]}}}"#,
    ];

    let lists = lines.map(|line| match serde_json::from_str(line).unwrap() {
        Message::Push(Push::BlockLost { list, .. } | Push::BlocksChanged { list, .. }) => list,
        Message::Reply(Reply::Ok(Answer::Document(document))) => document.list,
        other => panic!("expected a list, got {other:?}"),
    });

    assert_eq!(lists, [0, 0, 0]);
}

#[test]
fn an_added_block_reaches_every_watcher() {
    assert_an_added_block_reaches_every_watcher(&WatchedCore::in_memory());
}

/// The reply names the block, and the push behind it has it in full for every watcher.
#[test]
fn a_block_that_an_undo_shows_again_reaches_every_watcher() {
    let core = WatchedCore::in_memory();
    let main = || "main".to_string();

    let (undone, told, block) = core.while_serving(|| {
        let block = core.add_version_a("main");
        let remove = Request::RemoveBlock {
            document: main(),
            block: 1,
        };
        assert!(matches!(send(&core.protocol, &remove), Ok(Reply::Ok(_))));
        let [undoing, other] = [core.watching("main"), core.watching("main")];
        ask(&undoing, &Request::Undo { document: main() }).unwrap();
        (next(&undoing), [next(&undoing), next(&other)], block)
    });

    assert_eq!(
        undone,
        Message::Reply(Reply::Ok(Answer::Undone {
            group: 1,
            changes: Vec::new(),
            shown: vec![1],
            stayed_away: Vec::new(),
            went: Vec::new(),
        }))
    );
    for push in told {
        let Message::Push(Push::BlocksChanged { order, blocks, .. }) = push else {
            panic!("expected a list, got {push:?}");
        };
        assert_eq!(
            (order, blocks[0].text.as_str()),
            (vec![1], block.text.as_str())
        );
    }
}

/// The requests to add each function of `file` at the bottom of `main`, from the top of the file down.
fn adding_each_function(core: &WatchedCore, file: &str) -> Vec<Request> {
    let functions = Request::Nodes {
        file: file.to_string(),
        kind: Some("function_item".to_string()),
        lines: None,
    };
    let Ok(Reply::Ok(Answer::Nodes(functions))) = send(&core.protocol, &functions) else {
        panic!("expected the nodes");
    };
    let adding = functions.into_iter().map(|function| Request::AddBlock {
        document: "main".to_string(),
        file: file.to_string(),
        node: Some(function.node),
        at: None,
        place: WirePlace::Bottom,
    });
    adding.collect()
}

/// One thread adds 100 blocks, below the block of version A, while another has 100 changes to version A
/// followed. Each hands out what waits, so either may push what the other put in line.
#[test]
fn what_is_told_has_the_order_it_happened_in() {
    let (core, disk) = WatchedCore::in_memory_and_its_disk();
    let functions: String = (1..=100).map(|n| format!("fn f{n}() {{}}\n")).collect();
    disk.write("src/functions.rs", &functions);

    let told = core.while_serving(|| {
        let block = core.add_version_a("main");
        let adding = adding_each_function(&core, "src/functions.rs");
        let watched = core.watching("main");
        std::thread::scope(|scope| {
            scope.spawn(|| {
                for add in adding {
                    let added = answer(&core.protocol, add);
                    assert!(matches!(added, Reply::Ok(_)), "{added:?}");
                }
            });
            scope.spawn(|| {
                for _ in 0..100 {
                    let typed = answer(&core.protocol, typed_at(&block, 1037, "("));
                    assert!(matches!(typed, Reply::Ok(_)), "{typed:?}");
                    core.pass_on();
                }
            });
        });
        next_ones(&watched, 200)
    });

    let mut orders = Vec::new();
    let mut changes = Vec::new();
    for message in told {
        match message {
            Message::Push(Push::BlocksChanged { order, blocks, .. }) => {
                let new: Vec<u64> = blocks.iter().map(|block| block.number).collect();
                assert_eq!(order.last(), new.last());
                orders.push(order);
            }
            other => changes.push(change_in(other).number),
        }
    }
    let one_longer_each: Vec<Vec<u64>> = (2..=101).map(|last| (1..=last).collect()).collect();
    assert_eq!(orders, one_longer_each);
    assert!(changes.into_iter().eq(1..=100));
}

#[test]
fn a_deleted_file_reaches_a_watcher_as_a_lost_block() {
    let core = WatchedCore::in_memory();

    let told = core.while_serving(|| {
        core.add_version_a("main");
        let watched = core.watching("main");
        let the_file = NodesRequest {
            file: FilePath::new(A_PATH).unwrap(),
            kind: None,
            lines: None,
        };
        let whole_file = nodes(&core.workspace, &the_file).unwrap().remove(0);
        let request = DeleteFileRequest {
            file: FilePath::new(A_PATH).unwrap(),
            node: held(whole_file.id),
            author: Author::Session(SessionNumber::FIRST),
        };
        delete_file(&core.workspace, &request).unwrap();
        core.pass_on();
        next(&watched)
    });

    assert_eq!(
        told,
        Message::Push(Push::BlockLost {
            document: "main".to_string(),
            block: 1,
            list: 2,
        })
    );
}

/// Has the core take in all that it was told of, and passes on what that announced.
fn take_in_and_pass_on(core: &WatchedCore) {
    while take_in_from_disk(&core.workspace) == Ok(MoreWaits::Yes) {}
    core.pass_on();
}

#[test]
fn a_file_that_comes_back_reaches_a_watcher_with_its_block_in_full() {
    let (core, disk) = WatchedCore::in_memory_and_its_disk();

    let (lost, back) = core.while_serving(|| {
        core.add_version_a("main");
        let watched = core.watching("main");
        disk.delete(A_PATH);
        disk.tell_something_changed();
        take_in_and_pass_on(&core);
        disk.write(A_PATH, VERSION_A);
        disk.tell_something_changed();
        take_in_and_pass_on(&core);
        (next(&watched), next(&watched))
    });

    assert!(
        matches!(lost, Message::Push(Push::BlockLost { block: 1, .. })),
        "{lost:?}"
    );
    let Message::Push(Push::BlocksChanged { order, blocks, .. }) = back else {
        panic!("expected the push of the blocks, got {back:?}");
    };
    assert_eq!(order, [1]);
    let [block] = &blocks[..] else {
        panic!("not one block: {blocks:?}");
    };
    assert_eq!((block.number, block.last_change), (1, 1));
    assert_eq!(
        (block.state.as_str(), block.text.as_str()),
        ("shown", VERSION_A)
    );
}

#[test]
fn a_change_nobody_told_of_reaches_every_watcher_after_look_at_the_disk() {
    let (core, disk) = WatchedCore::in_memory_and_its_disk();

    let told = core.while_serving(|| {
        core.add_version_a("main");
        let [asking, other] = [core.watching("main"), core.watching("main")];
        disk.write(A_PATH, &format!("// one\n{VERSION_A}"));
        ask(&asking, &Request::LookAtTheDisk).unwrap();
        assert_eq!(next(&asking), Message::Reply(Reply::Ok(Answer::Looking)));
        take_in_and_pass_on(&core);
        [next(&asking), next(&other)].map(change_in)
    });

    for change in told {
        assert_eq!((change.number, change.author.as_str()), (1, "disk"));
    }
}
