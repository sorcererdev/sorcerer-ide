//! What the core says, made by hand: replies, pushes and the changes in them, for a test that needs an
//! order or a refusal that a core in memory does not give when asked.

use sorcerer_ide::protocol::messages::{
    Answer, Message, Push, Reply, Request, WireBlock, WireBlockChange, WireBrought, WireEdit,
    WireMade, WireRefusal, WireRole,
};
use sorcerer_ide_view::input::Input;
use sorcerer_ide_view::view::View;

use super::documents::block;

/// The version of a text given by hand is its change's number, as [`block`] has 0 for its own.
pub fn version(number: u64) -> String {
    format!("{number:032}")
}

/// Change `number` of the file of block 1, by a person: `text` put in at the byte `at`.
pub fn change(number: u64, at: usize, text: &str) -> WireBlockChange {
    replacing(number, (at, at), text)
}

/// Change `number` of the file of block 1, by a person: `text` in place of the bytes `range`.
pub fn replacing(number: u64, range: (usize, usize), text: &str) -> WireBlockChange {
    WireBlockChange {
        block: 1,
        number,
        old: version(number - 1),
        new: version(number),
        finding: 0,
        author: "person".to_string(),
        edits: vec![WireEdit {
            range,
            text: text.to_string(),
        }],
        lines: (1, 1),
    }
}

/// The reply to typing in block 1 that made the last of `changes`, in group 1.
pub fn typed(changes: Vec<WireBlockChange>) -> Input {
    typed_in_group(1, changes)
}

/// The same, in the group `group`.
pub fn typed_in_group(group: u64, changes: Vec<WireBlockChange>) -> Input {
    let number = changes.last().unwrap().number;
    answered(Answer::Typed {
        group,
        made: vec![WireMade { block: 1, number }],
        changes,
    })
}

/// The reply that gives `answer`.
pub fn answered(answer: Answer) -> Input {
    Input::FromCore(Message::Reply(Reply::Ok(answer)))
}

/// All that the view waits for of the core has lasted as long as the window times it. Something is waited for.
pub fn lasts_long(view: &mut View) {
    let waits = view.core_waits();
    assert!(!waits.is_empty(), "nothing is waited for");
    for wait in waits {
        view.take(Input::CoreWaitedFor(wait));
    }
}

/// What the core answers to an undo of group 1 that made `changes`, shows the blocks `shown` again, and leaves
/// `stayed_away` out of the list.
pub fn turned(changes: Vec<WireBlockChange>, shown: &[u64], stayed_away: &[u64]) -> Answer {
    Answer::Undone {
        group: 1,
        changes,
        shown: shown.to_vec(),
        stayed_away: stayed_away.to_vec(),
        went: Vec::new(),
    }
}

pub fn pushed(change: WireBlockChange) -> Input {
    Input::FromCore(Message::Push(Push::BlockChanged {
        document: "main".to_string(),
        change,
    }))
}

/// The push number `list` of the document's list: the blocks are those of `order` now, top first, and
/// `blocks` are given in full.
pub fn list_changed(list: u64, order: &[u64], blocks: Vec<WireBlock>) -> Input {
    Input::FromCore(Message::Push(Push::BlocksChanged {
        document: "main".to_string(),
        list,
        order: order.to_vec(),
        by: None,
        blocks,
    }))
}

/// The same push, of what the agent `by` did.
pub fn list_changed_by(by: &str, list: u64, order: &[u64], blocks: Vec<WireBlock>) -> Input {
    Input::FromCore(Message::Push(Push::BlocksChanged {
        document: "main".to_string(),
        list,
        order: order.to_vec(),
        by: Some(by.to_string()),
        blocks,
    }))
}

/// `block` as the agent `by` brought it, whose task is `task`.
pub fn brought(block: WireBlock, by: &str, task: Option<u64>, why: &str) -> WireBlock {
    let brought = WireBrought {
        by: by.to_string(),
        task,
        why: why.to_string(),
    };
    WireBlock {
        brought: Some(Box::new(brought)),
        ..block
    }
}

/// The push number `list` of the document's list: block number `block` is lost.
pub fn lost(block: u64, list: u64) -> Input {
    Input::FromCore(Message::Push(Push::BlockLost {
        document: "main".to_string(),
        block,
        list,
    }))
}

/// The refusal for `reason`, whose text is `no.`.
pub fn refused(reason: &str) -> Input {
    Input::FromCore(Message::Reply(Reply::Refused(refusal(reason, "no."))))
}

/// What a core from before the notes says to a request `ask` that it does not know.
pub fn refused_by_an_older_core(ask: &str) -> Input {
    let text = format!(
        "The message is not a request: unknown variant `{ask}`, expected one of `watch`, `status` at line 1 column 21."
    );
    let refusal = refusal("bad_message", &text);
    Input::FromCore(Message::Reply(Reply::Refused(refusal)))
}

pub fn refusal(reason: &str, text: &str) -> WireRefusal {
    WireRefusal {
        reason: reason.to_string(),
        text: text.to_string(),
        now: None,
        files: Vec::new(),
    }
}

pub fn text_of_main() -> Request {
    Request::DocumentText {
        document: "main".to_string(),
    }
}

/// Block 1 of one line, `text`, as it is after change `number`.
pub fn block_after(number: u64, text: &str) -> WireBlock {
    WireBlock {
        version: version(number),
        last_change: number,
        ..block(1, text)
    }
}

/// The role of an open block that is of no other, of this `kind` alone.
pub fn role(kind: &str) -> WireRole {
    WireRole {
        kind: kind.to_string(),
        of: None,
        closed: false,
        state: None,
        at: None,
        why: None,
        place: None,
        changed: 0,
        offered: 0,
        sent: None,
    }
}
