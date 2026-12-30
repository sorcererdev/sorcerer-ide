//! What is behind a key, measured and not judged: each part is run a few times, and its numbers go into
//! `docs/measurements/`.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::{Duration, Instant};

use sorcerer_ide::documents::commands::add_block::{AddBlockRequest, add_block};
use sorcerer_ide::documents::commands::follow_changes::follow_changes;
use sorcerer_ide::documents::commands::tell::tell;
use sorcerer_ide::documents::commands::type_in_blocks::{TypeInBlocksRequest, type_in_blocks};
use sorcerer_ide::documents::commands::undo::undo;
use sorcerer_ide::documents::main::Documents;
use sorcerer_ide::documents::queries::document_text::document_text;
use sorcerer_ide::documents::{BlockNow, BlockTextEdit, DocumentName, InGroup, Place};
use sorcerer_ide::kernel::edit::{Change, Edit};
use sorcerer_ide::kernel::kept::Kept;
use sorcerer_ide::kernel::text::Text;
use sorcerer_ide::workspace::commands::replace_node::{ReplaceNodeRequest, replace_node};
use sorcerer_ide::workspace::commands::settle::{Settled, settle};
use sorcerer_ide::workspace::main::{Announced, Workspace};
use sorcerer_ide::workspace::queries::nodes::{NodesRequest, nodes};
use sorcerer_ide::workspace::queries::read_node::{ReadNodeRequest, read_node};
use sorcerer_ide::workspace::{
    Author, FilePath, HeldNode, KEPT_CHANGES, LastChange, NodeLine, SessionNumber,
};

use crate::findings::{a_key_beside_a_finding, finding};
use crate::harness::{Result, print_table};
use crate::keys::{Typist, start_of};
use crate::running_core::RunningCore;
use crate::sample::Sample;
use crate::typing_window::TypingWindow;

/// Times each part that is quick is run.
const RUNS: usize = 200;
/// Times each part that starts from a file just opened is run.
const FRESH_RUNS: usize = 20;
/// Times each group is typed and undone.
const UNDO_RUNS: usize = 5;
/// The keys of the groups that are undone.
const GROUPS: [usize; 3] = [10, 300, 2_000];
/// Keys timed at each end of a long stretch of typing.
const KEYS_AT_AN_END: usize = 1_000;

pub fn measure_and_print() {
    for sample in [
        Sample::short(),
        Sample::longest_of_src(),
        Sample::of_5_000_lines(),
    ] {
        println!("\nbehind a key, {}", sample.description());
        print_table(&[first_key(&sample), reverse_of_a_key(&sample)]);
        print_table(&keys_with_few_and_many_changes_kept(&sample));
        print_table(&settling(&sample));
        print_table(&[a_push_after_its_reply(&sample)]);
        print_table(&GROUPS.map(|keys| undo_of_a_group(&sample, keys)));
        print_memory_of_the_changes_kept(&sample);
    }
    for sample in [Sample::longest_of_src(), Sample::of_5_000_lines()] {
        println!("\nbeside a finding, ten blocks of {}", sample.description());
        print_table(&finding(&sample));
        print_table(&[a_key_beside_a_finding(&sample)]);
    }
}

pub fn not_judged(name: &str, times: Vec<Duration>) -> Result {
    Result::of(name, None, times)
}

pub fn time_of(work: impl FnOnce()) -> Duration {
    let started = Instant::now();
    work();
    started.elapsed()
}

/// The first `edit_text` in a file that is not open: it reads and parses the file.
fn first_key(sample: &Sample) -> Result {
    let times = (0..FRESH_RUNS).map(|_| {
        let folder = sample.repository();
        let (workspace, _) = Workspace::real(folder.path().to_path_buf());
        let mut typist = Typist::opening(&workspace, sample);
        time_of(|| typist.type_a_key())
    });
    not_judged("first edit_text, file not open", times.collect())
}

/// `Kept::change_back` for one key: what is worked out and kept with each typed edit, so that it can be
/// taken back.
fn reverse_of_a_key(sample: &Sample) -> Result {
    let text = Text::new(&sample.text);
    let key = Change {
        edits: vec![Edit::Exact {
            range: sample.at..sample.at,
            text: "x".to_string(),
        }],
    };
    let typed = Kept::of_change(&text, &key).expect("the key is inside the text");
    let times = (0..RUNS).map(|_| {
        time_of(|| {
            typed.kept.change_back(&text).expect("the text before");
        })
    });
    not_judged("the reverse of a key", times.collect())
}

