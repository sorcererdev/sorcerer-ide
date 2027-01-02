//! Documents of a few blocks given as text, and putting the cursor at a byte of one.

use sorcerer_ide::protocol::messages::{
    Answer, Message, Reply, Request, WireBlock, WireBlockEdit, WireDocument,
};
use sorcerer_ide_view::actions::action::Action;
use sorcerer_ide_view::color::colors::NoColors;
use sorcerer_ide_view::frame::{Frame, Row};
use sorcerer_ide_view::input::Input;
use sorcerer_ide_view::keys::built_in::built_in;
use sorcerer_ide_view::keys::read_mapping::read_mapping;
use sorcerer_ide_view::selections::hidden_indent::HiddenIndent;
use sorcerer_ide_view::selections::indentation::Level;
use sorcerer_ide_view::selections::text::{BlockText, LineStarts, Shown};
use sorcerer_ide_view::to_review::MarksOfABlock;
use std::sync::LazyLock;

use sorcerer_ide_view::view::View;

/// A view of `blocks` with 20 rows of text, its mapping read from `toml`, which may name a
/// built-in one as its parent.
pub fn view_of_blocks_with_mapping(toml: &str, blocks: Vec<WireBlock>) -> View {
    let mapping = read_mapping(toml, &|name| built_in(name)).unwrap();
    let mut view = View::opening(None, Box::new(NoColors), mapping);
    view.take(document(blocks));
    view.take(Input::Resize { rows: 20 });
    view
}

/// The core's reply that gives the document `main` with `blocks`.
pub fn document(blocks: Vec<WireBlock>) -> Input {
    document_at(0, blocks)
}

/// The same, read when the list of its blocks had the number `list`.
pub fn document_at(list: u64, blocks: Vec<WireBlock>) -> Input {
    Input::FromCore(Message::Reply(Reply::Ok(Answer::Document(WireDocument {
        name: "main".to_string(),
        list,
        blocks,
    }))))
}

/// A block shown whole: `text` is the file's, from its line 1.
pub fn block(number: u64, text: &str) -> WireBlock {
    WireBlock {
        number,
        file: "src/a.rs".to_string(),
        kind: "file".to_string(),
        first_line: String::new(),
        state: "shown".to_string(),
        reason: None,
        lines: (1, text.lines().count()),
        text: text.to_string(),
        version: "0".repeat(32),
        last_change: 0,
        finding: 0,
        unsaved: false,
        to_review: vec![],
        taken_out: vec![],
        brought: None,
        role: None,
    }
}

/// A block whose text is not shown, so that it has no line.
pub fn lost_block(number: u64) -> WireBlock {
    WireBlock {
        state: "lost".to_string(),
        ..block(number, "one\n")
    }
}

/// The request of a client that types `text` at the byte `at` of `block`, as `block` was read, in a
/// change of its own.
pub fn typed_at(block: &WireBlock, at: usize, text: &str) -> Request {
    Request::TypeInBlocks {
        document: "main".to_string(),
        edits: vec![WireBlockEdit {
            block: block.number,
            version: block.version.clone(),
            last_change: block.last_change,
            finding: block.finding,
            range: (at, at),
            text: text.to_string(),
        }],
        group: None,
    }
}

/// The text of a block that is a whole file, for a test to make a [`DocumentText`] of.
pub fn whole_file<'a>(number: u64, text: &'a str, line_starts: &'a LineStarts) -> BlockText<'a> {
    static NOTHING: LazyLock<HiddenIndent> = LazyLock::new(HiddenIndent::default);
    BlockText {
        number,
        shown: Shown::ItsText,
        text,
        line_starts,
        hidden: &NOTHING,
        level: Level::Blanks(4),
        first_line_in_file: 1,
        matches: &[],
        marks: MarksOfABlock::default(),
        rows_below: 0,
    }
}

/// Puts an empty selection at `byte` of the first block, by moves from its first line.
pub fn put_the_head_at(view: &mut View, byte: usize) {
    let text = view.blocks()[0].text.clone();
    let before = &text[..byte];
    let line_start = before.rfind('\n').map_or(0, |at| at + 1);
    let downs = before.matches('\n').count();
    // As many as the line has at most: what the block hides is not gone over.
    let rights = text[line_start..byte].chars().count();
    for action in ["collapse head", "move first_line", "move line_start"] {
        run(view, action);
    }
    for _ in 0..downs {
        run(view, "move down");
    }
    for _ in 0..rights {
        if head(view) < byte {
            run(view, "move right");
        }
    }
    assert_eq!(anchor_and_head(view), (byte, byte));
}

/// Runs the action written `action`, such as `move down`.
pub fn run(view: &mut View, action: &str) {
    view.run(Action::of_text(action).unwrap());
}

/// The byte the first selection's head is at.
pub fn head(view: &View) -> usize {
    view.selections()[0].head().byte
}

/// The bytes the first selection's anchor and head are at.
pub fn anchor_and_head(view: &View) -> (usize, usize) {
    (view.selections()[0].anchor().byte, head(view))
}

/// The rows of `frame` without what is not drawn of them: the number of the block of each header is 0.
pub fn rows_drawn(frame: &Frame) -> Vec<Row> {
    let mut rows = frame.rows.clone();
    for row in &mut rows {
        if let Row::Header { block, .. } = row {
            *block = 0;
        }
    }
    rows
}
