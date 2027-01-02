//! A document that is a flat list of blocks with roles, each the whole of a small file. It is written as what the blocks are,
//! top first: `text question answer/2` is a text, a question, and an answer of block 2.

use sorcerer_ide::documents::commands::add_block::AddBlockRequest;
use sorcerer_ide::documents::commands::close_block::{CloseBlockRequest, close_block};
use sorcerer_ide::documents::commands::lay_out_blocks::{
    LaidOut, LayOutBlocksRequest, lay_out_blocks,
};
use sorcerer_ide::documents::commands::make_block::{MadeBy, MakeBlockRequest, make_block};
use sorcerer_ide::documents::queries::every_block::every_block;
use sorcerer_ide::documents::{
    Asking, AskingState, Begins, BlockListed, BlockNow, BlockNumber, BlocksInside, DocumentEvent,
    DocumentName, DocumentsRefusal, Offered, Place, Role, RoleKind, Shut, Why,
};
use std::time::SystemTime;

use super::document_core::{Core, file};
use super::told;

/// The document `main` with a block for each word. Block 1 is the whole of `1.txt`, whose text is `1`.
pub struct FlatCore {
    pub core: Core,
}

impl FlatCore {
    /// The blocks have the numbers from 1, in the order that they are written in.
    pub fn of(blocks: &str) -> FlatCore {
        let roles: Vec<Role> = blocks.split_whitespace().map(role_of).collect();
        let core = Core::over(&path_of(1), "1\n");
        let laid_out = roles.into_iter().zip(1..).map(|(role, number)| {
            let path = path_of(number);
            core.disk.write(&path, &format!("{number}\n"));
            LaidOut {
                called: BlockNumber(number),
                file: file(&path),
                role,
            }
        });
        let request = LayOutBlocksRequest {
            document: DocumentName::main(),
            blocks: laid_out.collect(),
        };
        lay_out_blocks(&core.documents, &request).unwrap();
        told(&core.documents);
        FlatCore { core }
    }

    /// The numbers of the blocks that are shown, top first.
    pub fn shows(&self) -> Vec<u64> {
        self.core.order()
    }

    /// Each shown block as its number and what it is, such as `3 answer/2`. One that is closed has a `-` behind it.
    pub fn words(&self) -> Vec<String> {
        self.core.blocks().iter().map(in_short).collect()
    }

    /// All blocks, shown and away.
    pub fn listed(&self) -> Vec<BlockListed> {
        every_block(&self.core.documents, &DocumentName::main()).unwrap()
    }

    pub fn shuts(&self, number: u64, shut: Shut) -> Result<(), DocumentsRefusal> {
        let request = CloseBlockRequest {
            document: DocumentName::main(),
            block: BlockNumber(number),
            shut,
        };
        close_block(&self.core.documents, &request)
    }

    pub fn closes(&self, number: u64) {
        self.shuts(number, Shut::Closed).unwrap();
    }

    /// Makes a block of a new file at `place`, and gives its number. `word` is as in [`FlatCore::of`].
    pub fn makes(&self, word: &str, place: Place, made_by: MadeBy) -> u64 {
        let listed = self.listed().into_iter();
        let next = listed.map(|block| block.number.0).max().unwrap_or(0) + 1;
        let path = path_of(next);
        self.core.disk.write(&path, &format!("{next}\n"));
        let request = MakeBlockRequest {
            add: AddBlockRequest {
                document: DocumentName::main(),
                file: file(&path),
                node: None,
                at: None,
                place,
            },
            role: role_of(word),
            made_by,
            inside: BlocksInside::GoAway,
        };
        let made = make_block(&self.core.documents, &request).unwrap();
        made.block.number.0
    }

    /// An agent's answer comes to the question or the task `asked`.
    pub fn is_answered(&self, asked: u64) -> u64 {
        let word = format!("answer/{asked}");
        self.makes(&word, Place::Behind(BlockNumber(asked)), MadeBy::Itself)
    }

    /// Each list that was told of since the last call: its order, and the blocks that it has in full.
    pub fn lists_told(&self) -> Vec<(Vec<u64>, Vec<u64>)> {
        let events = told(&self.core.documents).into_iter();
        let lists = events.filter_map(|event| match event {
            DocumentEvent::BlocksChanged { order, blocks, .. } => Some((
                order.iter().map(|number| number.0).collect(),
                blocks.iter().map(|block| block.number.0).collect(),
            )),
            _ => None,
        });
        lists.collect()
    }
}

pub fn path_of(number: u64) -> String {
    format!("{number}.txt")
}

/// What `word` says: `answer` is an answer whose question is long gone, and `answer/2` is that of block 2. An agent is at work
/// on `question~`, and `question+` is done.
pub fn role_of(word: &str) -> Role {
    let (kind, of) = match word.split_once('/') {
        Some((kind, of)) => (kind, Some(BlockNumber(of.parse().unwrap()))),
        None => (word, None),
    };
    let state = match word.chars().last() {
        Some('~') => AskingState::AtWork {
            since: SystemTime::UNIX_EPOCH,
        },
        Some('+') => AskingState::Done {
            at: None,
            conversation: None,
        },
        _ => AskingState::Open,
    };
    let kind = match kind.trim_end_matches(['~', '+']) {
        "text" => RoleKind::Text,
        "question" => RoleKind::Question(asking(state)),
        "task" => RoleKind::Task(asking(state)),
        "answer" => RoleKind::Answer { of },
        "code" => RoleKind::Code { of },
        other => panic!("{other} is no kind of block"),
    };
    Role { kind }
}

pub fn asking(state: AskingState) -> Asking {
    Asking {
        state,
        place: None,
        begins: Begins::Anew,
        changed: 0,
        offered: Vec::new(),
        sent: None,
    }
}

/// The whole of `path`, lines 1 to 38, as the first task offered it.
pub fn offered(path: &str) -> Offered {
    Offered {
        file: file(path),
        mark: None,
        lines: (1, 38),
        by: "task 1  show the clock".to_string(),
        why: Why::read("reads the time").unwrap().0,
    }
}

/// Such as `question`, or `answer/2` for that of block 2. How far a question is, is not said.
pub fn in_a_word(role: &Role) -> String {
    let kind = match role.kind {
        RoleKind::Text => "text",
        RoleKind::Question(_) => "question",
        RoleKind::Task(_) => "task",
        RoleKind::Answer { .. } => "answer",
        RoleKind::Code { .. } => "code",
    };
    let of = role.kind.of().map(|number| format!("/{number}"));
    format!("{kind}{}", of.unwrap_or_default())
}

/// Such as `3 answer/2`, and `3 answer/2 -` where it is closed.
pub fn in_short(block: &BlockNow) -> String {
    let word = in_a_word(block.role.as_ref().unwrap());
    let closed = match block.shut {
        Shut::Closed => " -",
        Shut::Open => "",
    };
    format!("{} {word}{closed}", block.number)
}
