//! A connection to a running core that types in it as a window does.

use std::time::{Duration, Instant};

use sorcerer_ide::protocol::commands::{ask::ask, next_message::next_message};
use sorcerer_ide::protocol::main::Watched;
use sorcerer_ide::protocol::messages::{
    Answer, Message, Push, Request, WireBlock, WireBlockEdit, WireNodeLine, WirePlace,
};

use crate::running_core::{RunningCore, next_reply_on};
use crate::sample::Sample;

const MAIN: &str = "main";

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
        let watched = core.connection_to(MAIN);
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
        at: None,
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
