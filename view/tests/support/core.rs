//! A core for the view's tests: built in memory, its disk holding version A of `fixed_clock.rs`,
//! and served on threads of its own until it is dropped.

use std::sync::Arc;
use std::time::SystemTime;

use sorcerer_ide::agents::main::Agents;
use sorcerer_ide::documents::main::Documents;
use sorcerer_ide::kernel::hex_start::HexStart;
use sorcerer_ide::platform::adapters::fixed_clock::FixedClock;
use sorcerer_ide::protocol::commands::answer::answer;
use sorcerer_ide::protocol::main::Protocol;
use sorcerer_ide::protocol::messages::{Reply, Request, WireRefusal};
use sorcerer_ide::workspace::commands::replace_node::{ReplaceNodeRequest, replace_node};
use sorcerer_ide::workspace::main::{TestDisk, Workspace};
use sorcerer_ide::workspace::queries::nodes::{NodesRequest, nodes};
use sorcerer_ide::workspace::{Author, FilePath, HeldNode, NodeLine, SessionNumber};
use sorcerer_ide_view::link::in_process_core::{InProcessCore, InProcessParts};

use super::recording_link::RecordingLink;

/// The 1,046 bytes of version A, whose version starts `5613ed51`.
pub const VERSION_A: &str = include_str!("../../../tests/fixtures/fixed_clock_a.rs.txt");

/// The path of version A from the repository's root.
pub const A_PATH: &str = "src/platform/adapters/fixed_clock.rs";

/// A second file to show: the system clock.
pub const SYSTEM_CLOCK: &str = include_str!("../../../tests/fixtures/system_clock.rs.txt");

/// Where the second file stands.
pub const SYSTEM_CLOCK_PATH: &str = "src/platform/adapters/system_clock.rs";

/// A core serving in memory, with what a test needs beside it: the protocol, to ask the core's
/// own answer to a request, the workspace, to change files as an agent does, and the disk, to put
/// files on it.
pub struct TestCore {
    pub core: InProcessCore,
    pub protocol: Arc<Protocol>,
    pub workspace: Arc<Workspace>,
    pub disk: TestDisk,
}

impl TestCore {
    /// A core whose disk holds version A at [`A_PATH`] and the system clock at
    /// [`SYSTEM_CLOCK_PATH`], with no document yet.
    pub fn with_version_a() -> TestCore {
        let (workspace, disk, announced) = Workspace::in_memory_announcing();
        disk.write(A_PATH, VERSION_A);
        disk.write(SYSTEM_CLOCK_PATH, SYSTEM_CLOCK);
        let workspace = Arc::new(workspace);
        let clock = FixedClock::at(SystemTime::UNIX_EPOCH);
        let agents = Arc::new(Agents::in_memory(Arc::new(clock)));
        let documents = Arc::new(Documents::in_memory(Arc::clone(&workspace)));
        let protocol = Arc::new(Protocol::in_memory(
            Arc::clone(&workspace),
            agents,
            Arc::clone(&documents),
        ));
        let core = InProcessCore::serving(InProcessParts {
            protocol: Arc::clone(&protocol),
            workspace: Arc::clone(&workspace),
            documents,
            announced,
        })
        .unwrap();
        TestCore {
            core,
            protocol,
            workspace,
            disk,
        }
    }

    /// A link watching `main`, which records each request the core sees on it.
    pub fn watching_main(&self) -> RecordingLink {
        RecordingLink::watching(&self.core, "main").unwrap()
    }

    /// Has an agent, `session 1`, put `text` in place of the node of `file` that starts with the line
    /// `first_line`: the outermost, when several do. With `pub fn at(time: SystemTime) -> Self {` it
    /// is the whole function `at` of version A, without its doc comment.
    ///
    /// The change is made when this returns. The push of it may still be on its way to the links:
    /// `Desk::take_pushes_up_to` waits for it.
    pub fn agent_replaces(&self, file: &str, first_line: &str, text: &str) {
        let file = FilePath::new(file).unwrap();
        let request = ReplaceNodeRequest {
            node: held(&self.node_starting_with(&file, first_line)),
            file,
            text: text.to_string(),
            author: Author::Session(SessionNumber::FIRST),
        };
        replace_node(&self.workspace, &request).unwrap();
    }

    fn node_starting_with(&self, file: &FilePath, first_line: &str) -> NodeLine {
        let every_node = NodesRequest {
            file: file.clone(),
            kind: None,
            lines: None,
        };
        nodes(&self.workspace, &every_node)
            .unwrap()
            .into_iter()
            .find(|node| node.first_line == first_line)
            .unwrap_or_else(|| panic!("no node of {file} starts with `{first_line}`"))
    }

    /// The core's own refusal when asked for the file's own node of `file`, as the view asks it.
    pub fn refusal_of_the_file(&self, file: &str) -> WireRefusal {
        let request = Request::Nodes {
            file: file.to_string(),
            kind: Some("file".to_string()),
            lines: None,
        };
        match answer(&self.protocol, request) {
            Reply::Refused(refusal) => refusal,
            Reply::Ok(answer) => panic!("expected a refusal, got {answer:?}"),
        }
    }
}

/// The node's id as an author holds it after reading it.
fn held(node: &NodeLine) -> HeldNode {
    let start = |digits: String| HexStart::parse(&digits).unwrap();
    HeldNode {
        position: node.id.position,
        version: start(node.id.version.to_string()),
        hash: start(node.id.hash.to_string()),
    }
}
