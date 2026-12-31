//! A core for the window's tests, served in memory, and a view settled on it.

use std::sync::Arc;
use std::time::{Duration, SystemTime};

use async_channel::Receiver;
use sorcerer_ide_view::color::GrammarColors;
use sorcerer_ide_view::keys::built_in::default_mapping;
use sorcerer_ide_view::link::in_process_core::{InProcessCore, InProcessParts};
use sorcerer_ide_view::link::in_process_core_link::InProcessCoreLink;
use sorcerer_ide_view::link::reading::FromTheLink;
use sorcerer_ide_view::link::settle::settle;
use sorcerer_ide_view::sorcerer_ide::agents::main::Agents;
use sorcerer_ide_view::sorcerer_ide::definitions::commands::{
    read_the_repository::read_the_repository, wait_for_a_reading::wait_for_a_reading,
};
use sorcerer_ide_view::sorcerer_ide::definitions::main::Definitions;
use sorcerer_ide_view::sorcerer_ide::documents::main::Documents;
use sorcerer_ide_view::sorcerer_ide::kernel::hex_start::HexStart;
use sorcerer_ide_view::sorcerer_ide::platform::adapters::fixed_clock::FixedClock;
use sorcerer_ide_view::sorcerer_ide::protocol::commands::answer::answer;
use sorcerer_ide_view::sorcerer_ide::protocol::main::Protocol;
use sorcerer_ide_view::sorcerer_ide::protocol::messages::{Reply, Request};
use sorcerer_ide_view::sorcerer_ide::review::main::Review;
use sorcerer_ide_view::sorcerer_ide::tasks::main::Tasks;
use sorcerer_ide_view::sorcerer_ide::workspace::commands::replace_node::{
    ReplaceNodeRequest, replace_node,
};
use sorcerer_ide_view::sorcerer_ide::workspace::main::{TestDisk, Workspace};
use sorcerer_ide_view::sorcerer_ide::workspace::queries::nodes::{NodesRequest, nodes};
use sorcerer_ide_view::sorcerer_ide::workspace::{Author, FilePath, HeldNode};
use sorcerer_ide_view::view::View;

use super::link::TestLink;

/// The 1,046 bytes of version A, whose version starts `5613ed51`.
pub const VERSION_A: &str = include_str!("../../../tests/fixtures/fixed_clock_a.rs.txt");

/// The path of version A from the repository's root.
pub const A_PATH: &str = "src/platform/adapters/fixed_clock.rs";

/// How long a test waits for any one reply before it fails: far longer than an answer in memory
/// takes, so it never decides a test that passes.
pub const WAIT: Duration = Duration::from_secs(10);

/// The first line of the function `now` of version A.
const NOW: &str = "fn now(&self) -> SystemTime {";

/// A core serving in memory on a thread of its own, its disk holding version A at [`A_PATH`],
/// with the protocol beside it to ask the core's own answer to a request.
pub struct TestCore {
    pub core: InProcessCore,
    /// To see what a save has written.
    pub disk: TestDisk,
    protocol: Arc<Protocol>,
    workspace: Arc<Workspace>,
    definitions: Arc<Definitions>,
}

/// A settled view, the link it settled on, and what the window is to be told of that link.
pub struct Settled {
    pub view: View,
    pub link: Arc<TestLink>,
    pub messages: Receiver<FromTheLink>,
}

impl TestCore {
    pub fn with_version_a() -> TestCore {
        TestCore::holding(VERSION_A)
    }

    /// The same with `text` in place of version A.
    pub fn holding(text: &str) -> TestCore {
        TestCore::holding_at(A_PATH, text)
    }

