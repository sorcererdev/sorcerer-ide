//! A core for the view's tests: built in memory, its disk holding version A of `fixed_clock.rs`,
//! and served on threads of its own until it is dropped.

use std::sync::Arc;
use std::time::SystemTime;

use sorcerer_ide::agents::main::Agents;
use sorcerer_ide::definitions::commands::{
    read_the_repository::read_the_repository, wait_for_a_reading::wait_for_a_reading,
};
use sorcerer_ide::definitions::main::Definitions;
use sorcerer_ide::documents::commands::add_blocks::{
    AddBlocksRequest, AddedOrNot, BlockToAdd, add_blocks,
};
use sorcerer_ide::documents::commands::offer_blocks::{
    OfferBlocksRequest, OfferedOrNot, offer_blocks,
};
use sorcerer_ide::documents::commands::remove_blocks::{
    RemoveBlocksRequest, RemovedOrNot, remove_blocks,
};
use sorcerer_ide::documents::main::Documents;
use sorcerer_ide::documents::{AgentNamed, BlockNumber, DocumentName, Place, Why};
use sorcerer_ide::history::commands::note_the_held_files::note_the_held_files;
use sorcerer_ide::history::commands::record_the_next::{Recorded, record_the_next};
use sorcerer_ide::history::main::History;
use sorcerer_ide::kernel::hex_start::HexStart;
use sorcerer_ide::platform::adapters::fixed_clock::FixedClock;
use sorcerer_ide::protocol::commands::answer::answer;
use sorcerer_ide::protocol::commands::pass_told_on::pass_told_on;
use sorcerer_ide::protocol::commands::push_list_read::push_list_read;
use sorcerer_ide::protocol::commands::send::send;
use sorcerer_ide::protocol::main::Protocol;
use sorcerer_ide::protocol::messages::{
    Answer, Message, Push, Reply, Request, WireNode, WirePlace, WireRefusal,
};
use sorcerer_ide::review::main::Review;
use sorcerer_ide::tasks::main::Tasks;
use sorcerer_ide::workspace::commands::create_file::{CreateFileRequest, create_file};
use sorcerer_ide::workspace::commands::delete_node::{DeleteNodeRequest, delete_node};
use sorcerer_ide::workspace::commands::insert_node::{InsertNodeRequest, insert_node};
use sorcerer_ide::workspace::commands::replace_node::{ReplaceNodeRequest, replace_node};
use sorcerer_ide::workspace::commands::settle::settle;
use sorcerer_ide::workspace::main::{TestDisk, Workspace};
use sorcerer_ide::workspace::queries::nodes::{NodesRequest, nodes};
use sorcerer_ide::workspace::{Author, Beside, Event, FilePath, HeldNode, NodeLine, SessionNumber};
use sorcerer_ide_view::link::in_process_core::{InProcessCore, InProcessParts};

use super::recording_link::RecordingLink;
use super::task_agents::TaskAgents;

/// The 1,046 bytes of version A, whose version starts `5613ed51`.
pub const VERSION_A: &str = include_str!("../../../tests/fixtures/fixed_clock_a.rs.txt");

/// The path of version A from the repository's root.
pub const A_PATH: &str = "src/platform/adapters/fixed_clock.rs";

/// A second file to show: the system clock.
pub const SYSTEM_CLOCK: &str = include_str!("../../../tests/fixtures/system_clock.rs.txt");

/// Where the second file stands.
pub const SYSTEM_CLOCK_PATH: &str = "src/platform/adapters/system_clock.rs";

/// A document that no test watches, and its one file: see [`TestCore::wait_until_all_is_told_of`].
const MARKS: &str = "marks";
const MARKS_PATH: &str = "marks.txt";
/// Whether `message` tells what is to review in the file of the marks, which is every link's to hear. No test has an
/// agent in that file.
pub fn is_of_the_marks(message: &Message) -> bool {
    matches!(message, Message::Push(Push::ToReview { file, .. }) if file == MARKS_PATH)
}

