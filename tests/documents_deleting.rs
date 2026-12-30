//! A definition is deleted from a block, as one step of the history: its text goes, the blocks that it leaves blank go
//! with it, and one undo brings all of that back (section 4 of the design "Comfortable to edit in").

mod support;

use sorcerer_ide::documents::queries::definition_in_block::DefinitionInFile;
use sorcerer_ide::documents::{DocumentEvent, DocumentsRefusal, GroupNumber, InGroup};
use sorcerer_ide::workspace::Refusal;
use sorcerer_ide::workspace::queries::definition_at::{DefinitionAtRequest, definition_at};
use sorcerer_ide::workspace::queries::file_text::file_text;
use support::document_core::{Core, FN_AT, FN_NOW, IMPL_CLOCK, assert_turned, block_numbers, file};
use support::{A_PATH, NOW_COMMENTED, VERSION_A, told};

/// A method with all that goes with it, and one below it.
const METHODS: &str = "struct S;\n\nimpl S {\n    /// First.\n    #[inline]\n    fn a() {} // one\n\n    fn b() {}\n}\n\nfn d() {}\n";

/// The definition whose node begins with `first_line`, whichever block shows it.
fn definition(core: &Core, path: &str, first_line: &str) -> DefinitionInFile {
    let now = file_text(&core.workspace, &file(path)).unwrap();
    let request = DefinitionAtRequest {
        file: file(path),
        version: now.version,
        byte: core.text(path).find(first_line).unwrap(),
    };
    let found = definition_at(&core.workspace, &request).unwrap();
    DefinitionInFile {
        file: file(path),
        definition: found.unwrap(),
    }
}

fn delete(core: &Core, path: &str, first_line: &str) {
    core.try_to_delete(&definition(core, path, first_line))
        .unwrap();
}

/// The text of version A without `now`.
fn without_now() -> String {
    VERSION_A.replace(
        "    fn now(&self) -> SystemTime {\n        self.time\n    }\n",
        "",
    )
}

/// Undoes, makes it again and undoes it once more: both ways the text and the blocks are what they were.
fn assert_goes_back_and_forth(core: &Core, path: &str, before: &(String, Vec<(u64, String)>)) {
    let now = || (core.text(path), core.shows());
    let after = now();
    core.undo();
    assert_eq!(&now(), before);
    core.settle(path);
    core.redo();
    assert_eq!(now(), after);
    core.settle(path);
    core.undo();
    assert_eq!(&now(), before);
}

#[test]
fn a_definition_goes_with_its_block_and_comes_back() {
    let core = Core::with_at_and_now();
    let before = (core.text(A_PATH), core.shows());

    let found = core.definition_around(2, "self.time");
    let definition = &found.definition;
    assert_eq!((&*definition.word, &*definition.name), ("fn", "now"));
    assert_eq!(definition.lines, (35, 37));
    let deleted = core.try_to_delete(&found).unwrap();

    assert_eq!((deleted.group, deleted.lines), (GroupNumber(1), (35, 37)));
    assert_eq!(core.text(A_PATH), without_now());
    assert_eq!(core.order(), [1]);
    assert_turned(&core.undo(), &[2], &[]);
    core.redo();
    assert_goes_back_and_forth(&core, A_PATH, &before);
}

#[test]
fn the_block_of_the_impl_stays_when_a_method_in_it_goes() {
    let core = Core::over(A_PATH, VERSION_A);
    let clock = core.add(A_PATH, IMPL_CLOCK);
    let before = (core.text(A_PATH), core.shows());

    core.delete_around(clock, "self.time");

    let left = "impl Clock for FixedClock {\n}\n".to_string();
    assert_eq!(core.shows(), [(clock, left)]);
    assert_turned(&core.undo(), &[], &[]);
    core.redo();
    assert_goes_back_and_forth(&core, A_PATH, &before);
}

#[test]
fn the_blocks_of_both_methods_go_with_their_impl() {
    let core = Core::over(A_PATH, METHODS);
    core.add(A_PATH, "fn a() {}");
    core.add(A_PATH, "fn d() {}");
    core.add(A_PATH, "fn b() {}");
    let before = (core.text(A_PATH), core.shows());

    delete(&core, A_PATH, "impl S {");

    assert_eq!(core.text(A_PATH), "struct S;\n\nfn d() {}\n");
    assert_eq!(core.order(), [2]);
    assert_goes_back_and_forth(&core, A_PATH, &before);
}

