//! The built program serving a repository of its own, and a connection that types in it as a window
//! does.

use std::io::{BufRead, BufReader};
use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::sync::Arc;
use std::time::{Duration, Instant};

use tempfile::TempDir;

use sorcerer_ide::agents::main::Agents;
use sorcerer_ide::definitions::main::Definitions;
use sorcerer_ide::documents::main::Documents;
use sorcerer_ide::platform::adapters::unix_core_sockets::UnixCoreSockets;
use sorcerer_ide::protocol::commands::{ask::ask, next_message::next_message, watch::watch};
use sorcerer_ide::protocol::main::{Protocol, Watched};
use sorcerer_ide::protocol::messages::{
    Answer, Message, Push, Reply, Request, WireBlock, WireBlockEdit, WireNodeLine, WirePlace,
};
use sorcerer_ide::review::main::Review;
use sorcerer_ide::tasks::main::Tasks;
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

/// A connection that watches `main`, with the sample or ten functions of it as its blocks, and types in one.
pub struct TypingWindow {
    watched: Watched,
    block: WireBlock,
    at: usize,
    group: Option<u64>,
}

impl TypingWindow {
    /// With the whole sample as the one block.
    pub fn onto(core: &RunningCore, sample: &Sample) -> TypingWindow {
        TypingWindow::adding(core, sample, |watched| nodes_of(watched, "file"))
    }

    /// With ten functions of the sample as the blocks.
    pub fn onto_ten_functions(core: &RunningCore, sample: &Sample) -> TypingWindow {
        TypingWindow::adding(core, sample, |watched| {
            sample.ten_of(nodes_of(watched, "function_item"), |function| {
                function.lines
            })
        })
    }

    /// Adds the nodes that `chosen` gives, and types in the one that has the sample's place.
    fn adding(
        core: &RunningCore,
        sample: &Sample,
        chosen: impl Fn(&Watched) -> Vec<WireNodeLine>,
    ) -> TypingWindow {
        let watched = watch(&client_of(core.folder.path()), MAIN).expect("a connection");
        next_reply_on(&watched);
        let nodes = chosen(&watched);
        let blocks = nodes.iter().map(|node| added(&watched, node));
        let blocks: Vec<WireBlock> = blocks.collect();
        let mut with_places = blocks
            .into_iter()
            .filter_map(|block| Some((sample.place_in(block.lines)?, block)));
        let (at, block) = with_places.next().expect("one block has the place");
        TypingWindow {
            watched,
            block,
            at,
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

    /// Reads the pushes that come within `time`, and returns when it is over.
    pub fn read_pushes_for(&self, time: Duration) {
        let end = Instant::now() + time;
        while let Some(message) = next_message(&self.watched, Some(end)).expect("a connection") {
            assert!(matches!(message, Message::Push(_)), "{message:?}");
        }
    }

    /// Reads the next push. After a key whose pushes before it are read, it is the key's own.
    pub fn read_a_push(&self) {
        next_push_on(&self.watched);
    }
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
        Vec::new(),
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

/// The nodes of one kind in the sample, as the core has them.
fn nodes_of(watched: &Watched, kind: &str) -> Vec<WireNodeLine> {
    let request = Request::Nodes {
        file: Sample::path().as_str().to_string(),
        kind: Some(kind.to_string()),
        lines: None,
    };
    ask(watched, &request).expect("the request is written");
    let Answer::Nodes(nodes) = next_reply_on(watched) else {
        panic!("expected the nodes");
    };
    nodes
}

fn added(watched: &Watched, node: &WireNodeLine) -> WireBlock {
    let add = Request::AddBlock {
        document: MAIN.to_string(),
        file: Sample::path().as_str().to_string(),
        node: Some(node.node.clone()),
        place: WirePlace::Bottom,
    };
    ask(watched, &add).expect("the request is written");
    let Answer::BlockAdded { block, .. } = next_reply_on(watched) else {
        panic!("expected the block");
    };
    // The core tells of the new block right after its reply. Read here, it is not taken for a key's push.
    let told = next_push_on(watched);
    assert!(matches!(told, Push::BlocksChanged { .. }), "{told:?}");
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

/// The next push about the document. That the list of the repository was read is passed over: the core tells it of
/// itself soon after it starts.
fn next_push_on(watched: &Watched) -> Push {
    loop {
        match next_message(watched, None) {
            Ok(Some(Message::Push(Push::ListRead { .. }))) => {}
            Ok(Some(Message::Push(push))) => return push,
            other => panic!("expected a push, got {other:?}"),
        }
    }
}