/// A core serving in memory, with what a test needs beside it: the protocol, to ask the core's
/// own answer to a request, the workspace, to change files as an agent does, and the disk, to put
/// files on it.
pub struct TestCore {
    pub core: InProcessCore,
    pub protocol: Arc<Protocol>,
    pub workspace: Arc<Workspace>,
    pub documents: Arc<Documents>,
    pub definitions: Arc<Definitions>,
    pub review: Arc<Review>,
    pub history: Arc<History>,
    pub disk: TestDisk,
    pub task_agents: TaskAgents,
}

impl TestCore {
    /// A core whose disk holds version A at [`A_PATH`] and the system clock at
    /// [`SYSTEM_CLOCK_PATH`], with no document yet.
    pub fn with_version_a() -> TestCore {
        let (parts, disk, task_agents, history) = parts_over_version_a();
        let protocol = Arc::clone(&parts.protocol);
        let workspace = Arc::clone(&parts.workspace);
        let documents = Arc::clone(&parts.documents);
        let definitions = Arc::clone(&parts.definitions);
        let review = Arc::clone(&parts.review);
        TestCore {
            core: InProcessCore::serving(parts).unwrap(),
            protocol,
            workspace,
            documents,
            definitions,
            review,
            history,
            disk,
            task_agents,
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
    /// It keeps its place among the other messages, whichever thread is faster. It comes after the
    /// reply to what a link asked before, held or not; and when this returns, the push of it is in
    /// line on every link that watches `main`, before the reply to what is asked next. So is what is to review of it.
    ///
    /// The core refuses an agent while the text does not parse, and that fails the test. So with `(` typed
    /// into version A, the agent has to act before the `(` is sent.
    #[track_caller]
    pub fn agent_replaces(&self, file: &str, first_line: &str, text: &str) {
        self.agent_replaces_in("main", file, first_line, text);
    }

    /// Has an agent put `text` on lines of its own above that node, as [`TestCore::agent_replaces`] does in its place.
    #[track_caller]
    pub fn agent_puts_above(&self, file: &str, first_line: &str, text: &str) {
        self.told_of_in("main", file, || {
            self.put_above_by_an_agent(file, first_line, text)
        });
    }

    /// Has an agent take that node out, with the comments above it.
    #[track_caller]
    pub fn agent_takes_out(&self, file: &str, first_line: &str) {
        self.told_of_in("main", file, || {
            self.taken_out_by_an_agent(file, first_line)
        });
    }

    /// Has an agent make `file`, which no block shows, with `text`.
    pub fn agent_makes_a_file(&self, file: &str, text: &str) {
        let request = CreateFileRequest {
            file: FilePath::new(file).unwrap(),
            text: text.to_string(),
            author: Author::Session(SessionNumber::FIRST),
        };
        create_file(&self.workspace, &request).unwrap();
    }

    /// Has an agent, `session 1`, show the node of `file` that starts with the line `first_line` at the bottom of `main`,
    /// and tells every link that watches, as the core's program does on a thread of its own. It gives the block that
    /// shows the node then.
    pub fn agent_brings(&self, file: &str, first_line: &str, why: &str) -> BlockNumber {
        let file = FilePath::new(file).unwrap();
        let asked = BlockToAdd {
            node: Some(held(&self.node_starting_with(&file, first_line))),
            file,
            why: Why::read(why).unwrap().0,
        };
        let request = AddBlocksRequest {
            document: DocumentName::main(),
            agent: the_agent(),
            blocks: vec![asked],
            place: Place::Bottom,
        };
        let answers = add_blocks(&self.documents, &request).unwrap();
        pass_told_on(&self.protocol);
        match &answers[0] {
            AddedOrNot::Added(block) | AddedOrNot::ShownAlready(block) => block.number,
            AddedOrNot::Refused(refusal) => panic!("{refusal:?}"),
        }
    }

    /// Has the same agent offer that node in place of showing it. Nobody is told.
    pub fn agent_offers(&self, file: &str, first_line: &str, why: &str) {
        let file = FilePath::new(file).unwrap();
        let asked = BlockToAdd {
            node: Some(held(&self.node_starting_with(&file, first_line))),
            file,
            why: Why::read(why).unwrap().0,
        };
        let request = OfferBlocksRequest {
            agent: the_agent(),
            blocks: vec![asked],
        };
        let answers = offer_blocks(&self.documents, &request).unwrap();
        assert!(
            matches!(answers[..], [OfferedOrNot::Offered(_)]),
            "{answers:?}"
        );
    }

    /// Has the same agent take `block` out of `main`, and tells of it.
    pub fn agent_takes_out_the_block(&self, block: BlockNumber) {
        let answers = self.agent_asks_to_take_out(block);
        assert!(
            matches!(answers[..], [RemovedOrNot::Removed { .. }]),
            "{answers:?}"
        );
    }

    /// The same, for a block that the core may refuse to take out.
    pub fn agent_asks_to_take_out(&self, block: BlockNumber) -> Vec<RemovedOrNot> {
        let request = RemoveBlocksRequest {
            document: DocumentName::main(),
            agent: the_agent(),
            blocks: vec![block],
        };
        let answers = remove_blocks(&self.documents, &request).unwrap();
        pass_told_on(&self.protocol);
        answers
    }

    /// Reads what is other in the repository than when it was last read, on this thread, and tells every link that
    /// watches. A test calls it after it has put its files on the disk: a look of the view then finds nothing new.
    pub fn read_the_repository(&self) {
        let tell = |what| push_list_read(&self.protocol, what);
        read_the_repository(&self.definitions, tell).unwrap();
    }

    /// Has the history keep each file that is held as it is on the disk, as the program does when the core starts. Nothing
    /// that is done here later is kept.
    pub fn has_the_held_files_kept(&self) {
        note_the_held_files(&self.history);
        while record_the_next(&self.history) == Recorded::Done {}
    }

    /// Waits until all is told of what was done to `file` and answered so far. Every link that watches then has
    /// it in line: the changes, and which nodes the blocks are once the typed text was parsed.
    ///
    /// The file is settled here, unless the core has done it already, so nothing more is announced of it. What is
    /// announced is told in order. So once a link was told of a change made after that, which is one to a file of
    /// this method's own in a document of its own, all that was announced before is told too.
    ///
    /// A link on `main` waits for it: what is to review in that file is told to every link. It hears each change to
    /// `main` on the way there, so it fails after 10 seconds in which nothing came, however much is in line.
    #[track_caller]
    pub fn wait_until_all_is_told_of(&self, file: &str) {
        settle(&self.workspace, &FilePath::new(file).unwrap()).unwrap();
        self.open_the_marks();
        // One change there and one back, so that the next wait finds the file as this one did.
        self.agent_replaces_in("main", MARKS_PATH, "a mark", "another\n");
        self.agent_replaces_in("main", MARKS_PATH, "another", "a mark\n");
    }

    /// Makes the file of the marks and shows it in their document, the first time.
    fn open_the_marks(&self) {
        if self.disk.read(MARKS_PATH).is_none() {
            RecordingLink::watching(&self.core, MARKS)
                .unwrap()
                .next_soon();
            self.disk.write(MARKS_PATH, "a mark\n");
            self.add_at_the_bottom_of(MARKS, MARKS_PATH, "a mark");
        }
    }

    /// As [`TestCore::agent_replaces`], told to those who watch `document`.
    #[track_caller]
    fn agent_replaces_in(&self, document: &str, file: &str, first_line: &str, text: &str) {
        self.told_of_in(document, file, || {
            self.replaced_by_an_agent(file, first_line, text)
        });
    }

    /// Has an agent make a change to `file`, which gives its number, and waits until those who watch `document` have
    /// it in line. The review follows a change only after those were told of it, so this waits for that too: what a test
    /// asks of the review next has the change.
    #[track_caller]
    fn told_of_in(&self, document: &str, file: &str, change: impl FnOnce() -> u64) {
        let watching = RecordingLink::watching(&self.core, document).unwrap();
        // The core takes one request at a time: with this reply come, it has answered all before it.
        let document = watching.next_soon();
        let number = change();
        // It tells every link that watches in one step: what this one is told, all have in line.
        let blocks = shown_blocks_of(file, &document);
        let is_all_told = || {
            watching.has_told_of_change(number, &blocks)
                && watching.has_told_what_is_to_review(file, number)
        };
        while !is_all_told() {
            watching.next_soon();
        }
    }

    /// Makes the agent's change, and gives its number.
    fn replaced_by_an_agent(&self, file: &str, first_line: &str, text: &str) -> u64 {
        let file = FilePath::new(file).unwrap();
        let request = ReplaceNodeRequest {
            node: held(&self.node_starting_with(&file, first_line)),
            file,
            text: text.to_string(),
            author: Author::Session(SessionNumber::FIRST),
        };
        number_of_the_change(&replace_node(&self.workspace, &request).unwrap().events)
    }

    /// Makes the agent's insert, and gives its number.
    fn put_above_by_an_agent(&self, file: &str, first_line: &str, text: &str) -> u64 {
        let file = FilePath::new(file).unwrap();
        let request = InsertNodeRequest {
            beside: Beside::Before(held(&self.node_starting_with(&file, first_line))),
            file,
            text: text.to_string(),
            author: Author::Session(SessionNumber::FIRST),
        };
        number_of_the_change(&insert_node(&self.workspace, &request).unwrap().events)
    }

    /// Makes the agent's deletion, and gives its number.
    fn taken_out_by_an_agent(&self, file: &str, first_line: &str) -> u64 {
        let file = FilePath::new(file).unwrap();
        let request = DeleteNodeRequest {
            node: held(&self.node_starting_with(&file, first_line)),
            file,
            author: Author::Session(SessionNumber::FIRST),
        };
        number_of_the_change(&delete_node(&self.workspace, &request).unwrap().events)
    }

    /// Has an agent put `text` in place of the function number `which` of `file`, counted from 0 and around its end.
    /// Nothing is done where the file does not parse or has no function, as an agent is refused there.
    pub fn agent_tries_to_replace_a_function(&self, file: &str, which: usize, text: &str) {
        let file = FilePath::new(file).unwrap();
        let Some(node) = self.function_number(&file, which) else {
            return;
        };
        let request = ReplaceNodeRequest {
            node,
            file,
            text: text.to_string(),
            author: Author::Session(SessionNumber::FIRST),
        };
        let _ = replace_node(&self.workspace, &request);
    }

    /// The same with nothing in the place of the function.
    pub fn agent_tries_to_take_out_a_function(&self, file: &str, which: usize) {
        let file = FilePath::new(file).unwrap();
        let Some(node) = self.function_number(&file, which) else {
            return;
        };
        let request = DeleteNodeRequest {
            node,
            file,
            author: Author::Session(SessionNumber::FIRST),
        };
        let _ = delete_node(&self.workspace, &request);
    }

    /// Function number `which` of `file`, counted from 0 and around its end, or `None` where there is none to be found.
    fn function_number(&self, file: &FilePath, which: usize) -> Option<HeldNode> {
        let functions = NodesRequest {
            file: file.clone(),
            kind: Some("function_item".to_string()),
            lines: None,
        };
        let functions = nodes(&self.workspace, &functions).ok()?;
        functions.lines.iter().cycle().nth(which).map(held)
    }

    fn node_starting_with(&self, file: &FilePath, first_line: &str) -> NodeLine {
        let every_node = NodesRequest {
            file: file.clone(),
            kind: None,
            lines: None,
        };
        nodes(&self.workspace, &every_node)
            .unwrap()
            .lines
            .into_iter()
            .find(|node| node.first_line == first_line)
            .unwrap_or_else(|| panic!("no node of {file} starts with `{first_line}`"))
    }

    /// Has another client add to `main`, at the bottom, the node of `file` that starts with the line
    /// `first_line`: the outermost, when several do. With the file's own first line that is the whole file.
    /// Every link that watches `main` is told of it.
    pub fn add_at_the_bottom(&self, file: &str, first_line: &str) {
        self.add_at_the_bottom_of("main", file, first_line);
    }

    /// Has another client add to `main`, at the bottom, the whole of `file`, which may have no text.
    pub fn add_the_file_at_the_bottom(&self, file: &str) {
        self.add_to("main", file, None);
    }

    fn add_at_the_bottom_of(&self, document: &str, file: &str, first_line: &str) {
        let node = self.wire_node_starting_with(file, first_line);
        self.add_to(document, file, Some(node));
    }

    /// The `node` of `file` at the bottom of `document`, or the whole file for `None`.
    fn add_to(&self, document: &str, file: &str, node: Option<WireNode>) {
        let add = Request::AddBlock {
            document: document.to_string(),
            file: file.to_string(),
            node,
            at: None,
            place: WirePlace::Bottom,
        };
        let added = send(&self.protocol, &add).unwrap();
        assert!(
            matches!(added, Reply::Ok(Answer::BlockAdded { .. })),
            "{added:?}"
        );
    }

    fn wire_node_starting_with(&self, file: &str, first_line: &str) -> WireNode {
        let every_node = Request::Nodes {
            file: file.to_string(),
            kind: None,
            lines: None,
        };
        let Reply::Ok(Answer::Nodes(lines)) = answer(&self.protocol, every_node) else {
            panic!("expected the nodes of {file}");
        };
        let node = lines.iter().find(|line| line.first_line == first_line);
        node.unwrap_or_else(|| panic!("no node of {file} starts with `{first_line}`"))
            .node
            .clone()
    }

    /// Has another client take block number `block` out of `main`. Every link that watches `main` is told of
    /// it.
    pub fn remove_elsewhere(&self, block: u64) {
        let remove = Request::RemoveBlock {
            document: "main".to_string(),
            block,
        };
        let removed = send(&self.protocol, &remove).unwrap();
        assert!(
            matches!(removed, Reply::Ok(Answer::BlockRemoved { .. })),
            "{removed:?}"
        );
    }

    /// Waits until each push that was made before this call is in the queues of the links.
    ///
    /// The core that serves in this process puts a push behind the request that it answers, so the reply to a key can be
    /// there a moment before what the key changed. It takes one call after another: once it has answered this one, it
    /// has passed on all that was before it.
    pub fn wait_until_the_pushes_are_out(&self) {
        send(&self.protocol, &Request::UnsavedFiles).unwrap();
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

/// What a [`TestCore`] is served from, for a test that does something to it before it is served: the
/// disk holds version A at [`A_PATH`] and the system clock at [`SYSTEM_CLOCK_PATH`].
pub fn parts_over_version_a() -> (InProcessParts, TestDisk, TaskAgents, Arc<History>) {
    let (workspace, disk, announced) = Workspace::in_memory_announcing();
    disk.write(A_PATH, VERSION_A);
    disk.write(SYSTEM_CLOCK_PATH, SYSTEM_CLOCK);
    let workspace = Arc::new(workspace);
    let clock = Arc::new(FixedClock::at(SystemTime::UNIX_EPOCH));
    let (agents, programs) = Agents::in_memory_with_programs(Arc::clone(&clock) as Arc<_>);
    let agents = Arc::new(agents);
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
    let (history, _, _) = History::in_memory(
        Arc::clone(&workspace),
        Arc::clone(&agents),
        Arc::clone(&documents),
        Arc::clone(&clock) as Arc<_>,
    );
    let history = Arc::new(history);
    let tasks = Arc::new(Tasks::in_memory(
        Arc::clone(&documents),
        Arc::clone(&agents),
        clock,
    ));
    let protocol = Protocol::in_memory(
        Arc::clone(&workspace),
        Arc::clone(&agents),
        Arc::clone(&documents),
        Arc::clone(&definitions),
        Arc::clone(&review),
        Arc::clone(&tasks),
    );
    let parts = InProcessParts {
        protocol: Arc::new(protocol.with_the_history(Arc::clone(&history))),
        workspace,
        documents,
        definitions,
        review,
        tasks,
        announced,
    };
    (parts, disk, TaskAgents { agents, programs }, history)
}

/// The number of the change that a command ended with.
fn number_of_the_change(events: &[Event]) -> u64 {
    match events.last() {
        Some(Event::FileChanged { number, .. }) => number.get(),
        other => panic!("it ends with the change it made, not with {other:?}"),
    }
}

/// The blocks of `file` that `document`, the reply to a `Watch`, shows: those that are told of a change.
fn shown_blocks_of(file: &str, document: &Message) -> Vec<u64> {
    let Message::Reply(Reply::Ok(Answer::Document(document))) = document else {
        panic!("not a document: {document:?}");
    };
    document
        .blocks
        .iter()
        .filter(|block| block.file == file && block.state == "shown")
        .map(|block| block.number)
        .collect()
}

/// The agent that makes the changes of a [`TestCore`], by the name that it brings blocks under.
fn the_agent() -> AgentNamed {
    AgentNamed {
        session: SessionNumber::FIRST,
        name: "claude-code".to_string(),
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