/// The blank line between the two methods goes too, and comes back into no block.
#[test]
fn a_doc_comment_an_attribute_and_the_comment_after_it_go_with_a_method() {
    let core = Core::over(A_PATH, METHODS);
    let a = core.add(A_PATH, "fn a() {}");
    core.add(A_PATH, "fn b() {}");
    let before = (core.text(A_PATH), core.shows());

    let deleted = core.delete_around(a, "fn a");

    assert_eq!(deleted.lines, (4, 6));
    let left = "struct S;\n\nimpl S {\n    fn b() {}\n}\n\nfn d() {}\n";
    assert_eq!(core.text(A_PATH), left);
    assert_goes_back_and_forth(&core, A_PATH, &before);
}

#[test]
fn the_only_definition_of_a_file_goes_and_comes_back() {
    let core = Core::over(A_PATH, "fn a() {}\n");
    let a = core.add(A_PATH, "fn a() {}");
    let before = (core.text(A_PATH), core.shows());

    core.delete_around(a, "a");

    assert_eq!((core.text(A_PATH), core.order()), (String::new(), vec![]));
    assert_goes_back_and_forth(&core, A_PATH, &before);
}

/// Line ends of two bytes, letters of several, and no line end after the last line.
#[test]
fn an_undo_gives_every_byte_back() {
    let text = "// é\r\nimpl S {\r\n    /// ü\r\n    fn a() {} // ß\r\n\r\n    fn b() {}\r\n}\r\n\r\n#[x]\r\nfn d() { \"日本\" }";
    for (first_line, mark) in [("fn a() {}", "ß"), ("fn d() { \"日本\" }", "本")] {
        let core = Core::over(A_PATH, text);
        let block = core.add(A_PATH, first_line);
        let before = (core.text(A_PATH), core.shows());

        core.delete_around(block, mark);

        assert!(core.order().is_empty());
        assert_goes_back_and_forth(&core, A_PATH, &before);
    }
}

#[test]
fn a_block_with_a_definition_and_a_blank_line_goes() {
    let core = Core::with_at_and_now();
    let end = core.block(2).text.len();
    core.type_in(2, end..end, "\n");
    let before = (core.text(A_PATH), core.shows());

    core.delete_around(2, "self.time");

    assert_eq!(core.order(), [1]);
    core.undo();
    assert_eq!((core.text(A_PATH), core.shows()), before);
}

// With what else is in the history

#[test]
fn a_block_taken_out_before_comes_back_in_its_own_turn() {
    let core = Core::with_at_and_now();
    core.take_out(2);
    delete(&core, A_PATH, IMPL_CLOCK);

    assert_turned(&core.undo(), &[], &[]);
    assert_eq!(
        (core.text(A_PATH), core.order()),
        (VERSION_A.into(), vec![1])
    );
    assert_turned(&core.undo(), &[2], &[]);
    assert_eq!(core.order(), [1, 2]);
}

/// A redo takes out whatever the deletion leaves blank this time.
#[test]
fn a_block_added_after_the_undo_goes_with_the_redo() {
    let core = Core::over(A_PATH, METHODS);
    core.add(A_PATH, "fn b() {}");
    delete(&core, A_PATH, "impl S {");
    core.undo();
    core.settle(A_PATH);
    core.add(A_PATH, "fn a() {}");
    let before = (core.text(A_PATH), core.shows());

    core.redo();

    assert!(core.order().is_empty());
    assert_turned(&core.undo(), &[2, 1], &[]);
    assert_eq!((core.text(A_PATH), core.shows()), before);
}

/// `later` is typed below `now` and deleted, and both are undone. The redo of both comes before the core has parsed, so
/// `later` goes from the one block that has it with `now`. That block is divided by then, or is not.
#[test]
fn a_definition_that_went_before_its_block_was_divided_comes_back_in_a_part_of_it() {
    let core = Core::with_at_and_now();
    let now = "    fn now(&self) -> SystemTime {\n        self.time\n    }\n";
    let two = "    fn other(&self) {}\n    fn later(&self) {}\n";
    core.type_in(2, now.len()..now.len(), two);
    core.settle(A_PATH);
    delete(&core, A_PATH, "fn later(&self) {}");
    core.undo();
    core.undo();
    core.settle(A_PATH);
    core.redo();
    core.redo();
    core.settle(A_PATH);

    core.undo();

    let shown: String = core.shows().into_iter().map(|(_, text)| text).collect();
    assert!(shown.ends_with(&format!("{now}{two}")), "{shown}");
}

/// A method is typed at the `f` of `b` and undone, with the block of `a` right above. The four blanks that were before
/// the `f` begin its line again, so they are in its block and not in that of `a`.
#[test]
fn the_blanks_that_begin_a_line_are_in_the_block_that_has_the_rest_of_it() {
    let core = Core::over(
        A_PATH,
        "struct S;\n\nimpl S {\n    fn a() {}\n    fn b() {}\n}\n",
    );
    core.add(A_PATH, "fn a() {}");
    core.add(A_PATH, "fn b() {}");
    let before = core.shows();
    core.type_in(2, 4..4, "fn c() {}\n    ");
    core.settle(A_PATH);

    core.undo();
    core.settle(A_PATH);

    assert_eq!(core.shows(), before);
}

