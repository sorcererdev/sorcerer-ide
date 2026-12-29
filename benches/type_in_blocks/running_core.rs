//! The built program serving a repository of its own, and a connection that types in it as a window
//! does.

use std::io::{BufRead, BufReader};
use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::sync::Arc;

use tempfile::TempDir;

use sorcerer_ide::agents::main::Agents;
use sorcerer_ide::documents::main::Documents;
use sorcerer_ide::platform::adapters::unix_core_sockets::UnixCoreSockets;
use sorcerer_ide::protocol::commands::{ask::ask, next_message::next_message, watch::watch};
use sorcerer_ide::protocol::main::{Protocol, Watched};
use sorcerer_ide::protocol::messages::{
    Answer, Message, Push, Reply, Request, WireBlock, WireBlockEdit, WirePlace,
};
use sorcerer_ide::workspace::main::Workspace;

use crate::sample::Sample;

const MAIN: &str = "main";

/// The program, serving a repository that holds one sample. It is ended when this is dropped.
pub struct RunningCore {
    process: Child,
    /// The repository, and in it the folder of the core's sockets.
    folder: TempDir,
}

impl RunningCore {
    pub fn serving(sample: &Sample) -> RunningCore {
        let folder = sample.repository();
        let runtime = folder.path().join("x");
        std::fs::create_dir(&runtime).expect("a new folder");
        std::fs::set_permissions(&runtime, std::fs::Permissions::from_mode(0o700))
            .expect("a folder of our own");
        let mut process = Command::new(env!("CARGO_BIN_EXE_sorcerer-ide"))
            .arg("serve")
            .current_dir(folder.path())
            .env("XDG_RUNTIME_DIR", &runtime)
            .stdout(Stdio::piped())
            .spawn()
            .expect("the program starts");
        wait_until_it_serves(&mut process);
        RunningCore { process, folder }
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

/// A connection that watches `main`, with the sample as its one block, and types in it.
pub struct TypingWindow {
    watched: Watched,
    block: WireBlock,
    at: usize,
    group: Option<u64>,
}

impl TypingWindow {
    pub fn onto(core: &RunningCore, sample: &Sample) -> TypingWindow {
        let watched = watch(&client_of(core.folder.path()), MAIN).expect("a connection");
        next_reply_on(&watched);
        let block = the_whole_file_added(&watched);
        TypingWindow {
            watched,
            block,
            at: sample.at,
            group: None,
        }
    }

    /// Types one letter after the last, and returns once the reply is read. All are one undo.
    pub fn type_a_key(&mut self) {
        let typed = Request::TypeInBlocks {
            document: MAIN.to_string(),
            edits: vec![WireBlockEdit {
                block: self.block.number,
                version: self.block.version.clone(),
                last_change: self.block.last_change,
                finding: self.block.finding,
                range: (self.at, self.at),
                text: "x".to_string(),
            }],
            group: self.group,
        };
        ask(&self.watched, &typed).expect("the request is written");
        let Answer::Typed { group, changes, .. } = next_reply_on(&self.watched) else {
            panic!("expected the key to be typed");
        };
        let last = changes.into_iter().next_back().expect("the key's change");
        self.block.version = last.new;
        self.block.last_change = last.number;
        self.at += 1;
        self.group = Some(group);
    }

    /// Reads the next push. After a key whose pushes before it are read, it is the key's own.
    pub fn read_a_push(&self) {
        let message = next_message(&self.watched, None);
        assert!(matches!(message, Ok(Some(Message::Push(_)))), "{message:?}");
    }
}

/// A client of the core that serves `folder`. Its own workspace and documents stay empty.
fn client_of(folder: &Path) -> Protocol {
    let root = std::fs::canonicalize(folder).expect("the folder is there");
    let sockets = UnixCoreSockets::in_folder(&folder.join("x/sorcerer-ide"), &root);
    let (workspace, _) = Workspace::real(root);
    let workspace = Arc::new(workspace);
    let documents = Arc::new(Documents::real(Arc::clone(&workspace), folder));
    Protocol::real(
        workspace,
        Arc::new(Agents::real()),
        documents,
        Arc::new(sockets),
    )
}

fn the_whole_file_added(watched: &Watched) -> WireBlock {
    let file = Sample::path().as_str().to_string();
    let whole_file = Request::Nodes {
        file: file.clone(),
        kind: Some("file".to_string()),
        lines: None,
    };
    ask(watched, &whole_file).expect("the request is written");
    let Answer::Nodes(nodes) = next_reply_on(watched) else {
        panic!("expected the nodes");
    };
    let add = Request::AddBlock {
        document: MAIN.to_string(),
        file,
        node: nodes[0].node.clone(),
        place: WirePlace::Top,
    };
    ask(watched, &add).expect("the request is written");
    let Answer::BlockAdded { block } = next_reply_on(watched) else {
        panic!("expected the block");
    };
    // The core tells of the new block right after its reply. Read here, it is not taken for a key's push.
    let told = next_message(watched, None);
    assert!(
        matches!(told, Ok(Some(Message::Push(Push::BlocksChanged { .. })))),
        "{told:?}"
    );
    block
}

/// The next reply, with the pushes before it read and dropped.
fn next_reply_on(watched: &Watched) -> Answer {
    loop {
        match next_message(watched, None) {
            Ok(Some(Message::Push(_))) => {}
            Ok(Some(Message::Reply(Reply::Ok(answer)))) => return answer,
            other => panic!("expected a reply, got {other:?}"),
        }
    }
}
