//! Reading a mapping: the file's form, its conditions, its parent, and each fault with its line.

use sorcerer_ide_view::actions::action::{Action, End, Target};
use sorcerer_ide_view::frame::CursorShape;
use sorcerer_ide_view::keys::built_in::{built_in, default_mapping, editor_contexts};
use sorcerer_ide_view::keys::condition::Condition;
use sorcerer_ide_view::keys::key::Key;
use sorcerer_ide_view::keys::mapping::{Bound, Mapping, Step};
use sorcerer_ide_view::keys::read_mapping::{MappingFault, read_mapping};

fn no_parent(_: &str) -> Option<Mapping> {
    None
}

fn read(text: &str) -> Mapping {
    read_mapping(text, &no_parent).expect("the mapping reads")
}

fn fault_of(text: &str) -> MappingFault {
    read_mapping(text, &no_parent).expect_err("the mapping has a fault")
}

fn assert_fault(text: &str, line: usize, word: &str) {
    let fault = fault_of(text);
    assert_eq!(fault.line, line, "{fault:?}");
    assert!(fault.text.contains(word), "{fault:?} lacks `{word}`");
}

const WHOLE: &str = r#"name = "whole"
context.mode = ["normal", "visual"]

[[layer]]
when = "mode == normal"
cursor = "block"
keys."g g" = "move first_line"
keys."A" = ["move line_end", "collapse head"]
keys."f <character>" = "move to_character"
keys."x" = false
click = "place_cursor"
"#;

#[test]
fn a_mapping_reads_its_contexts_layers_and_bindings() {
    let mapping = read(WHOLE);

    assert_eq!(mapping.name(), "whole");
    assert_eq!(mapping.contexts()[0].name, "mode");
    assert_eq!(mapping.contexts()[0].values, ["normal", "visual"]);
    let layer = &mapping.layers()[0];
    let key = |spelling: &str| Step::Key(Key::of_spelling(spelling).unwrap());
    assert_eq!(layer.bindings[0].sequence, [key("g"), key("g")]);
    assert_eq!(
        layer.bindings[0].bound,
        Bound::Actions(vec![Action::Move(Target::FirstLine)])
    );
    assert_eq!(layer.bindings[1].sequence, [key("A")]);
    assert_eq!(
        layer.bindings[1].bound,
        Bound::Actions(vec![
            Action::Move(Target::LineEnd),
            Action::Collapse(End::Head)
        ])
    );
    assert_eq!(layer.bindings[2].sequence, [key("f"), Step::AnyCharacter]);
    assert_eq!(layer.bindings[3].bound, Bound::Nothing);
    assert_eq!(layer.bindings[4].sequence, [Step::Click]);
    assert_eq!(layer.settings.cursor, Some(CursorShape::Block));
    assert_eq!(layer.settings.rests, None);
    assert_eq!(layer.settings.selection, None);
    assert_eq!(layer.settings.moves, None);
}

#[test]
fn the_bindings_of_a_layer_keep_the_order_of_the_file() {
    let mapping = read(
        "name = \"order\"\n[[layer]]\nkeys.\"z\" = \"quit\"\nclick = \"place_cursor\"\nkeys.\"a\" = \"quit\"\n",
    );

    let sequences: Vec<_> = mapping.layers()[0]
        .bindings
        .iter()
        .map(|binding| binding.sequence.clone())
        .collect();
    let key = |spelling: &str| Step::Key(Key::of_spelling(spelling).unwrap());
    assert_eq!(
        sequences,
        [vec![key("z")], vec![Step::Click], vec![key("a")]]
    );
}

#[test]
fn the_nested_tables_may_be_written_as_tables() {
    let mapping = read(
        "name = \"tables\"\n[context]\nmode = [\"a\", \"b\"]\n[names]\nq = \"quit\"\n[[layer]]\n[layer.keys]\n\"g g\" = \"quit\"\n",
    );

    assert_eq!(mapping.contexts()[0].values, ["a", "b"]);
    assert_eq!(mapping.short_name("q"), Some("quit"));
    assert_eq!(mapping.layers()[0].bindings.len(), 1);
}

fn holds(condition: &str, mode: &str, prompt: &str) -> bool {
    Condition::of_text(condition)
        .unwrap()
        .holds(&|name| match name {
            "mode" => Some(mode),
            "prompt" => Some(prompt),
            _ => None,
        })
}

#[test]
fn a_condition_is_tests_joined_by_and() {
    let both = "mode == visual and prompt == closed";

    assert!(holds(both, "visual", "closed"));
    assert!(!holds(both, "visual", "open"));
    assert!(holds("mode != normal", "visual", "closed"));
    assert!(!holds("mode != normal", "normal", "closed"));
}

#[test]
fn a_condition_that_is_not_one_is_refused() {
    assert!(Condition::of_text("mode = normal").is_err());
    assert!(Condition::of_text("mode == normal or prompt == open").is_err());
    assert!(Condition::of_text("").is_err());
}

