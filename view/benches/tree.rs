//! The benchmark of the tree of the files: times a key and the frame after it with many rows open, and the answer that makes
//! those rows, and holds each to a budget.
//!
//! Run it with `cargo bench -p sorcerer-ide-view --bench tree`. It exits with status 1 when a row is over its budget, unless
//! `SORCERER_BENCH_REPORT_ONLY` is set (CI sets it, because shared runners are too noisy to judge).

#[path = "../../benches/support/harness.rs"]
mod harness;

use std::cell::RefCell;
use std::time::Duration;

use sorcerer_ide::protocol::messages::{
    Answer, Message, Reply, Request, WireBlock, WireDocument, WireEntry, WireFileInside, WireFolder,
};
use sorcerer_ide_view::actions::action::Action;
use sorcerer_ide_view::color::colors::NoColors;
use sorcerer_ide_view::input::Input;
use sorcerer_ide_view::keys::built_in::built_in;
use sorcerer_ide_view::view::View;

/// The rows of the tree: 5 open folders with as many entries as the core gives of one.
const FOLDERS: usize = 5;
const ENTRIES: usize = 1_000;

const TIMED_RUNS: usize = 1_000;

fn main() {
    let view = RefCell::new(view_with_the_folders_open());
    let results = [
        measured("`row down` and its frame, 5,000 rows", 500, || {
            run(&mut view.borrow_mut(), "row down");
        }),
        measured("`row last`, `row first` and a frame", 500, || {
            run(&mut view.borrow_mut(), "row last");
            run(&mut view.borrow_mut(), "row first");
        }),
        harness::measure(
            "all of it is read again, 5,000 rows",
            Duration::from_millis(8),
            TIMED_RUNS / 5,
            || {
                let mut view = view.borrow_mut();
                run(&mut view, "read_again");
                answer_to(&view.next_request().expect("all of it is due"))
            },
            |answer| {
                view.borrow_mut().take(answer);
                view.borrow().frame()
            },
        ),
    ];
    harness::print_table(&results);
    std::process::exit(harness::exit_status(&results));
}

/// How long `key` and the frame after it take, against a budget of so many `microseconds`.
fn measured(name: &str, microseconds: u64, key: impl Fn()) -> harness::Result {
    let budget = Duration::from_micros(microseconds);
    harness::measure(name, budget, TIMED_RUNS, || (), |()| key())
}

fn run(view: &mut View, action: &str) {
    view.run(Action::of_text(action).expect("it is an action"));
    std::hint::black_box(view.frame());
}

fn view_with_the_folders_open() -> View {
    let mapping = built_in("vim").expect("it is built in");
    let mut view = View::opening(None, Box::new(NoColors), mapping);
    view.take(reply(Answer::Document(document())));
    view.take(Input::Resize { rows: 50 });
    view.take(Input::Width { columns: 160 });
    run(&mut view, "tree");
    answer_all(&mut view);
    // It opened on the file of the document, in the first folder. With that closed each folder is one row.
    run(&mut view, "row first");
    run(&mut view, "go_out");
    for folder in (0..FOLDERS).rev() {
        run(&mut view, "row first");
        (0..folder).for_each(|_| run(&mut view, "row down"));
        run(&mut view, "go_in");
        answer_all(&mut view);
    }
    run(&mut view, "row first");
    view
}

/// One block of a file below the first folder, for the marks.
fn document() -> WireDocument {
    let block = WireBlock {
        number: 1,
        file: "folder_0/file_0007.rs".to_string(),
        kind: "file".to_string(),
        first_line: "one".to_string(),
        state: "shown".to_string(),
        reason: None,
        lines: (1, 1),
        text: "one\n".to_string(),
        version: "0".repeat(32),
        last_change: 0,
        finding: 0,
        unsaved: false,
        to_review: vec![],
        taken_out: vec![],
        brought: None,
        role: None,
    };
    WireDocument {
        name: "main".to_string(),
        list: 0,
        blocks: vec![block],
    }
}

fn answer_all(view: &mut View) {
    while let Some(request) = view.next_request() {
        view.take(answer_to(&request));
    }
}

/// What a core with these folders would say.
fn answer_to(request: &Request) -> Input {
    let Request::Inside { folders, files } = request else {
        panic!("the tree asks for nothing else: {request:?}");
    };
    let folders = folders.iter().map(|path| WireFolder {
        path: path.clone(),
        is: "there".to_string(),
        entries: entries_of(path),
        more: 0,
        reason: None,
    });
    let files = files.iter().map(|path| WireFileInside {
        file: path.clone(),
        is: "has_none".to_string(),
        definitions: Vec::new(),
        reason: None,
    });
    reply(Answer::Inside {
        folders: folders.collect(),
        files: files.collect(),
    })
}

fn entries_of(path: &str) -> Vec<WireEntry> {
    let entry = |name: String, is: &str| WireEntry {
        name,
        is: is.to_string(),
        ignored: false,
        leads_to: None,
    };
    if path.is_empty() {
        let names = (0..FOLDERS).map(|number| format!("folder_{number}"));
        names.map(|name| entry(name, "folder")).collect()
    } else {
        let names = (0..ENTRIES).map(|number| format!("file_{number:04}.rs"));
        names.map(|name| entry(name, "file")).collect()
    }
}

fn reply(answer: Answer) -> Input {
    Input::FromCore(Message::Reply(Reply::Ok(answer)))
}