/// `edit_text` for the first keys in a file, and for those after which 10,000 changes are kept. Each key
/// takes the place of the one before, so the text is as long at the end as at the start.
fn keys_with_few_and_many_changes_kept(sample: &Sample) -> [Result; 2] {
    let folder = sample.repository();
    let (workspace, _) = Workspace::real(folder.path().to_path_buf());
    let mut typist = Typist::opening(&workspace, sample);
    typist.type_a_key();
    let mut times_of_keys = |keys: usize| -> Vec<Duration> {
        (0..keys)
            .map(|count| time_of(|| typist.type_over_the_last(count)))
            .collect()
    };
    let few = times_of_keys(KEYS_AT_AN_END);
    times_of_keys(KEPT_CHANGES);
    let many = times_of_keys(KEYS_AT_AN_END);
    [
        not_judged("edit_text, up to 1,000 changes kept", few),
        not_judged("edit_text, 10,000 changes kept", many),
    ]
}

/// `settle` after one key, and how long another command waits meanwhile. The other command has nothing
/// to do but to take the command lock, so the longest it takes is about how long `settle` holds that.
fn settling(sample: &Sample) -> [Result; 3] {
    let (workspace, disk) = Workspace::in_memory();
    disk.write(Sample::path().as_str(), &sample.text);
    let mut typist = Typist::opening(&workspace, sample);
    let mut settled = Vec::new();
    let mut held_up = Vec::new();
    let mut at_rest = Vec::new();
    // To settle a file that is not open takes the command lock and does nothing else.
    let not_open = FilePath::new("not_open.rs").expect("a plain name is a path");
    let take_the_lock = || {
        settle(&workspace, &not_open).expect("the workspace is open");
    };
    while_another_asks(take_the_lock, |longest| {
        for _ in 0..RUNS {
            typist.type_a_key();
            longest.start_again();
            let took = time_of(|| {
                let outcome = settle(&workspace, &Sample::path());
                assert_eq!(outcome, Ok(Settled::Recorded));
            });
            held_up.push(longest.so_far());
            settled.push(took);
            longest.start_again();
            wait_for(took);
            at_rest.push(longest.so_far());
        }
    });
    [
        not_judged("settle, from start to end", settled),
        not_judged("longest wait of a command while it settles", held_up),
        not_judged("the same for as long with no settle", at_rest),
    ]
}

/// The longest time one call of the other thread took.
pub struct Longest {
    nanoseconds: AtomicU64,
    calls: AtomicU64,
}

impl Longest {
    /// Forgets the calls so far, the one under way included.
    pub fn start_again(&self) {
        self.wait_for_a_call_to_end();
        self.nanoseconds.store(0, Ordering::SeqCst);
    }

    pub fn so_far(&self) -> Duration {
        self.wait_for_a_call_to_end();
        Duration::from_nanos(self.nanoseconds.load(Ordering::SeqCst))
    }

    fn wait_for_a_call_to_end(&self) {
        let calls = self.calls.load(Ordering::SeqCst);
        while self.calls.load(Ordering::SeqCst) == calls {
            std::hint::spin_loop();
        }
    }
}

/// Runs `measuring` while another thread calls `ask` again and again. `ask` takes a lock and does nothing
/// else, so the longest call tells about how long somebody held that lock.
pub fn while_another_asks(ask: impl Fn() + Sync, measuring: impl FnOnce(&Longest)) {
    let longest = Longest {
        nanoseconds: AtomicU64::new(0),
        calls: AtomicU64::new(0),
    };
    let done = AtomicBool::new(false);
    std::thread::scope(|scope| {
        scope.spawn(|| {
            while !done.load(Ordering::SeqCst) {
                let took = time_of(&ask);
                let took = u64::try_from(took.as_nanos()).unwrap_or(u64::MAX);
                longest.nanoseconds.fetch_max(took, Ordering::SeqCst);
                longest.calls.fetch_add(1, Ordering::SeqCst);
            }
        });
        measuring(&longest);
        done.store(true, Ordering::SeqCst);
    });
}

pub fn wait_for(time: Duration) {
    let started = Instant::now();
    while started.elapsed() < time {
        std::hint::spin_loop();
    }
}

/// From the reply to a key read to its push read, in a serving core. Each key is typed as soon as the
/// push of the one before is read, just when the core starts to settle the file, so its own push has to
/// wait for that.
fn a_push_after_its_reply(sample: &Sample) -> Result {
    let core = RunningCore::serving(sample.repository());
    let mut window = TypingWindow::onto(&core, sample);
    let times = (0..RUNS).map(|_| {
        window.type_a_key();
        time_of(|| window.read_a_push())
    });
    not_judged("a push after its reply, typing on", times.collect())
}