#[test]
fn a_mapping_with_a_parent_has_the_parents_layers_first() {
    let parent = default_mapping();
    let child = read_mapping(
        "name = \"mine\"\nparent = \"vim\"\nnames.q = \"quit\"\n[[layer]]\nkeys.\"q\" = \"quit\"\n",
        &|name| built_in(name),
    )
    .unwrap();

    let layers = child.layers();
    assert_eq!(layers.len(), parent.layers().len() + 1);
    assert_eq!(&layers[..parent.layers().len()], parent.layers());
    assert_eq!(layers.last().unwrap().bindings.len(), 1);
    assert_eq!(child.contexts(), parent.contexts());
    assert_eq!(child.short_name("q"), Some("quit"));
}

#[test]
fn a_child_may_declare_a_context_of_its_own() {
    let child = read_mapping(
        "name = \"mine\"\nparent = \"vim\"\ncontext.pane = [\"left\", \"right\"]\n[[layer]]\nwhen = \"pane == left\"\n",
        &|name| built_in(name),
    )
    .unwrap();

    assert_eq!(child.contexts().last().unwrap().name, "pane");
}

fn child_text(rest: &str) -> String {
    format!("name = \"mine\"\nparent = \"vim\"\n{rest}")
}

#[test]
fn a_child_may_not_declare_a_context_its_parent_has() {
    let fault = read_mapping(&child_text("context.mode = [\"a\"]\n"), &|n| built_in(n))
        .expect_err("a fault");

    assert_eq!(fault.line, 3);
    assert!(fault.text.contains("mode"), "{fault:?}");
}

#[test]
fn each_fault_names_its_line() {
    assert_fault("name = \"x\"\nthis is not toml\n", 2, "");
    assert_fault(
        "name = \"x\"\n[[layer]]\nkeys.\"a\" = \"moov left\"\n",
        3,
        "no action named moov",
    );
    assert_fault(
        "name = \"x\"\n[[layer]]\n\nkeys.\"f\" = \"move to_character\"\n",
        4,
        "character",
    );
    assert_fault(
        "name = \"x\"\n[[layer]]\nkeys.\"f <character>\" = \"move left\"\n",
        3,
        "character",
    );
    assert_fault(
        "name = \"x\"\n[[layer]]\nwhen = \"mood == normal\"\n",
        3,
        "mood",
    );
    assert_fault(
        "name = \"x\"\ncontext.mode = [\"a\"]\n[[layer]]\nwhen = \"mode == b\"\n",
        4,
        "b",
    );
    assert_fault(
        "name = \"x\"\n[[layer]]\nkeys.\"escpe\" = \"quit\"\n",
        3,
        "escpe",
    );
    assert_fault(
        "name = \"x\"\n[[layer]]\nkeys.\"a\" = \"set waiting operator\"\n",
        3,
        "waiting",
    );
    assert_fault("name = \"x\"\nparent = \"emacs\"\n", 2, "emacs");
    assert_fault("context.mode = [\"a\"]\n", 1, "name");
    assert_fault("name = \"x\"\n[[layer]]\ncursor = \"blob\"\n", 3, "blob");
    assert_fault("name = \"x\"\n[[layer]]\nkys.\"a\" = \"quit\"\n", 3, "kys");
}

#[test]
fn more_faults_with_their_lines() {
    assert_fault("name = \"x\"\ncontext.waiting = [\"a\"]\n", 2, "waiting");
    assert_fault(
        "name = \"x\"\nnames.f = \"move to_character\"\n",
        2,
        "character",
    );
    assert_fault(
        "name = \"x\"\ncontext.mode = [\"a\"]\n[[layer]]\nkeys.\"a\" = \"set mode b\"\n",
        4,
        "b",
    );
    assert_fault(
        "name = \"x\"\n[[layer]]\nkeys.\"a\" = [\"quit\", \"moov\"]\n",
        3,
        "moov",
    );
    assert_fault(
        "name = \"x\"\n[[layer]]\nkeys.\"ctrl-D\" = \"quit\"\n",
        3,
        "ctrl-shift-d",
    );
    assert_fault(
        "name = \"x\"\n[[layer]]\nkeys.\"<character> a\" = \"quit\"\n",
        3,
        "character",
    );
}

#[test]
fn the_built_in_mapping_reads_clean() {
    let mapping = built_in("vim").expect("the built-in mapping");

    assert_eq!(mapping.name(), "vim");
    assert!(built_in("emacs").is_none());
}

#[test]
fn the_editor_has_three_contexts_of_its_own() {
    let contexts = editor_contexts();

    let words: Vec<_> = contexts
        .iter()
        .map(|context| (context.name.as_str(), context.values.join(" ")))
        .collect();
    assert_eq!(
        words,
        [
            ("waiting", "nothing operator".to_string()),
            ("count", "none begun".to_string()),
            ("prompt", "closed open".to_string()),
        ]
    );
}
