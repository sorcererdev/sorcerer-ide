//! What it costs to find the nodes of blocks again, and what a key costs beside it. Ten functions of one
//! file are blocks, and one of them is typed in. Measured and not judged.

use std::sync::Arc;
use std::time::Duration;

use sorcerer_ide::documents::commands::add_block::{AddBlockRequest, add_block};
use sorcerer_ide::documents::commands::follow_changes::follow_changes;
use sorcerer_ide::documents::commands::tell::tell;
use sorcerer_ide::documents::commands::type_in_blocks::{TypeInBlocksRequest, type_in_blocks};
use sorcerer_ide::documents::commands::undo::undo;
use sorcerer_ide::documents::main::Documents;
use sorcerer_ide::documents::queries::document_text::document_text;
use sorcerer_ide::documents::{BlockNow, BlockTextEdit, DocumentName, InGroup, Place};
use sorcerer_ide::workspace::commands::settle::{Settled, settle};
use sorcerer_ide::workspace::main::{Announced, Workspace};
use sorcerer_ide::workspace::queries::marked_file::marked_file;
use sorcerer_ide::workspace::queries::nodes::{NodesRequest, nodes};
use sorcerer_ide::workspace::{Author, NodeLine};

use crate::behind_a_key::{held, not_judged, time_of, wait_for, while_another_asks};
use crate::harness::Result;
use crate::keys::start_of;
use crate::running_core::RunningCore;
use crate::sample::Sample;
use crate::typing_window::TypingWindow;

/// Times each finding is run.
const RUNS: usize = 200;
/// Keys timed with a pause before each.
const KEYS: usize = 2_000;
/// The pauses are 0 to 20 ms long, each as often as the others. After a key in a file of 1,200 lines the core
/// parses it, finds the nodes and writes the documents for about 10 ms, so many a key comes in the middle.
const PAUSES: u64 = 21;

/// What happens in the block before its nodes are found.
#[derive(Clone, Copy)]
enum Typed {
    /// One letter in a comment. The block stays as it is, but for its text.
    ALetter,
    /// A second function below the block's own, which becomes a block, and the undo of that, by turns.
    AFunctionOrItsUndo,
}

pub fn finding(sample: &Sample) -> Vec<Result> {
    let mut rows = vec![marking(sample)];
    rows.extend(finding_after(sample, Typed::ALetter, "a letter"));
    rows.extend(finding_after(
        sample,
        Typed::AFunctionOrItsUndo,
        "a function",
    ));
    rows
}

/// One key over the socket, from the request written to the reply read, while the core finds nodes and
/// writes its documents.
pub fn a_key_beside_a_finding(sample: &Sample) -> Result {
    let core = RunningCore::serving(sample.repository());
    let mut window = TypingWindow::onto_ten_functions(&core, sample);
    let times = (0..KEYS as u64).map(|key| {
        window.read_pushes_for(Duration::from_millis(key * 8 % PAUSES));
        time_of(|| window.type_a_key())
    });
    not_judged("a key in one of ten blocks", times.collect())
}

/// `marked_file` alone: the part of a finding that is done before the documents' lock is taken.
fn marking(sample: &Sample) -> Result {
    let mut functions = TenFunctions::of(sample);
    let times = (0..RUNS).map(|_| {
        functions.change(Typed::ALetter);
        time_of(|| {
            marked_file(&functions.workspace, &Sample::path()).expect("the file is open");
        })
    });
    not_judged("marking the nodes, no lock held", times.collect())
}

/// `follow_changes` of a file just settled, and how long another command waits for the documents' lock
/// meanwhile. The other command has nothing to do but to take that lock.
fn finding_after(sample: &Sample, typed: Typed, name: &str) -> [Result; 3] {
    let mut functions = TenFunctions::of(sample);
    let mut alone = || {
        functions.change(typed);
        time_of(|| functions.find())
    };
    let found = (0..RUNS).map(|_| alone()).collect();

    let mut held_up = Vec::new();
    let mut at_rest = Vec::new();
    let documents = Arc::clone(&functions.documents);
    let nowhere = DocumentName::new("nowhere").expect("a plain name");
    let take_the_lock = || {
        document_text(&documents, &nowhere).expect_err("no such document");
    };
    while_another_asks(take_the_lock, |longest| {
        for _ in 0..RUNS {
            functions.change(typed);
            longest.start_again();
            let took = time_of(|| functions.find());
            held_up.push(longest.so_far());
            longest.start_again();
            wait_for(took);
            at_rest.push(longest.so_far());
        }
    });
    [
        not_judged(&format!("finding after {name}, start to end"), found),
        not_judged("  longest wait for the documents' lock", held_up),
        not_judged("  the same for as long with no finding", at_rest),
    ]
}

