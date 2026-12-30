//! Edits of whole files are one step of the history of a document, whether or not it has a block there. It is how a
//! rejected change of an agent goes (section 1 of the design "Work with agents").

mod support;

use sorcerer_ide::documents::commands::type_in_files::{
    TypeInFilesRequest, TypedInFiles, type_in_files,
};
use sorcerer_ide::documents::{DocumentName, DocumentsRefusal, GroupNumber};
use sorcerer_ide::kernel::hex_start::HexStart;
use sorcerer_ide::workspace::commands::save_file::{SaveFileRequest, save_file};
use sorcerer_ide::workspace::queries::changes_after::{ChangesAfterRequest, changes_after};
use sorcerer_ide::workspace::queries::file_text::file_text;
use sorcerer_ide::workspace::{
    Author, LastChange, LastChanges, Refusal, TextEdit, TimeOfTheVersion,
};
use support::document_core::{AGENT, Core, assert_turned, file};
use support::{A_PATH, VERSION_A};

const B_PATH: &str = "src/b.rs";
const TEXT_B: &str = "fn b() {\n    1;\n}\n";

/// The edit that puts `new` in place of the only `old` of the file, as it is now.
fn in_place_of(core: &Core, path: &str, old: &str, new: &str) -> TextEdit {
    let now = file_text(&core.workspace, &file(path)).unwrap();
    let start = now.text.find(old).unwrap();
    TextEdit {
        file: file(path),
        version: HexStart::parse(&now.version.to_string()).unwrap(),
        time: TimeOfTheVersion::Latest,
        range: start..start + old.len(),
        text: new.to_string(),
    }
}

fn last_change(core: &Core, path: &str) -> LastChange {
    let request = ChangesAfterRequest {
        file: file(path),
        after: LastChange::NoneYet,
    };
    changes_after(&core.workspace, &request)
        .unwrap()
        .last_change
}

fn seen_now(core: &Core, paths: &[&str]) -> LastChanges {
    let files = paths.iter();
    files
        .map(|path| (file(path), last_change(core, path)))
        .collect()
}

fn try_to_type(
    core: &Core,
    edits: Vec<TextEdit>,
    seen: LastChanges,
) -> Result<TypedInFiles, DocumentsRefusal> {
    let request = TypeInFilesRequest {
        document: DocumentName::main(),
        edits,
        seen,
        author: Author::Person,
    };
    type_in_files(&core.documents, &request)
}

/// Line 36 as two lines and line 29 as another, in one call.
fn change_both(core: &Core) -> TypedInFiles {
    let edits = vec![
        in_place_of(
            core,
            A_PATH,
            "        self.time\n",
            "        let time = self.time;\n        time\n",
        ),
        in_place_of(
            core,
            A_PATH,
            "        Self { time }\n",
            "        FixedClock { time }\n",
        ),
    ];
    try_to_type(core, edits, seen_now(core, &[A_PATH])).unwrap()
}

fn both_changed() -> String {
    VERSION_A
        .replace(
            "        self.time\n",
            "        let time = self.time;\n        time\n",
        )
        .replace("        Self { time }\n", "        FixedClock { time }\n")
}

#[test]
fn edits_in_two_blocks_are_one_step() {
    let core = Core::with_at_and_now();
    let before = core.shows();

    let typed = change_both(&core);

    assert_eq!(typed.group, GroupNumber(1));
    assert_eq!(typed.files.len(), 1);
    assert_eq!(typed.changes.len(), 2, "one for each block");
    assert_eq!(core.text(A_PATH), both_changed());
    let after = core.shows();
    assert!(after[0].1.contains("FixedClock { time }"));
    assert!(after[1].1.contains("let time = self.time;\n        time\n"));
    for _ in 0..2 {
        let undone = core.undo();
        assert_turned(&undone, &[], &[]);
        assert_eq!(undone.files_unseen, []);
        assert_eq!(core.text(A_PATH), VERSION_A);
        assert_eq!(core.shows(), before);
        core.settle(A_PATH);
        assert_eq!(core.redo().files_unseen, []);
        assert_eq!(core.text(A_PATH), both_changed());
        assert_eq!(core.shows(), after);
        core.settle(A_PATH);
    }
}

#[test]
fn a_file_with_no_block_is_edited_and_named_by_the_undo() {
    let core = Core::over(A_PATH, VERSION_A);

    let typed = change_both(&core);

    assert_eq!(typed.changes, []);
    assert_eq!(core.text(A_PATH), both_changed());
    let undone = core.undo();
    assert_eq!(core.text(A_PATH), VERSION_A);
    assert_turned(&undone, &[], &[]);
    assert_eq!(undone.files_unseen, [file(A_PATH)]);
    assert_eq!(core.redo().files_unseen, [file(A_PATH)]);
    assert_eq!(core.text(A_PATH), both_changed());
    core.undo();
    assert_eq!(core.text(A_PATH), VERSION_A);
}

