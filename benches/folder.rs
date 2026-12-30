//! The benchmark of folders: times what one folder holds, and a reading of a large repository that has ignored files
//! beside its own, and holds each to a budget.
//!
//! Run it with `cargo bench -p sorcerer-ide --bench folder`. It makes a repository of 50,000 files in 2,500 folders in a
//! temporary folder, the same on every run, with a `target/` of 20,000 files and a `dist/` of 1,000 that Git ignores. It
//! exits with status 1 when a row is over its budget, unless `SORCERER_BENCH_REPORT_ONLY` is set (CI sets it).

#[path = "support/harness.rs"]
mod harness;

use std::path::Path;
use std::sync::Arc;
use std::time::{Duration, SystemTime};

use sorcerer_ide::agents::main::Agents;
use sorcerer_ide::definitions::commands::read_the_repository::read_the_repository;
use sorcerer_ide::definitions::main::Definitions;
use sorcerer_ide::documents::main::Documents;
use sorcerer_ide::platform::adapters::fixed_clock::FixedClock;
use sorcerer_ide::protocol::commands::answer::answer;
use sorcerer_ide::protocol::main::Protocol;
use sorcerer_ide::protocol::messages::{Answer, Reply, Request};
use sorcerer_ide::review::main::Review;
use sorcerer_ide::tasks::main::Tasks;
use sorcerer_ide::workspace::FolderPath;
use sorcerer_ide::workspace::main::Workspace;
use sorcerer_ide::workspace::queries::every_file::every_file;
use sorcerer_ide::workspace::queries::folder::folder;
use tempfile::TempDir;

use harness::{Result, measure};

const FOLDERS: usize = 2_500;
const FILES_IN_A_FOLDER: usize = 20;

/// An ignored folder as large as those that a build of Rust makes.
const LARGE: &str = "target/debug/deps";
const FILES_IN_THE_LARGE: usize = 20_000;

/// As many as are listed of an ignored folder, and as are given of any.
const FULL: &str = "dist";
const FILES_IN_THE_FULL: usize = 1_000;
/// A long file as people write them.
const REAL_CODE: &str = include_str!("../src/protocol/commands/answer.rs");

/// So many runs that one slow one is not the 99th percentile.
const RUNS_OF_A_FOLDER: usize = 300;
const RUNS_OF_A_READING: usize = 100;

fn main() {
    let repository = repository();
    let (workspace, _) = Workspace::real(repository.path().to_path_buf());
    let workspace = Arc::new(workspace);
    let results = [
        one_folder(&workspace, "", 5),
        one_folder(&workspace, "src/m7/p7", 2),
        one_folder(&workspace, FULL, 2),
        one_folder(&workspace, LARGE, 25),
        what_is_inside_20_folders(&workspace),
        one_reply_for_many_files(),
        one_reply_for_a_large_file(),
        the_list_of_files(&workspace),
        a_later_reading(&workspace),
    ];
    harness::print_table(&results);
    std::process::exit(harness::exit_status(&results));
}

/// 50,000 files with one function each, and beside them those that Git ignores.
fn repository() -> TempDir {
    let folder = TempDir::new().expect("a temporary folder");
    let root = folder.path();
    std::fs::create_dir(root.join(".git")).expect("a new folder");
    std::fs::write(root.join(".gitignore"), "/target\n/dist\n").expect("the file is written");
    for number in 0..FOLDERS {
        let path = format!("src/m{}/p{}", number / 50, number % 50);
        write_files(root, &path, "rs", FILES_IN_A_FOLDER);
    }
    write_files(root, FULL, "js", FILES_IN_THE_FULL);
    write_files(root, LARGE, "o", FILES_IN_THE_LARGE);
    folder
}

fn write_files(root: &Path, folder: &str, ending: &str, count: usize) {
    let folder = root.join(folder);
    std::fs::create_dir_all(&folder).expect("a new folder");
    for number in 0..count {
        let path = folder.join(format!("f{number}.{ending}"));
        std::fs::write(path, format!("fn f{number}() {{}}\n")).expect("the file is written");
    }
}

fn one_folder(workspace: &Workspace, path: &str, budget: u64) -> Result {
    let asked = FolderPath::new(path).expect("a path of a folder");
    let now = || folder(workspace, &asked).expect("the disk answers");
    let there = now().expect("the folder is there");
    let entries = there.entries.len() + there.more;
    let name = format!("the folder `{path}`, {entries} entries");
    let budget = Duration::from_millis(budget);
    measure(&name, budget, RUNS_OF_A_FOLDER, || (), |()| now())
}

