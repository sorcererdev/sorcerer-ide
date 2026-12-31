//! The built program serving a repository of its own, and a connection to it.

use std::io::{BufRead, BufReader};
use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::sync::Arc;

use tempfile::TempDir;

use sorcerer_ide::agents::main::Agents;
use sorcerer_ide::definitions::main::Definitions;
use sorcerer_ide::documents::main::Documents;
use sorcerer_ide::platform::adapters::unix_core_sockets::UnixCoreSockets;
use sorcerer_ide::protocol::commands::{next_message::next_message, watch::watch};
use sorcerer_ide::protocol::main::{Protocol, Watched};
use sorcerer_ide::protocol::messages::{Answer, Message, Reply};
use sorcerer_ide::review::main::Review;
use sorcerer_ide::tasks::ToolsOfTasks;
use sorcerer_ide::tasks::main::Tasks;
use sorcerer_ide::workspace::main::Workspace;

#[path = "../../tests/support/the_program.rs"]
mod the_program;

use the_program::the_program;

/// The program, serving a repository in a temporary folder. It is ended when this is dropped, and the folder goes with it.
pub struct RunningCore {
    process: Child,
    /// The repository, and in it the folder of the core's sockets.
    folder: TempDir,
    /// Where it keeps its histories, outside the repository, which it watches.
    _histories: TempDir,
}

impl RunningCore {
    pub fn serving(repository: TempDir) -> RunningCore {
        let runtime = repository.path().join("x");
        std::fs::create_dir(&runtime).expect("a new folder");
        std::fs::set_permissions(&runtime, std::fs::Permissions::from_mode(0o700))
            .expect("a folder of our own");
        let histories = TempDir::new().expect("a temporary folder");
        let mut process = the_program(histories.path())
            .arg("serve")
            .current_dir(repository.path())
            .env("XDG_RUNTIME_DIR", &runtime)
            .stdout(Stdio::piped())
            .spawn()
            .expect("the program starts");
        wait_until_it_serves(&mut process);
        RunningCore {
            process,
            folder: repository,
            _histories: histories,
        }
    }

    /// The memory the core's process holds now, in bytes, as `ps` says.
    pub fn resident_bytes(&self) -> usize {
        let process = self.process.id().to_string();
        let said = Command::new("ps")
            .args(["-o", "rss=", "-p", &process])
            .output()
            .expect("ps runs");
        let kib = String::from_utf8_lossy(&said.stdout);
        kib.trim().parse::<usize>().expect("a number of KiB") * 1024
    }

    /// A connection that watches `document`, whose first reply is read.
    pub fn connection_to(&self, document: &str) -> Watched {
        let watched = watch(&client_of(self.folder.path()), document).expect("a connection");
        next_reply_on(&watched);
        watched
    }

    /// The folder of the repository.
    #[allow(dead_code, reason = "only the benchmark of finding changes its files")]
    pub fn folder(&self) -> &Path {
        self.folder.path()
    }
}

impl Drop for RunningCore {
    fn drop(&mut self) {
        let _ = self.process.kill();
        let _ = self.process.wait();
    }
}

/// The program prints its one line once a client can connect.
fn wait_until_it_serves(process: &mut Child) {
    let output = process.stdout.take().expect("the output is piped");
    let mut line = String::new();
    let read = BufReader::new(output).read_line(&mut line);
    assert!(read.is_ok() && line.starts_with("serving"), "{line:?}");
}

/// A client of the core that serves `folder`. Its own workspace and documents stay empty.
fn client_of(folder: &Path) -> Protocol {
    let root = std::fs::canonicalize(folder).expect("the folder is there");
    let sockets = UnixCoreSockets::in_folder(&folder.join("x/sorcerer-ide"), &root);
    let (workspace, _) = Workspace::real(root);
    let workspace = Arc::new(workspace);
    let agents = Arc::new(Agents::real(folder));
    let documents = Arc::new(Documents::real(Arc::clone(&workspace), folder));
    let definitions = Arc::new(Definitions::real(Arc::clone(&workspace)));
    let review = Arc::new(Review::real(
        Arc::clone(&workspace),
        Arc::clone(&agents),
        Arc::clone(&documents),
        folder,
    ));
    let tasks = Arc::new(Tasks::real(
        Arc::clone(&documents),
        Arc::clone(&agents),
        ToolsOfTasks::default(),
    ));
    Protocol::real(
        workspace,
        agents,
        documents,
        definitions,
        review,
        tasks,
        Arc::new(sockets),
    )
}

/// The next reply, with the pushes before it read and dropped.
pub fn next_reply_on(watched: &Watched) -> Answer {
    loop {
        match next_message(watched, None) {
            Ok(Some(Message::Push(_))) => {}
            Ok(Some(Message::Reply(Reply::Ok(answer)))) => return answer,
            other => panic!("expected a reply, got {other:?}"),
        }
    }
}
