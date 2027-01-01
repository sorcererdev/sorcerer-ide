//! A document is given its blocks anew, with no history, and says what is in it, shown and away.

mod support;

use sorcerer_ide::documents::commands::lay_out_blocks::{
    LaidOut, LayOutBlocksRequest, lay_out_blocks,
};
use sorcerer_ide::documents::queries::every_block::{BlockListed, ShownOrAway, every_block};
use sorcerer_ide::documents::{
    BlockNumber, DocumentEvent, DocumentName, DocumentsRefusal, Role, RoleKind,
};
use support::document_core::{Core, file};
use support::told;

const FIRST: &str = "1.md";
const SECOND: &str = "2.md";

fn a_role(kind: RoleKind, depth: usize) -> Role {
    Role { kind, depth }
}

fn laid(path: &str, kind: RoleKind, depth: usize) -> LaidOut {
    LaidOut {
        file: file(path),
        role: a_role(kind, depth),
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
        laid(SECOND, RoleKind::Note, 0),
        laid(FIRST, RoleKind::Answer, 1),
    ];
    lay_out(&core, blocks).unwrap();

    let shown = core.blocks();
    let as_laid: Vec<_> = shown
        .iter()
        .map(|block| (block.number.0, block.file.as_str(), &*block.text))
        .collect();
    assert_eq!(as_laid, [(2, SECOND, ""), (3, FIRST, "one\n")]);
    assert_eq!(shown[0].role, Some(a_role(RoleKind::Note, 0)));
    assert_eq!(shown[1].role, Some(a_role(RoleKind::Answer, 1)));
    let told = told(&core.documents);
    let [DocumentEvent::BlocksChanged { order, blocks, .. }] = &told[..] else {
        panic!("expected one list, got {told:?}");
    };
    assert_eq!(order, &[BlockNumber(2), BlockNumber(3)]);
    assert_eq!(blocks, &shown);
}

#[test]
fn nothing_from_before_a_layout_is_undone() {
    let core = with_the_first();
    core.type_in(1, 0..0, "and ");
    core.undo();
    core.take_out(1);

    lay_out(&core, vec![laid(SECOND, RoleKind::Note, 0)]).unwrap();

    assert_eq!(core.try_to_undo(), Err(DocumentsRefusal::NothingToUndo));
    assert_eq!(core.try_to_redo(), Err(DocumentsRefusal::NothingToRedo));
    assert_eq!(listed(&core).len(), 1);
}

#[test]
fn a_file_that_cannot_be_read_refuses_all_of_it() {
    let core = with_the_first();
    let before = core.blocks();

    let blocks = vec![
        laid(SECOND, RoleKind::Note, 0),
        laid("3.md", RoleKind::Note, 0),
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

    lay_out(&core, vec![laid(FIRST, RoleKind::Note, 0)]).unwrap();
    assert_eq!(listed(&core).len(), 1);
}

#[test]
fn a_document_that_was_never_opened_has_no_list() {
    let core = with_the_first();

    let name = DocumentName::new("notes").unwrap();

    let refused = every_block(&core.documents, &name);
    assert_eq!(refused, Err(DocumentsRefusal::NoSuchDocument { name }));
}
