//! Keys in notes of 500 blocks, and the opening of them.

use std::time::{Duration, Instant};

use sorcerer_ide::protocol::commands::{ask::ask, next_message::next_message};
use sorcerer_ide::protocol::main::Watched;
use sorcerer_ide::protocol::messages::{
    Answer, Request, WireBlock, WireBlockEdit, WireDirection, WireToMake,
};
use tempfile::TempDir;

use crate::harness::Result;
use crate::running_core::{RunningCore, next_reply_on};

const NOTES: &str = "notes";
const BLOCKS: usize = 500;

/// So many runs that one slow one is not the 99th percentile.
const KEYS: usize = 1_000;
const NEW_BLOCKS: usize = 200;
const OPENINGS: usize = 3;

/// The time between two keys of somebody who types very fast.
const BETWEEN_KEYS: Duration = Duration::from_millis(5);

/// The same as for a key in the code.
const A_KEY: Duration = Duration::from_millis(2);
/// Less than one frame of the window. Another list of the blocks is written to the store before its reply.
const ANOTHER_LIST: Duration = Duration::from_millis(16);

pub fn measure_all() -> Vec<Result> {
    let openings = (0..OPENINGS).map(|_| {
        let core = RunningCore::serving(repository());
        let watched = core.connection_to(NOTES);
        time_of(|| open(&watched))
    });
    let first = Result::of("old notes become 500 blocks", None, openings.collect());

    let core = RunningCore::serving(repository());
    let mut notes = NotesOpen::on(&core);
    let keys = (0..KEYS).map(|_| notes.a_key()).collect();
    let beside_the_disk = (0..KEYS).map(|_| {
        // The core then looks at each file that it holds, which has those of all blocks.
        let path = core.folder().join("another.rs");
        std::fs::write(path, "fn another() {}\n").expect("the file is written");
        notes.a_key()
    });
    let beside_the_disk = beside_the_disk.collect();
    let new_blocks = (0..NEW_BLOCKS).map(|_| notes.a_new_block()).collect();
    let moves = (0..NEW_BLOCKS).map(|which| notes.a_move(which)).collect();
    notes.moved(WireDirection::In);
    let folds = (0..NEW_BLOCKS).map(|which| notes.a_fold(which)).collect();
    let again = time_of(|| open(&notes.watched));
    let mib = core.resident_bytes() / (1024 * 1024);
    println!("the core holds {mib} MiB with {BLOCKS} blocks and {NEW_BLOCKS} new ones");
    vec![
        first,
        Result::of("notes that are open are opened again", None, vec![again]),
        Result::of("a key in one of 500 blocks", Some(A_KEY), keys),
        Result::of(
            "the same while the disk changes",
            Some(A_KEY),
            beside_the_disk,
        ),
        Result::of("a new block among 500", Some(ANOTHER_LIST), new_blocks),
        Result::of("a block moved among 500", Some(ANOTHER_LIST), moves),
        Result::of(
            "what is under a block folded away",
            Some(ANOTHER_LIST),
            folds,
        ),
    ]
}

/// A repository whose notes an older core wrote: 500 tasks of two lines.
fn repository() -> TempDir {
    let folder = TempDir::new().expect("a temporary folder");
    let root = folder.path();
    std::fs::create_dir(root.join(".git")).expect("a new folder");
    std::fs::create_dir(root.join(".sorcerer-ide")).expect("a new folder");
    let task = |number: usize| format!("- [ ] do thing {number}\n  and say how it went\n");
    let old: String = (0..BLOCKS).map(task).collect();
    std::fs::write(root.join(".sorcerer-ide/notes.md"), old).expect("the notes are written");
    folder
}

fn open(watched: &Watched) {
    ask(watched, &Request::OpenNoteBlocks).expect("the request is written");
    let answer = next_reply_on(watched);
    assert!(matches!(answer, Answer::NoteBlocksOpen), "{answer:?}");
}

/// A connection that watches the notes, and types in the block in their middle.
struct NotesOpen {
    watched: Watched,
    block: WireBlock,
    /// The number of the block above it.
    above: u64,
    group: Option<u64>,
}

impl NotesOpen {
    fn on(core: &RunningCore) -> NotesOpen {
        let watched = core.connection_to(NOTES);
        open(&watched);
        let document = NOTES.to_string();
        ask(&watched, &Request::DocumentText { document }).expect("the request is written");
        let Answer::Document(mut document) = next_reply_on(&watched) else {
            panic!("expected the document");
        };
        assert_eq!(document.blocks.len(), BLOCKS);
        NotesOpen {
            watched,
            above: document.blocks[BLOCKS / 2 - 1].number,
            block: document.blocks.swap_remove(BLOCKS / 2),
            group: None,
        }
    }

    /// Types one letter, and gives the time until its reply was read.
    fn a_key(&mut self) -> Duration {
        self.rest();
        let typed = Request::TypeInBlocks {
            document: NOTES.to_string(),
            edits: vec![WireBlockEdit {
                block: self.block.number,
                version: self.block.version.clone(),
                last_change: self.block.last_change,
                finding: self.block.finding,
                range: (0, 0),
                text: "x".to_string(),
            }],
            group: self.group,
        };
        let (took, answer) = self.timed(&typed);
        let Answer::Typed { group, changes, .. } = answer else {
            panic!("expected the key to be typed, got {answer:?}");
        };
        let last = changes.into_iter().next_back().expect("the key's change");
        self.block.version = last.new;
        self.block.last_change = last.number;
        self.group = Some(group);
        took
    }

    /// Makes a question with the cursor in the block in the middle.
    fn a_new_block(&mut self) -> Duration {
        self.rest();
        let make = Request::MakeBlockHere {
            at: Some(self.block.number),
            what: WireToMake::AQuestion,
        };
        let (took, answer) = self.timed(&make);
        assert!(matches!(answer, Answer::BlockAdded { .. }), "{answer:?}");
        took
    }

    /// Moves the block in the middle up, or back down after every other one.
    fn a_move(&mut self, which: usize) -> Duration {
        let to = if which.is_multiple_of(2) {
            WireDirection::Up
        } else {
            WireDirection::Down
        };
        self.moved(to)
    }

    fn moved(&mut self, to: WireDirection) -> Duration {
        self.rest();
        let moves = Request::MoveBlock {
            document: NOTES.to_string(),
            block: self.block.number,
            to,
        };
        let (took, answer) = self.timed(&moves);
        assert!(matches!(answer, Answer::BlockMoved { .. }), "{answer:?}");
        took
    }

    /// Folds the block in the middle away under the one above it, or shows it after every other one.
    fn a_fold(&mut self, which: usize) -> Duration {
        self.rest();
        let folds = Request::FoldBlock {
            document: NOTES.to_string(),
            block: self.above,
            folded: which.is_multiple_of(2),
        };
        let (took, answer) = self.timed(&folds);
        assert!(matches!(answer, Answer::BlockFolded { .. }), "{answer:?}");
        took
    }

    fn timed(&self, request: &Request) -> (Duration, Answer) {
        let started = Instant::now();
        ask(&self.watched, request).expect("the request is written");
        let answer = next_reply_on(&self.watched);
        (started.elapsed(), answer)
    }

    /// Reads what is pushed until the next key.
    fn rest(&self) {
        let end = Instant::now() + BETWEEN_KEYS;
        while next_message(&self.watched, Some(end))
            .expect("a connection")
            .is_some()
        {}
    }
}

fn time_of(work: impl FnOnce()) -> Duration {
    let started = Instant::now();
    work();
    started.elapsed()
}