/// What a window asks when it comes back with 20 folders open, of 50 entries each, from the request to the text of the
/// reply.
fn what_is_inside_20_folders(workspace: &Arc<Workspace>) -> Result {
    let protocol = protocol_over(workspace);
    let folders: Vec<String> = (0..20).map(|number| format!("src/m{number}")).collect();
    let request = Request::Inside {
        folders,
        files: Vec::new(),
    };
    let ask = || {
        let reply = answer(&protocol, request.clone());
        assert!(matches!(reply, Reply::Ok(Answer::Inside { .. })));
        serde_json::to_string(&reply).expect("the reply is written")
    };
    let budget = Duration::from_millis(10);
    let name = "`inside` for 20 folders of 50 entries";
    measure(name, budget, RUNS_OF_A_FOLDER, || (), |()| ask())
}

/// One reply to a window that asks for more than one reply may be: long files of real code, which are parsed each time.
fn one_reply_for_many_files() -> Result {
    let repository = TempDir::new().expect("a temporary folder");
    let files: Vec<String> = (0..50).map(|number| format!("f{number}.rs")).collect();
    for file in &files {
        std::fs::write(repository.path().join(file), REAL_CODE).expect("the file is written");
    }
    let (workspace, _) = Workspace::real(repository.path().to_path_buf());
    let protocol = protocol_over(&Arc::new(workspace));
    let request = Request::Inside {
        folders: Vec::new(),
        files,
    };
    let ask = || serde_json::to_string(&answer(&protocol, request.clone()));
    let name = format!(
        "one reply of `inside` for 50 files of {} bytes",
        REAL_CODE.len()
    );
    let budget = Duration::from_millis(30);
    measure(&name, budget, RUNS_OF_A_FOLDER, || (), |()| ask())
}

/// A reply for one file that is as the repository was read, with as many definitions as a file of 2 MB can have. An edit
/// after `space e q` waits for this one.
fn one_reply_for_a_large_file() -> Result {
    let repository = TempDir::new().expect("a temporary folder");
    let tables = (0..60_000).map(|number| format!("[table_{number}]\nname = \"a\"\n\n"));
    let text: String = tables.collect();
    std::fs::write(repository.path().join("large.toml"), &text).expect("the file is written");
    let (workspace, _) = Workspace::real(repository.path().to_path_buf());
    let workspace = Arc::new(workspace);
    let definitions = Definitions::real(Arc::clone(&workspace));
    read_the_repository(&definitions, |_| {}).expect("the files are listed");
    let protocol = protocol_with(&workspace, definitions);
    let request = Request::Inside {
        folders: Vec::new(),
        files: vec!["large.toml".to_string()],
    };
    let ask = || serde_json::to_string(&answer(&protocol, request.clone()));
    let length = text.len();
    let name = format!("one reply of `inside` for 60,000 tables in {length} bytes, not changed");
    let budget = Duration::from_millis(100);
    measure(&name, budget, RUNS_OF_A_READING, || (), |()| ask())
}

/// The protocol over the workspace on the disk. No other feature is asked anything.
fn protocol_over(workspace: &Arc<Workspace>) -> Protocol {
    protocol_with(workspace, Definitions::in_memory(Arc::clone(workspace)))
}

fn protocol_with(workspace: &Arc<Workspace>, definitions: Definitions) -> Protocol {
    let clock = Arc::new(FixedClock::at(SystemTime::UNIX_EPOCH));
    let agents = Arc::new(Agents::in_memory(Arc::clone(&clock) as Arc<_>));
    let documents = Arc::new(Documents::in_memory(Arc::clone(workspace)));
    let review = Review::in_memory(
        Arc::clone(workspace),
        Arc::clone(&agents),
        Arc::clone(&documents),
        Arc::clone(&clock) as Arc<_>,
    );
    let tasks = Tasks::in_memory(Arc::clone(&documents), Arc::clone(&agents), clock);
    Protocol::in_memory(
        Arc::clone(workspace),
        agents,
        documents,
        Arc::new(definitions),
        Arc::new(review),
        Arc::new(tasks),
    )
}

/// Every file on the disk, those that Git ignores too. It is a part of each reading.
fn the_list_of_files(workspace: &Workspace) -> Result {
    let listed = || every_file(workspace).expect("the disk answers");
    let every = listed();
    let (kept, ignored) = (every.kept.len(), every.ignored.len());
    let name = format!("the list of {kept} files and {ignored} ignored");
    let budget = Duration::from_millis(250);
    measure(&name, budget, RUNS_OF_A_READING, || (), |()| listed())
}

/// A reading of a repository in which nothing changed: every file is asked for its mark.
fn a_later_reading(workspace: &Arc<Workspace>) -> Result {
    let definitions = Definitions::real(Arc::clone(workspace));
    let read = || read_the_repository(&definitions, |_| ()).expect("the disk answers");
    read();
    let budget = Duration::from_millis(250);
    let runs = RUNS_OF_A_READING;
    measure(
        "a reading with nothing changed",
        budget,
        runs,
        || (),
        |()| read(),
    )
}