/// `later` is typed behind the `}` of `now` and undone, which leaves the line end that `now` had in the block of
/// `later`. What is typed there before the core has parsed is a block of whole lines all the same.
#[test]
fn a_line_end_is_in_the_block_that_has_the_rest_of_its_line() {
    let core = Core::with_at_and_now();
    let now = "    fn now(&self) -> SystemTime {\n        self.time\n    }";
    core.type_in(2, now.len()..now.len(), "\n    fn later(&self) {}");
    core.settle(A_PATH);
    core.undo();

    core.type_in(3, 0..0, "\n    fn just(&self) {}");
    core.settle(A_PATH);

    let shown = core.shows();
    let of_now = (2, format!("{now}\n"));
    let of_just = (3, "    fn just(&self) {}\n".to_string());
    assert_eq!(shown[1..], [of_now, of_just]);
}

#[test]
fn a_deletion_is_a_group_of_its_own_and_forgets_what_was_undone() {
    let core = Core::with_at_and_now();
    core.type_in(1, 0..0, "// one\n");
    core.undo();

    let deleted = core.delete_around(2, "self.time");

    assert_eq!(core.try_to_redo(), Err(DocumentsRefusal::NothingToRedo));
    let group = deleted.group;
    let typed = core.try_to_type(&core.block(1), 0..0, "x", InGroup::Numbered(group));
    assert_eq!(typed, Err(DocumentsRefusal::GroupClosed { group }));
}

/// `## B` ends where a block of what is left of `# T` ends. Its text comes back into its own block alone.
#[test]
fn a_section_comes_back_beside_the_one_above_it() {
    let path = "notes.md";
    let text = "# T\n\nIt.\n\n## B\n\nb\n";
    let core = Core::over(path, text);
    let b = core.add(path, "## B");
    core.delete_around(b, "b");
    core.settle(path);
    let t = core.add(path, "# T");
    assert_eq!(core.shows(), [(t, "# T\n\nIt.\n".to_string())]);

    assert_turned(&core.undo(), &[b], &[]);

    assert_eq!(core.text(path), text);
    let with_b: Vec<u64> = core
        .shows()
        .into_iter()
        .filter(|(_, text)| text.contains("## B"))
        .map(|(number, _)| number)
        .collect();
    assert_eq!(with_b, [b]);
}

/// The `impl` shows the text that comes back in it, so the block of `now` stays away.
#[test]
fn a_block_added_around_a_deleted_one_has_its_text() {
    let core = Core::with_at_and_now();
    core.delete_around(2, "self.time");
    let clock = core.add(A_PATH, IMPL_CLOCK);

    assert_turned(&core.undo(), &[], &[2]);

    assert_eq!(core.order(), [1, clock]);
    assert!(core.block(clock).text.contains("self.time"));
    assert_eq!(core.text(A_PATH), VERSION_A);
}

#[test]
fn a_deletion_that_leaves_no_block_is_saved_and_so_is_its_undo() {
    let core = Core::over(A_PATH, VERSION_A);
    let now = core.add(A_PATH, FN_NOW);
    core.delete_around(now, "self.time");

    assert_eq!(core.space_w(), [A_PATH]);
    assert_eq!(core.disk.read(A_PATH).unwrap(), without_now());
    core.undo();
    assert_eq!(core.space_w(), [A_PATH]);
    assert_eq!(core.disk.read(A_PATH).unwrap(), VERSION_A);
}

// With others

#[test]
fn a_deletion_is_undone_over_a_change_elsewhere() {
    let core = Core::with_at_and_now();
    core.delete_around(2, "self.time");
    core.agent_replaces(
        A_PATH,
        FN_AT,
        "pub fn at(time: SystemTime) -> Self { todo!() }",
    );

    assert_turned(&core.undo(), &[2], &[]);

    assert!(core.block(1).text.contains("todo!()"));
    assert!(core.block(2).text.contains("self.time"));
}

#[test]
fn a_deletion_that_an_agent_changed_the_place_of_is_refused_and_then_passed_over() {
    let core = Core::with_at_and_now();
    core.type_in(1, 0..0, "    // one\n");
    core.delete_around(2, "self.time");
    let clock = "impl Clock for FixedClock {\n    // nothing\n}";
    core.agent_replaces(A_PATH, IMPL_CLOCK, clock);
    let before = (core.text(A_PATH), core.shows());

    let refused = core.try_to_undo();

    let changed_since = |refusal| {
        matches!(
            refusal,
            Err(DocumentsRefusal::Workspace(Refusal::ChangedSince { .. }))
        )
    };
    assert!(changed_since(refused));
    assert_eq!((core.text(A_PATH), core.shows()), before);
    core.undo();
    assert!(!core.text(A_PATH).contains("// one"));
}

