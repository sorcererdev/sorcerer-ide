//! `Find` over a link that watches, and what the core tells when the list of the repository is another.

mod support;

use sorcerer_ide::definitions::What;
use sorcerer_ide::definitions::commands::read_the_repository::read_the_repository;
use sorcerer_ide::definitions::commands::wait_for_a_reading::wait_for_a_reading;
use sorcerer_ide::protocol::commands::answer::answer;
use sorcerer_ide::protocol::commands::ask::ask;
use sorcerer_ide::protocol::commands::push_list_read::push_list_read;
use sorcerer_ide::protocol::messages::{
    Answer, Message, Push, Reply, Request, WireFound, WireWhat,
};
use support::watched_core::{WatchedCore, next};
use support::{A_PATH, VERSION_A};

fn find(what: WireWhat, typed: &str) -> Request {
    Request::Find {
        what,
        typed: typed.to_string(),
    }
}

/// Makes a reading on this thread, and tells every connection that watches, as the program does.
fn read_and_tell(core: &WatchedCore) {
    let tell = |what| push_list_read(&core.protocol, what);
    read_the_repository(&core.definitions, tell).unwrap();
}

fn rows_of(reply: Reply) -> (Vec<WireFound>, bool) {
    match reply {
        Reply::Ok(Answer::Found { rows, complete, .. }) => (rows, complete),
        other => panic!("expected what was found, got {other:?}"),
    }
}

const READ: [WireWhat; 2] = [WireWhat::Files, WireWhat::Definitions];

fn list_read(what: WireWhat) -> Message {
    Message::Push(Push::ListRead { what })
}

#[test]
fn a_search_has_its_rows() {
    let core = WatchedCore::in_memory();
    read_and_tell(&core);

    let reply = answer(&core.protocol, find(WireWhat::Definitions, "now"));

    let (rows, complete) = rows_of(reply);
    let row = &rows[0];
    let node = row.node.as_ref().unwrap();
    assert_eq!(
        (row.name.as_str(), row.word.as_str(), row.file.as_str()),
        ("FixedClock::now", "fn", A_PATH)
    );
    assert_eq!((node.position, &node.version[..8]), (106, "5613ed51"));
    assert_eq!(&node.hash[..8], "76887934");
    assert_eq!(
        (row.in_name.as_slice(), row.in_file.len()),
        (&[(12, 15)][..], 0)
    );
    assert!(complete);
}

#[test]
fn a_file_is_found_by_its_path() {
    let core = WatchedCore::in_memory();
    read_and_tell(&core);

    let reply = answer(&core.protocol, find(WireWhat::Files, "fixed"));

    let row = WireFound {
        name: String::new(),
        word: String::new(),
        file: A_PATH.to_string(),
        node: None,
        in_name: vec![],
        in_file: vec![(22, 27)],
        line: None,
        ignored: false,
    };
    assert_eq!(rows_of(reply), (vec![row], true));
}

#[test]
fn a_file_that_git_ignores_is_found_and_said_to_be_one() {
    let (core, disk) = WatchedCore::in_memory_and_its_disk();
    disk.write(".env", "KEY=1\n");
    disk.ignore(".env");
    read_and_tell(&core);

    let (rows, _) = rows_of(answer(&core.protocol, find(WireWhat::Files, "env")));

    let found: Vec<_> = rows.iter().map(|row| (&*row.file, row.ignored)).collect();
    assert_eq!(found, [(".env", true)]);
}

/// Each block of the notes is a file there, and the person reads them as the notes. Without Git no file is ignored.
#[test]
fn the_files_of_the_notes_are_not_found_by_path_or_by_name() {
    let (core, disk) = WatchedCore::in_memory_and_its_disk();
    disk.write(".sorcerer-ide/blocks/1.md", "why\n");
    disk.write(".sorcerer-ide/blocks/2.md", "how\n");
    disk.ignore(".sorcerer-ide/blocks/1.md");
    read_and_tell(&core);

    let whole_paths = [".sorcerer-ide/blocks/1.md", ".sorcerer-ide/blocks/2.md"];
    for typed in ["", "md", "blocks"].into_iter().chain(whole_paths) {
        let (rows, _) = rows_of(answer(&core.protocol, find(WireWhat::Files, typed)));
        let mut found = rows.iter().map(|row| &*row.file);
        assert!(found.all(|file| file == A_PATH), "{typed}");
    }
}

#[test]
fn before_the_first_reading_an_answer_is_not_complete() {
    let core = WatchedCore::in_memory();

    let reply = answer(&core.protocol, find(WireWhat::Files, ""));

    assert_eq!(rows_of(reply), (vec![], false));
}