    /// The same with `text` in a file at `path`, and no other file.
    pub fn holding_at(path: &str, text: &str) -> TestCore {
        let (workspace, disk, announced) = Workspace::in_memory_announcing();
        disk.write(path, text);
        let workspace = Arc::new(workspace);
        let clock = Arc::new(FixedClock::at(SystemTime::UNIX_EPOCH));
        let agents = Arc::new(Agents::in_memory(Arc::clone(&clock) as Arc<_>));
        let documents = Arc::new(Documents::in_memory(Arc::clone(&workspace)));
        let definitions = Arc::new(Definitions::in_memory(Arc::clone(&workspace)));
        // The first reading is made here, so that no push of it comes at a moment that nobody chose.
        wait_for_a_reading(&definitions);
        read_the_repository(&definitions, |_| ()).unwrap();
        let review = Arc::new(Review::in_memory(
            Arc::clone(&workspace),
            Arc::clone(&agents),
            Arc::clone(&documents),
            Arc::clone(&clock) as Arc<_>,
        ));
        let tasks = Arc::new(Tasks::in_memory(
            Arc::clone(&documents),
            Arc::clone(&agents),
            clock,
        ));
        let protocol = Arc::new(Protocol::in_memory(
            Arc::clone(&workspace),
            agents,
            Arc::clone(&documents),
            Arc::clone(&definitions),
            Arc::clone(&review),
            Arc::clone(&tasks),
        ));
        let core = InProcessCore::serving(InProcessParts {
            protocol: Arc::clone(&protocol),
            workspace: Arc::clone(&workspace),
            documents,
            definitions: Arc::clone(&definitions),
            review,
            tasks,
            announced,
        })
        .unwrap();
        TestCore {
            core,
            disk,
            protocol,
            workspace,
            definitions,
        }
    }

    /// Reads the repository again, and tells nobody. A test calls it after it has put its files on the disk, before it opens
    /// a view.
    pub fn read_the_repository(&self) {
        read_the_repository(&self.definitions, |_| ()).unwrap();
    }

    /// A view of `main` that has settled, with `show` to add at the top, colored as the window
    /// colors it.
    pub fn settled_view(&self, show: &str) -> Settled {
        self.settled(View::opening(
            Some(show.to_string()),
            Box::new(GrammarColors::new()),
            default_mapping(),
        ))
    }

    /// `view`, which is about to open on `main`, once it has settled. The core shows nothing in `main` before.
    pub fn settled(&self, mut view: View) -> Settled {
        let link = InProcessCoreLink::watching(&self.core, "main").unwrap();
        settle(&mut view, &link, WAIT).unwrap();
        let (messages, for_the_window) = async_channel::unbounded();
        Settled {
            view,
            link: Arc::new(TestLink::of(link, messages)),
            messages: for_the_window,
        }
    }

    /// A view of the notes, as the window is given it: only the document of its link has come, and it asks for more once it
    /// is shown.
    pub fn notes(&self) -> Settled {
        let link = InProcessCoreLink::watching(&self.core, "notes").unwrap();
        let (messages, for_the_window) = async_channel::unbounded();
        let link = TestLink::of(link, messages);
        link.bring_the_reply();
        Settled {
            view: View::opening_the_notes(Box::new(GrammarColors::new()), default_mapping()),
            link: Arc::new(link),
            messages: for_the_window,
        }
    }

    /// Has `author` put a comment in the function `now` of version A. The push of it is on its way to every
    /// link that watches when this returns.
    pub fn change_now(&self, author: Author, comment: &str) {
        let file = FilePath::new(A_PATH).unwrap();
        let every_node = NodesRequest {
            file: file.clone(),
            kind: None,
            lines: None,
        };
        let now = nodes(&self.workspace, &every_node)
            .unwrap()
            .lines
            .into_iter()
            .find(|node| node.first_line == NOW)
            .expect("version A holds `now`");
        let request = ReplaceNodeRequest {
            node: HeldNode {
                position: now.id.position,
                version: HexStart::parse(&now.id.version.to_string()).unwrap(),
                hash: HexStart::parse(&now.id.hash.to_string()).unwrap(),
            },
            file,
            text: format!("{NOW}\n        // {comment}\n        self.time\n    }}"),
            author,
        };
        replace_node(&self.workspace, &request).unwrap();
    }

    /// The core's own text when asked for the file's own node of `file`, as the view asks it.
    pub fn refusal_of_the_file(&self, file: &str) -> String {
        let request = Request::Nodes {
            file: file.to_string(),
            kind: Some("file".to_string()),
            lines: None,
        };
        match answer(&self.protocol, request) {
            Reply::Refused(refusal) => refusal.text,
            Reply::Ok(answer) => panic!("expected a refusal, got {answer:?}"),
        }
    }
}
