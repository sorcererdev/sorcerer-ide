//! What one agent changed: how many definitions and files, and the code that shows them.

mod support;

use sorcerer_ide::review::queries::changed_by::changed_by;
use sorcerer_ide::review::{ChangedBy, CodeChanged};
use sorcerer_ide::workspace::{Author, SessionNumber};
use support::document_core::file;
use support::review_core::{FIRST, ReviewCore, second};
use support::{A_PATH, VERSION_A};

const LINE_36: &str = "        self.time\n";
const NEW: &str = "src/new.rs";

fn over_version_a() -> ReviewCore {
    ReviewCore::over(A_PATH, VERSION_A)
}

/// What session 1 changed.
fn by_the_first(core: &ReviewCore) -> ChangedBy {
    changed_by(&core.review, SessionNumber::FIRST)
}

/// The code to show, each as its file and its first line of text, or `all` for a whole file.
fn code(core: &ReviewCore) -> Vec<(String, String)> {
    let code = by_the_first(core).code.into_iter();
    code.map(|code| (code.file.to_string(), first_line(core, &code)))
        .collect()
}

fn first_line(core: &ReviewCore, code: &CodeChanged) -> String {
    let Some(id) = code.node else {
        return "all".to_string();
    };
    let nodes = core.core.nodes(code.file.as_str());
    let node = nodes.iter().find(|node| node.id == id);
    node.expect("it is a node of the file now")
        .first_line
        .clone()
}

fn in_a(line: &str) -> (String, String) {
    (A_PATH.to_string(), line.to_string())
}

const FN_AT: &str = "pub fn at(time: SystemTime) -> Self {";
const FN_NOW: &str = "fn now(&self) -> SystemTime {";

#[test]
fn nothing_was_changed() {
    assert_eq!(by_the_first(&over_version_a()), ChangedBy::default());
}

#[test]
fn two_definitions_are_2_and_come_down_the_file() {
    let core = over_version_a();
    core.replaces(FIRST, A_PATH, LINE_36, "        self.time.later()\n");
    core.replaces(FIRST, A_PATH, "Self { time }", "Self { time: time }");

    assert_eq!(by_the_first(&core).count, 2);
    assert_eq!(code(&core), [in_a(FN_AT), in_a(FN_NOW)]);
}

#[test]
fn what_another_did_or_a_person_kept_is_not_counted() {
    let core = over_version_a();
    core.replaces(second(), A_PATH, LINE_36, "        self.time.later()\n");
    assert_eq!(by_the_first(&core).count, 0);

    core.replaces(FIRST, A_PATH, "Self { time }", "Self { time: time }");
    assert_eq!(code(&core), [in_a(FN_AT)]);

    core.accept(&[core.row("at").as_seen()]);
    assert_eq!(by_the_first(&core), ChangedBy::default());
}

/// The second changed one more line of it.
#[test]
fn a_definition_of_two_agents_counts_for_both() {
    let core = over_version_a();
    core.replaces(
        FIRST,
        A_PATH,
        LINE_36,
        "        let it = self.time;\n        it\n",
    );
    core.replaces(second(), A_PATH, "        it\n", "        it.later()\n");

    assert_eq!(by_the_first(&core).count, 1);
    let of_the_second = changed_by(&core.review, SessionNumber::FIRST.next());
    assert_eq!(of_the_second, by_the_first(&core));
}

#[test]
fn a_new_file_is_shown_whole() {
    let core = over_version_a();
    core.makes(FIRST, NEW, "fn one() {}\n\nfn two() {}\n");

    assert_eq!(by_the_first(&core).count, 1);
    assert_eq!(code(&core), [(NEW.to_string(), "all".to_string())]);
}

#[test]
fn files_deleted_and_renamed_are_counted_and_have_no_code() {
    let core = over_version_a();
    core.core.disk.write("src/gone.rs", "fn gone() {}\n");
    core.core.disk.write("src/before.rs", "fn before() {}\n");
    core.deletes(FIRST, "src/gone.rs");
    core.renames(FIRST, "src/before.rs", "src/after.rs");

    let changed = by_the_first(&core);
    assert_eq!((changed.count, changed.code), (2, Vec::new()));
}

#[test]
fn an_outer_definition_comes_before_the_one_in_it() {
    let core = over_version_a();
    core.replaces(FIRST, A_PATH, LINE_36, "        self.time.later()\n");
    core.replaces(
        FIRST,
        A_PATH,
        "impl Clock for FixedClock",
        "impl Clock for  FixedClock",
    );

    assert_eq!(
        code(&core),
        [in_a("impl Clock for  FixedClock {"), in_a(FN_NOW)]
    );
}

/// A new `use` is in no definition.
#[test]
fn a_change_in_no_definition_shows_the_whole_file_where_nothing_else_does() {
    let core = ReviewCore::over(NEW, "use std::fmt;\n\nfn one() {}\n");
    core.replaces(FIRST, NEW, "fmt", "io");
    assert_eq!(by_the_first(&core).count, 1);
    assert_eq!(code(&core), [(NEW.to_string(), "all".to_string())]);

    core.replaces(FIRST, NEW, "one() {}", "one() { 1; }");
    assert_eq!(by_the_first(&core).count, 2);
    let of_the_fn = "fn one() { 1; }".to_string();
    assert_eq!(code(&core), [(NEW.to_string(), of_the_fn)]);
}

#[test]
fn a_file_that_does_not_parse_is_shown_whole() {
    let core = over_version_a();
    core.replaces(FIRST, A_PATH, LINE_36, "        self.time(\n");

    let whole = CodeChanged {
        file: file(A_PATH),
        node: None,
    };
    assert_eq!(by_the_first(&core).code, [whole]);
}

#[test]
fn what_the_person_wrote_is_not_an_agents() {
    let core = over_version_a();
    core.replaces(
        Author::Person,
        A_PATH,
        LINE_36,
        "        self.time.later()\n",
    );

    assert_eq!(by_the_first(&core).count, 0);
}