#[test]
fn a_definition_that_changed_since_the_question_stays() {
    let core = Core::with_at_and_now();
    let found = core.definition_around(2, "self.time");
    core.agent_replaces(A_PATH, FN_NOW, NOW_COMMENTED);
    let before = (core.text(A_PATH), core.shows());

    let refused = core.try_to_delete(&found);

    let changed = matches!(
        refused,
        Err(DocumentsRefusal::Workspace(Refusal::NodeChanged { .. }))
    );
    assert!(changed, "{refused:?}");
    assert_eq!((core.text(A_PATH), core.shows()), before);
    assert_eq!(core.try_to_undo(), Err(DocumentsRefusal::NothingToUndo));
}

/// The comment is not in the node, so its id is the same. It would go too, and nobody was asked about it.
#[test]
fn what_an_agent_put_beside_it_since_the_question_does_not_go() {
    for (mark, text) in [
        ("    fn now", "    /// Says when it is.\n"),
        ("    fn now", "    // From the agent.\n"),
        ("    fn now", "    #[must_use]\n"),
        ("\n}\n", " // Ends `now`."),
    ] {
        let core = Core::with_at_and_now();
        let found = core.definition_around(2, "self.time");
        let before = core.text(A_PATH);
        let at = before.rfind(mark).unwrap();
        core.agent_types(A_PATH, at..at, text);
        let with_it = core.text(A_PATH);

        let refused = core.try_to_delete(&found);

        assert_eq!(refused, Err(DocumentsRefusal::DefinitionChanged), "{text}");
        assert_eq!(core.text(A_PATH), with_it);
        assert_eq!(core.order(), [1, 2]);
        // Asked again, the question names it and all of it goes.
        core.follow();
        core.delete_around(2, "self.time");
        assert_eq!(core.text(A_PATH), without_now(), "{text}");
    }
}

/// The file changed above `now` after the text was read that the question is about, and again after the question.
#[test]
fn a_change_elsewhere_moves_the_question_and_the_deletion() {
    let core = Core::with_at_and_now();
    let read = core.block(2);
    let byte = read.text.find("self.time").unwrap();
    core.agent_types(A_PATH, 0..0, "// top\n");

    let found = core.definition_at(&read, byte).unwrap().unwrap();
    assert_eq!(found.definition.lines, (36, 38));
    core.settle(A_PATH);
    core.agent_types(A_PATH, 0..0, "// top\n");
    let deleted = core.try_to_delete(&found).unwrap();

    assert_eq!(deleted.lines, (37, 39));
    assert_eq!(
        core.text(A_PATH),
        format!("// top\n// top\n{}", without_now())
    );
}

#[test]
fn a_whole_file_has_its_definitions_too() {
    let core = Core::over(A_PATH, VERSION_A);
    let whole = core.add(A_PATH, "file");
    let read = core.block(whole);
    let byte = read.text.find("self.time").unwrap();
    core.agent_types(A_PATH, 0..0, "// top\n");

    let found = core.definition_at(&read, byte).unwrap().unwrap();
    core.try_to_delete(&found).unwrap();

    assert_eq!(
        core.shows(),
        [(whole, format!("// top\n{}", without_now()))]
    );
    core.undo();
    assert_eq!(core.text(A_PATH), format!("// top\n{VERSION_A}"));
}

#[test]
fn where_no_definition_is_none_is_found() {
    let core = Core::over(A_PATH, VERSION_A);
    let line = core.add(A_PATH, "use std::time::SystemTime;");
    assert_eq!(core.definition_at(&core.block(line), 3), Ok(None));
}

#[test]
fn in_a_file_that_does_not_parse_nothing_is_found() {
    let core = Core::with_at_and_now();
    core.type_in(2, 0..0, "}}}");

    let refused = core.definition_at(&core.block(2), 8);

    let not_parsing = matches!(
        refused,
        Err(DocumentsRefusal::Workspace(Refusal::NotParsing { .. }))
    );
    assert!(not_parsing, "{refused:?}");
}

#[test]
fn who_watches_is_told_of_the_blocks_that_went_and_came() {
    let core = Core::with_at_and_now();
    told(&core.documents);
    let orders = || -> Vec<_> {
        let told = told(&core.documents).into_iter();
        told.filter_map(|event| match event {
            DocumentEvent::BlocksChanged { order, .. } => Some(order),
            _ => None,
        })
        .collect()
    };

    core.delete_around(2, "self.time");
    assert_eq!(orders(), [block_numbers(&[1])]);
    core.undo();
    assert_eq!(orders(), [block_numbers(&[1, 2])]);
}