#[test]
fn a_search_reads_as_json() {
    let request: Request =
        serde_json::from_str(r#"{"ask":"find","what":"definitions","typed":"now clock"}"#).unwrap();

    assert_eq!(request, find(WireWhat::Definitions, "now clock"));
    let push = serde_json::to_string(&Push::ListRead {
        what: WireWhat::Files,
    });
    assert_eq!(push.unwrap(), r#"{"push":"list_read","what":"files"}"#);
}

#[test]
fn a_line_reads_as_json() {
    let core = WatchedCore::in_memory();
    read_and_tell(&core);
    let request: Request =
        serde_json::from_str(r#"{"ask":"find","what":"lines","typed":"self.time"}"#).unwrap();
    assert_eq!(request, find(WireWhat::Lines, "self.time"));

    let reply = answer(&core.protocol, request);

    let byte = VERSION_A.find("self.time").unwrap();
    let (rows, _) = rows_of(reply.clone());
    let node = rows[0].node.as_ref().unwrap();
    let (version, hash) = (&node.version, &node.hash);
    assert_eq!(&version[..8], "5613ed51");
    let expected = format!(
        r#"{{"ok":{{"found":{{"rows":[{{"name":"FixedClock::now","word":"fn","file":"{A_PATH}","node":{{"position":106,"version":"{version}","hash":"{hash}"}},"in_name":[],"in_file":[],"line":{{"number":36,"at":{{"version":"{version}","byte":{byte}}},"piece":"self.time","in_piece":[[0,9]]}},"ignored":false}}],"complete":true,"more":false}}}}}}"#
    );
    let json = serde_json::to_string(&reply).unwrap();
    assert_eq!(json, expected);
    assert_eq!(serde_json::from_str::<Reply>(&json).unwrap(), reply);
}

/// A core from before lines could be found says nothing of either.
#[test]
fn an_older_row_has_no_line() {
    let json = r#"{"found":{"rows":[{"name":"","word":"","file":"a.rs","node":null,"in_name":[],"in_file":[]}],"complete":true}}"#;

    let answer: Answer = serde_json::from_str(json).unwrap();

    let Answer::Found { rows, more, .. } = answer else {
        panic!("expected what was found");
    };
    assert_eq!((rows[0].line.as_ref(), more), (None, false));
}

#[test]
fn another_list_of_lines_is_told_as_one_of_definitions() {
    let core = WatchedCore::in_memory();

    let told = core.while_serving(|| {
        let watched = core.watching("main");
        push_list_read(&core.protocol, What::Lines);
        next(&watched)
    });

    assert_eq!(told, list_read(WireWhat::Definitions));
}

#[test]
fn every_watcher_is_told() {
    let core = WatchedCore::in_memory();

    let told = core.while_serving(|| {
        let watching = [core.watching("main"), core.watching("another")];
        read_and_tell(&core);
        watching.map(|watched| [next(&watched), next(&watched)])
    });

    assert_eq!(told, [READ.map(list_read), READ.map(list_read)]);
}

#[test]
fn a_look_has_the_repository_read_again() {
    let (core, disk) = WatchedCore::in_memory_and_its_disk();
    wait_for_a_reading(&core.definitions);
    read_and_tell(&core);
    disk.write("src/made.rs", "fn made() {}\n");

    let (looking, told, found) = core.while_serving(|| {
        let watched = core.watching("main");
        ask(&watched, &Request::LookAtTheDisk).unwrap();
        let looking = next(&watched);
        // It returns at once, as the look has asked for a reading.
        wait_for_a_reading(&core.definitions);
        read_and_tell(&core);
        let told = [next(&watched), next(&watched)];
        ask(&watched, &find(WireWhat::Definitions, "made")).unwrap();
        (looking, told, next(&watched))
    });

    assert_eq!(looking, Message::Reply(Reply::Ok(Answer::Looking)));
    assert_eq!(told, READ.map(list_read));
    let Message::Reply(found) = found else {
        panic!("expected a reply, got {found:?}");
    };
    assert_eq!(rows_of(found).0[0].name, "made");
}

/// The list is swapped in before the push is made, and the push waits behind the reply that is being made. So whoever has
/// asked too early always hears of it after the answer, and can ask again.
#[test]
fn a_push_is_behind_the_reply_that_is_being_made() {
    let core = WatchedCore::in_memory();

    let read = core.while_serving(|| {
        let watched = core.watching("main");
        std::thread::scope(|scope| {
            scope.spawn(|| read_and_tell(&core));
            let mut read = Vec::new();
            ask(&watched, &find(WireWhat::Definitions, "now")).unwrap();
            while read.len() < 3 {
                read.push(next(&watched));
            }
            read
        })
    });

    let reply = read.iter().position(|one| matches!(one, Message::Reply(_)));
    let told = read
        .iter()
        .position(|one| *one == list_read(WireWhat::Definitions));
    let Message::Reply(found) = read[reply.unwrap()].clone() else {
        panic!("expected the reply");
    };
    assert!(rows_of(found).1 || told > reply, "{read:?}");
}
