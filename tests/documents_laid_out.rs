//! A document is given its blocks anew, with no history, and says what is in it, shown and away.

mod support;

use sorcerer_ide::documents::commands::lay_out_blocks::{
    LaidOut, LayOutBlocksRequest, lay_out_blocks,
};
use sorcerer_ide::documents::queries::every_block::{BlockListed, ShownOrAway, every_block};
use sorcerer_ide::documents::{
    Asking, AskingState, Begins, BlockNumber, DocumentEvent, DocumentName, DocumentsRefusal, Role,
    RoleKind,
};
use support::document_core::{Core, file};
use support::flat_core::{asking, in_short, role_of};
use support::told;

const FIRST: &str = "1.md";
const SECOND: &str = "2.md";

fn laid(called: u64, path: &str, role: Role) -> LaidOut {
    LaidOut {
        called: BlockNumber(called),
        file: file(path),
        role,
    }
}

/// A core with the two files, and the first one as block 1.
fn with_the_first() -> Core {
    let core = Core::over(FIRST, "one\n");
    core.disk.write(SECOND, "");
    core.add(FIRST, "file");
    core
}

fn lay_out(core: &Core, blocks: Vec<LaidOut>) -> Result<(), DocumentsRefusal> {
    let document = DocumentName::main();
    lay_out_blocks(&core.documents, &LayOutBlocksRequest { document, blocks })
}

fn listed(core: &Core) -> Vec<BlockListed> {
    every_block(&core.documents, &DocumentName::main()).unwrap()
}

#[test]
fn a_document_shows_what_was_laid_out_and_nothing_else() {
    let core = with_the_first();
    told(&core.documents);

    let blocks = vec![
        laid(1, SECOND, role_of("text")),
        laid(2, FIRST, role_of("question")),
    ];
    lay_out(&core, blocks).unwrap();

    let shown = core.blocks();
    let as_laid: Vec<_> = shown
        .iter()
        .map(|block| (in_short(block), block.file.as_str(), &*block.text))
        .collect();
    let expected = [
        ("2 text".to_string(), SECOND, ""),
        ("3 question".to_string(), FIRST, "one\n"),
    ];
    assert_eq!(as_laid, expected);
    let told = told(&core.documents);
    let [DocumentEvent::BlocksChanged { order, blocks, .. }] = &told[..] else {
        panic!("expected one list, got {told:?}");
    };
    assert_eq!(order, &[BlockNumber(2), BlockNumber(3)]);
    assert_eq!(blocks, &shown);
}

/// The request calls them 1 and 2, and the document has had a block 1.
#[test]
fn an_answer_is_of_its_question_under_the_number_that_this_gets() {
    let core = with_the_first();

    let blocks = vec![
        laid(1, SECOND, role_of("question+")),
        laid(2, FIRST, role_of("answer/1")),
    ];
    lay_out(&core, blocks).unwrap();

    let shown: Vec<String> = core.blocks().iter().map(in_short).collect();
    assert_eq!(shown, ["2 question", "3 answer/2"]);
}

#[test]
fn a_question_goes_on_from_another_under_the_number_that_this_gets() {
    let core = with_the_first();
    let goes_on_from = |number| Role {
        kind: RoleKind::Question(Asking {
            begins: Begins::From(BlockNumber(number)),
            ..asking(AskingState::Open)
        }),
    };

    let blocks = vec![
        laid(1, SECOND, role_of("question+")),
        laid(2, FIRST, goes_on_from(1)),
    ];
    lay_out(&core, blocks).unwrap();

    assert_eq!(core.block(3).role, Some(goes_on_from(2)));
}

#[test]
fn nothing_from_before_a_layout_is_undone() {
    let core = with_the_first();
    core.type_in(1, 0..0, "and ");
    core.undo();
    core.take_out(1);

    lay_out(&core, vec![laid(1, SECOND, role_of("text"))]).unwrap();

    assert_eq!(core.try_to_undo(), Err(DocumentsRefusal::NothingToUndo));
    assert_eq!(core.try_to_redo(), Err(DocumentsRefusal::NothingToRedo));
    assert_eq!(listed(&core).len(), 1);
}

#[test]
fn a_file_that_cannot_be_read_refuses_all_of_it() {
    let core = with_the_first();
    let before = core.blocks();

    let blocks = vec![
        laid(1, SECOND, role_of("text")),
        laid(2, "3.md", role_of("text")),
    ];

    assert!(lay_out(&core, blocks).is_err());
    assert_eq!(core.blocks(), before);
}

#[test]
fn a_block_that_is_away_is_listed_until_a_save_forgets_it() {
    let core = with_the_first();
    core.add(SECOND, "file");
    core.take_out(1);

    let of = |number, path, is| BlockListed {
        number: BlockNumber(number),
        file: file(path),
        role: None,
        is,
    };
    let second = of(2, SECOND, ShownOrAway::Shown);
    let both = [of(1, FIRST, ShownOrAway::Away), second.clone()];
    assert_eq!(listed(&core), both);

    lay_out(&core, vec![laid(1, FIRST, role_of("text"))]).unwrap();
    assert_eq!(listed(&core).len(), 1);
}

#[test]
fn a_document_that_was_never_opened_has_no_list() {
    let core = with_the_first();

    let name = DocumentName::new("notes").unwrap();

    let refused = every_block(&core.documents, &name);
    assert_eq!(refused, Err(DocumentsRefusal::NoSuchDocument { name }));
}