/// `undo` of one group of `keys` letters. After half of them an agent replaced a function further up.
fn undo_of_a_group(sample: &Sample, keys: usize) -> Result {
    let times = (0..UNDO_RUNS).map(|_| {
        let folder = sample.repository();
        let (workspace, announced) = Workspace::real(folder.path().to_path_buf());
        let mut document = DocumentTypedIn::with(sample, workspace, announced);
        (0..keys / 2).for_each(|_| document.type_a_key());
        document.an_agent_changes_the_first_function();
        (keys / 2..keys).for_each(|_| document.type_a_key());
        time_of(|| {
            undo(&document.documents, &DocumentName::main(), Author::Person)
                .expect("the group is taken back");
        })
    });
    not_judged(&format!("undo of a group of {keys} keys"), times.collect())
}

/// `main` with the sample as its one block, in this process.
struct DocumentTypedIn {
    workspace: Arc<Workspace>,
    documents: Documents,
    announced: Announced,
    block: BlockNow,
    at: usize,
    group: InGroup,
}

impl DocumentTypedIn {
    fn with(sample: &Sample, workspace: Workspace, announced: Announced) -> DocumentTypedIn {
        let workspace = Arc::new(workspace);
        let documents = Documents::in_memory(Arc::clone(&workspace));
        let add = AddBlockRequest {
            document: DocumentName::main(),
            file: Sample::path(),
            node: Some(held(&first_of_kind(&workspace, "file"))),
            at: None,
            place: Place::Top,
        };
        let block = add_block(&documents, &add)
            .expect("the file is there")
            .block;
        DocumentTypedIn {
            workspace,
            documents,
            announced,
            block,
            at: sample.at,
            group: InGroup::New,
        }
    }

    /// Types one letter, and passes on what was announced, as the program does.
    fn type_a_key(&mut self) {
        let request = TypeInBlocksRequest {
            document: DocumentName::main(),
            edits: vec![BlockTextEdit {
                block: self.block.number,
                version: start_of(&self.block.version.to_string()),
                last_change: self.block.last_change,
                finding: self.block.finding,
                range: self.at..self.at,
                text: "x".to_string(),
            }],
            group: self.group,
            author: Author::Person,
        };
        let typed = type_in_blocks(&self.documents, &request).expect("the key is typed");
        let last = typed.changes.last().expect("the key's change");
        self.block.version = last.new;
        self.block.last_change = LastChange::Numbered(last.number);
        self.group = InGroup::Numbered(typed.group);
        self.at += 1;
        follow_changes(&self.documents, &self.announced.take());
        tell(&self.documents, drop);
    }

    /// The function gets a comment after it, on its last line, which moves the place of the next key. The
    /// block is read again, as a window would have it from the push.
    fn an_agent_changes_the_first_function(&mut self) {
        let comment = " // by an agent";
        let function = first_of_kind(&self.workspace, "function_item");
        let read = ReadNodeRequest {
            file: Sample::path(),
            node: held(&function),
        };
        let text = read_node(&self.workspace, &read)
            .expect("the function is there")
            .text;
        let replace = ReplaceNodeRequest {
            file: Sample::path(),
            node: held(&function),
            text: format!("{text}{comment}"),
            author: Author::Session(SessionNumber::FIRST),
        };
        replace_node(&self.workspace, &replace).expect("the function is replaced");
        let main = document_text(&self.documents, &DocumentName::main()).expect("main is open");
        self.block = main.blocks.into_iter().next().expect("its one block");
        self.at += comment.len();
    }
}

fn first_of_kind(workspace: &Workspace, kind: &str) -> NodeLine {
    let request = NodesRequest {
        file: Sample::path(),
        kind: Some(kind.to_string()),
        lines: None,
    };
    let found = nodes(workspace, &request).expect("the file parses");
    found.lines.into_iter().next().expect("there is one")
}

pub fn held(node: &NodeLine) -> HeldNode {
    HeldNode {
        position: node.id.position,
        version: start_of(&node.id.version.to_string()),
        hash: start_of(&node.id.hash.to_string()),
    }
}

/// How much the serving core's process grows by 10,000 keys, each a change that is kept.
fn print_memory_of_the_changes_kept(sample: &Sample) {
    let core = RunningCore::serving(sample.repository());
    let mut window = TypingWindow::onto(&core, sample);
    window.type_a_key();
    let before = core.resident_bytes();
    (0..KEPT_CHANGES).for_each(|_| window.type_a_key());
    let after = core.resident_bytes();
    let megabytes = |bytes: usize| bytes as f64 / 1e6;
    println!(
        "the core's memory: {:.1} MB after one key, {:.1} MB after 10,000 more",
        megabytes(before),
        megabytes(after)
    );
}
