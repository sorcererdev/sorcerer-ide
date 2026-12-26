//! A core for the view's tests: built in memory, its disk holding version A of `fixed_clock.rs`,
//! and served on a thread of its own until it is dropped.

use std::sync::Arc;
use std::time::SystemTime;

use sorcerer_ide::agents::main::Agents;
use sorcerer_ide::documents::main::Documents;
use sorcerer_ide::platform::adapters::fixed_clock::FixedClock;
use sorcerer_ide::protocol::commands::answer::answer;
use sorcerer_ide::protocol::main::Protocol;
use sorcerer_ide::protocol::messages::{Reply, Request, WireRefusal};
use sorcerer_ide::workspace::main::{TestDisk, Workspace};
use sorcerer_ide_view::link::in_process_core::InProcessCore;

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
/// own answer to a request, and the disk, to put files on it.
pub struct TestCore {
    pub core: InProcessCore,
    pub protocol: Arc<Protocol>,
    pub disk: TestDisk,
}

impl TestCore {
    /// A core whose disk holds version A at [`A_PATH`] and the system clock at
    /// [`SYSTEM_CLOCK_PATH`], with no document yet.
    pub fn with_version_a() -> TestCore {
        let (workspace, disk) = Workspace::in_memory();
        disk.write(A_PATH, VERSION_A);
        disk.write(SYSTEM_CLOCK_PATH, SYSTEM_CLOCK);
        let workspace = Arc::new(workspace);
        let clock = FixedClock::at(SystemTime::UNIX_EPOCH);
        let agents = Arc::new(Agents::in_memory(Arc::new(clock)));
        let documents = Arc::new(Documents::in_memory(Arc::clone(&workspace)));
        let protocol = Arc::new(Protocol::in_memory(workspace, agents, documents));
        let core = InProcessCore::serving(Arc::clone(&protocol)).unwrap();
        TestCore {
            core,
            protocol,
            disk,
        }
    }

    /// A link watching `main`, which records each request the core sees on it.
    pub fn watching_main(&self) -> RecordingLink {
        RecordingLink::watching(&self.core, "main").unwrap()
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