#[test]
fn a_file_with_no_block_is_saved_with_the_document_until_it_is_saved() {
    let core = Core::over(A_PATH, VERSION_A);
    change_both(&core);
    core.follow();

    assert_eq!(core.space_w(), [A_PATH]);

    core.agent_types(A_PATH, 0..0, "// An agent's.\n");
    core.follow();
    assert_eq!(core.space_w(), [""; 0], "it is the agent's to save");
}

/// An agent changes the file as well, saves it, and changes it again.
#[test]
fn a_file_with_no_block_is_left_alone_once_an_agent_has_saved_it() {
    let core = Core::over(A_PATH, VERSION_A);
    change_both(&core);
    core.agent_types(A_PATH, 0..0, "// An agent's.\n");
    let request = SaveFileRequest {
        file: Some(file(A_PATH)),
        author: AGENT,
    };
    save_file(&core.workspace, &request).unwrap();

    core.agent_types(A_PATH, 0..0, "// Half made.\n");
    core.follow();

    assert_eq!(core.space_w(), [""; 0]);
}

#[test]
fn a_file_with_no_block_is_saved_under_its_new_name() {
    let core = Core::over(A_PATH, VERSION_A);
    change_both(&core);
    core.follow();

    core.rename(A_PATH, B_PATH);

    assert_eq!(core.space_w(), [B_PATH]);
}

#[test]
fn nothing_is_typed_when_one_file_has_moved_on() {
    let core = Core::with_at_and_now();
    core.disk.write(B_PATH, TEXT_B);
    let edits = vec![
        in_place_of(&core, A_PATH, "self.time", "time"),
        in_place_of(&core, B_PATH, "1;", "2;"),
    ];
    let seen = seen_now(&core, &[A_PATH, B_PATH]);
    core.agent_types(B_PATH, 0..0, "// An agent's.\n");

    let refused = try_to_type(&core, edits, seen);

    let moved_on = Refusal::TextChanged { file: file(B_PATH) };
    assert_eq!(refused, Err(DocumentsRefusal::Workspace(moved_on)));
    assert_eq!(core.text(A_PATH), VERSION_A);
    assert_eq!(core.try_to_undo(), Err(DocumentsRefusal::NothingToUndo));
}

#[test]
fn edits_in_two_files_are_taken_back_by_one_undo() {
    let core = Core::with_at_and_now();
    core.disk.write(B_PATH, TEXT_B);
    let edits = vec![
        in_place_of(&core, A_PATH, "self.time", "time"),
        in_place_of(&core, B_PATH, "1;", "2;"),
    ];
    try_to_type(&core, edits, seen_now(&core, &[A_PATH, B_PATH])).unwrap();

    let undone = core.undo();

    assert_eq!(core.text(A_PATH), VERSION_A);
    assert_eq!(core.text(B_PATH), TEXT_B);
    assert_eq!(undone.files_unseen, [file(B_PATH)]);
}

#[test]
fn a_text_put_between_two_blocks_is_in_neither() {
    let core = Core::with_at_and_now();
    let before = core.shows();
    let end_of_at = core.text(A_PATH).find("}\n\nimpl Clock").unwrap();
    let edit = TextEdit {
        range: end_of_at..end_of_at,
        text: "\n    fn new() {}\n".to_string(),
        ..in_place_of(&core, A_PATH, "}", "")
    };

    try_to_type(&core, vec![edit], seen_now(&core, &[A_PATH])).unwrap();

    assert_eq!(core.shows(), before);
    assert_eq!(core.undo().files_unseen, [file(A_PATH)]);
    assert_eq!(core.redo().files_unseen, [file(A_PATH)]);
    assert_eq!(core.shows(), before);
}

#[test]
fn a_step_of_files_follows_a_change_that_still_waits() {
    let core = Core::with_at_and_now();
    core.agent_types(A_PATH, 0..0, "// An agent's.\n");

    change_both(&core);

    assert!(core.shows()[1].1.contains("let time = self.time;"));
    core.follow();
    assert!(core.shows()[1].1.contains("let time = self.time;"));
    core.undo();
    let with_the_agents = format!("// An agent's.\n{VERSION_A}");
    assert_eq!(core.text(A_PATH), with_the_agents);
}

#[test]
fn nothing_is_added_to_a_step_of_files_and_it_forgets_what_was_undone() {
    let core = Core::with_at_and_now();
    core.type_in(1, 0..0, "x");
    core.undo();

    let typed = change_both(&core);

    assert_eq!(core.try_to_redo(), Err(DocumentsRefusal::NothingToRedo));
    core.type_in(1, 0..0, "y");
    core.undo();
    assert_eq!(core.text(A_PATH), both_changed());
    assert_eq!(core.undo().group, typed.group);
    assert_eq!(core.text(A_PATH), VERSION_A);
}