/// `main` with ten functions of the sample as its blocks, in this process.
struct TenFunctions {
    workspace: Arc<Workspace>,
    documents: Arc<Documents>,
    announced: Announced,
    /// Which of the blocks is typed in, from the top.
    typed_in: usize,
    /// Where the letters go in it.
    at: usize,
    has_a_second_function: bool,
}

impl TenFunctions {
    fn of(sample: &Sample) -> TenFunctions {
        let (workspace, disk, announced) = Workspace::in_memory_announcing();
        disk.write(Sample::path().as_str(), &sample.text);
        let workspace = Arc::new(workspace);
        let documents = Arc::new(Documents::in_memory(Arc::clone(&workspace)));
        for function in ten_functions(&workspace, sample) {
            let add = AddBlockRequest {
                document: DocumentName::main(),
                file: Sample::path(),
                node: Some(held(&function)),
                at: None,
                place: Place::Bottom,
            };
            add_block(&documents, &add).expect("no block is in its way");
        }
        let blocks = blocks_of(&documents);
        let mut places = blocks.iter().map(|block| sample.place_in(block.lines));
        let typed_in = places.position(|place| place.is_some());
        let typed_in = typed_in.expect("one of them has the place");
        TenFunctions {
            at: sample.place_in(blocks[typed_in].lines).expect("as above"),
            typed_in,
            workspace,
            documents,
            announced,
            has_a_second_function: false,
        }
    }

    /// Has it all happen up to the finding: something is typed, followed and told, and the file is settled.
    fn change(&mut self, typed: Typed) {
        match typed {
            Typed::ALetter => self.put(|_| self.at, "x"),
            Typed::AFunctionOrItsUndo if self.has_a_second_function => {
                undo(&self.documents, &DocumentName::main(), Author::Person)
                    .expect("the function is taken back");
                self.has_a_second_function = false;
            }
            Typed::AFunctionOrItsUndo => {
                let before_the_last_line_end = |text: &str| text.trim_end().len();
                self.put(before_the_last_line_end, "\n\nfn second() {\n    2\n}");
                self.has_a_second_function = true;
            }
        }
        self.find();
        let settled = settle(&self.workspace, &Sample::path());
        assert_eq!(settled, Ok(Settled::Recorded));
    }

    /// Follows what was announced. After [`TenFunctions::change`] that is the one `FileSettled`.
    fn find(&self) {
        follow_changes(&self.documents, &self.announced.take());
        tell(&self.documents, drop);
    }

    fn put(&self, place: impl Fn(&str) -> usize, text: &str) {
        let block = blocks_of(&self.documents).swap_remove(self.typed_in);
        let at = place(&block.text);
        let request = TypeInBlocksRequest {
            document: DocumentName::main(),
            edits: vec![BlockTextEdit {
                block: block.number,
                version: start_of(&block.version.to_string()),
                last_change: block.last_change,
                finding: block.finding,
                range: at..at,
                text: text.to_string(),
            }],
            group: InGroup::New,
            author: Author::Person,
        };
        type_in_blocks(&self.documents, &request).expect("it is typed");
    }
}

fn ten_functions(workspace: &Workspace, sample: &Sample) -> Vec<NodeLine> {
    let request = NodesRequest {
        file: Sample::path(),
        kind: Some("function_item".to_string()),
        lines: None,
    };
    let functions = nodes(workspace, &request).expect("the file parses");
    sample.ten_of(functions.lines, |function| function.lines)
}

fn blocks_of(documents: &Documents) -> Vec<BlockNow> {
    let main = document_text(documents, &DocumentName::main());
    main.expect("main is open").blocks
}
