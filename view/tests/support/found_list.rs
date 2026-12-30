//! The list of what is found in the repository: what the window shows of it, and what a core says to it, by hand.

use sorcerer_ide::protocol::messages::{
    Answer, Message, Push, Request, WireBlock, WireByteInFile, WireFound, WireFoundLine, WireNode,
    WirePlace, WireWhat,
};
use sorcerer_ide_view::frame::{Choice, ChoiceIs, Choices};
use sorcerer_ide_view::input::Input;
use sorcerer_ide_view::view::View;

use super::asked::edits_in;
use super::by_hand::{answered, list_changed, text_of_main};
use super::documents::{block, document_at};
use super::keys::Desk;

// --- What is shown ---------------------------------------------------------------------------------

pub fn choices(view: &View) -> Choices {
    view.frame().choices.expect("the list is open")
}

/// The rows that can be chosen.
pub fn rows(view: &View) -> Vec<Choice> {
    let rows = choices(view).rows.into_iter();
    rows.filter(|row| row.is != ChoiceIs::NotToBeChosen)
        .collect()
}

pub fn texts(view: &View) -> Vec<String> {
    rows(view).into_iter().map(|row| row.text).collect()
}

/// The parts of `row` that are marked as what was typed.
pub fn marked(row: &Choice) -> Vec<&str> {
    let marks = row.marks.iter();
    marks.map(|mark| &row.text[mark.clone()]).collect()
}

pub fn chosen(view: &View) -> String {
    let chosen: Vec<Choice> = rows(view)
        .into_iter()
        .filter(|row| row.is == ChoiceIs::Chosen)
        .collect();
    assert_eq!(chosen.len(), 1, "{chosen:?}");
    chosen[0].text.clone()
}

/// What the last row says, which is none to choose.
pub fn said(view: &View) -> Option<String> {
    let last = choices(view).rows.pop()?;
    (last.is == ChoiceIs::NotToBeChosen).then_some(last.text)
}

pub fn line(view: &View) -> Option<String> {
    view.frame().prompt
}

pub fn assert_closed(view: &View) {
    assert_eq!(view.frame().choices, None);
    assert_eq!(line(view), None);
    assert_eq!(view.context("list"), Some("closed"));
    assert_eq!(view.context("prompt"), Some("closed"));
}

pub fn first_lines(desk: &Desk) -> Vec<&str> {
    let blocks = desk.view.blocks().iter();
    blocks.map(|block| block.first_line.as_str()).collect()
}

/// The block that the first head is in, and its byte there.
pub fn first_head(view: &View) -> (u64, usize) {
    let at = view.selections()[0].head();
    (at.block, at.byte)
}

// --- What the core says ----------------------------------------------------------------------------

pub fn found_rows(rows: Vec<WireFound>, complete: bool) -> Input {
    answered(Answer::Found {
        rows,
        complete,
        more: false,
    })
}

pub fn row_of(name: &str) -> WireFound {
    WireFound {
        name: name.to_string(),
        word: "fn".to_string(),
        file: "src/b.rs".to_string(),
        node: Some(node_of(name)),
        in_name: Vec::new(),
        in_file: Vec::new(),
        line: None,
        ignored: false,
    }
}

/// Line `number` of `src/b.rs`, with `piece` in the function `name`. Nothing of it is marked.
pub fn row_of_a_line(name: &str, number: usize, piece: &str) -> WireFound {
    WireFound {
        line: Some(WireFoundLine {
            number,
            at: WireByteInFile {
                version: "0".repeat(32),
                byte: number * 100,
            },
            piece: piece.to_string(),
            in_piece: Vec::new(),
        }),
        ..row_of(name)
    }
}

/// Another node for each name.
pub fn node_of(name: &str) -> WireNode {
    WireNode {
        position: 0,
        version: "0".repeat(32),
        hash: format!("{name:0>32}"),
    }
}

pub fn list_read(what: WireWhat) -> Input {
    Input::FromCore(Message::Push(Push::ListRead { what }))
}

/// The block that was asked for comes as number 2 below block 1, and the document is read once.
pub fn two_comes(view: &mut View) {
    let one = view.blocks()[0].clone();
    let two = WireBlock {
        file: "src/b.rs".to_string(),
        ..block(2, "two\n")
    };
    view.take(list_changed(1, &[1, 2], vec![two.clone()]));
    view.take(answered(Answer::BlockAdded {
        block: two.clone(),
        at: 0,
        was_there: false,
    }));
    assert_eq!(view.next_request(), Some(text_of_main()));
    view.take(document_at(1, vec![one, two]));
}

// --- What the core is asked ------------------------------------------------------------------------

/// The request to add `row` below block 1: its file, the very node that it carries, and the place of its line.
pub fn request_to_add(row: &WireFound) -> Request {
    Request::AddBlock {
        document: "main".to_string(),
        file: row.file.clone(),
        node: row.node.clone(),
        at: row.line.as_ref().map(|line| line.at.clone()),
        place: WirePlace::Below(1),
    }
}

/// The block, the bytes and the text of each edit that the view asks for now. None where it asks for nothing.
pub fn edits_asked(view: &mut View) -> Vec<(u64, (usize, usize), String)> {
    let Some(asked) = view.next_request() else {
        return Vec::new();
    };
    let edits = edits_in(asked).expect("something else than an edit is asked");
    let edits = edits.into_iter();
    edits
        .map(|edit| (edit.block, edit.range, edit.text))
        .collect()
}
