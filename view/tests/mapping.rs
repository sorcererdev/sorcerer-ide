//! Reading a mapping: the file's form, its conditions, its parent, and each fault with its line.

use sorcerer_ide_view::actions::action::{Action, End, Target};
use sorcerer_ide_view::context::Context;
use sorcerer_ide_view::frame::CursorShape;
use sorcerer_ide_view::keys::built_in::{built_in, default_mapping, editor_contexts};
use sorcerer_ide_view::keys::condition::Condition;
use sorcerer_ide_view::keys::key::Key;
use sorcerer_ide_view::keys::lookup::active_layers;
use sorcerer_ide_view::keys::mapping::{Binding, Bound, Layer, Mapping, Step};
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
    assert_eq!(layer.settings.typed, None);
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
    assert_fault("name = \"x\"\nthis is not toml\n", 2, "expected");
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
        "name = \"x\"\n[[layer]]\nkeys.\"a\" = \"set waiting copy\"\n",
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
fn a_fault_of_the_wrong_type_names_its_line() {
    assert_fault("name = 1\n", 1, "text");
    assert_fault("name = \"x\"\nlayer = { a = 1 }\n", 2, "layer");
    assert_fault("name = \"x\"\n[[layer]]\nkeys = \"x\"\n", 3, "table");
    assert_fault("name = \"x\"\n[[layer]]\nclick = true\n", 3, "binding");
    assert_fault("name = \"x\"\n[[layer]]\nkeys.\"a\" = []\n", 3, "binding");
    assert_fault("name = \"x\"\ncontext.mode = \"a\"\n", 2, "list");
    assert_fault("name = \"x\"\nbogus = 1\n", 2, "bogus");
}

#[test]
fn a_binding_may_have_a_name() {
    let save = vec![Action::of_text("save").unwrap()];
    let copy = vec![
        Action::of_text("copy").unwrap(),
        Action::of_text("cancel").unwrap(),
    ];
    for (binding, bound, name) in [
        ("\"save\"", Bound::Actions(save.clone()), None),
        ("[\"copy\", \"cancel\"]", Bound::Actions(copy.clone()), None),
        ("false", Bound::Nothing, None),
        ("{ do = \"save\" }", Bound::Actions(save.clone()), None),
        (
            "{ do = \"save\", name = \"save it\" }",
            Bound::Actions(save),
            Some("save it"),
        ),
        (
            "{ do = [\"copy\", \"cancel\"], name = \"x\" }",
            Bound::Actions(copy),
            Some("x"),
        ),
    ] {
        for key in ["keys.\"a\"", "click"] {
            let mapping = read(&format!("name = \"x\"\n[[layer]]\n{key} = {binding}\n"));
            let found = &mapping.layers()[0].bindings[0];
            assert_eq!(found.bound, bound, "{key} = {binding}");
            assert_eq!(found.name.as_deref(), name, "{key} = {binding}");
        }
    }
}

#[test]
fn a_fault_in_a_named_binding_names_its_line() {
    for (binding, word) in [
        ("{ name = \"x\" }", "`do`"),
        ("{ do = \"save\", name = \"\" }", "empty"),
        ("{ do = \"save\", name = \"  \" }", "empty"),
        ("{ do = \"save\", name = \"a\\nb\" }", "one line"),
        ("{ do = \"save\", title = \"x\" }", "title"),
        ("{ do = false, name = \"x\" }", "false"),
        ("{ do = \"moov\" }", "no action named moov"),
    ] {
        let text = format!("name = \"x\"\n[[layer]]\nkeys.\"a\" = {binding}\n");
        assert_fault(&text, 3, word);
    }
}

#[test]
fn a_typed_setting_that_is_none_names_the_two_there_are() {
    let text = "name = \"x\"\n[[layer]]\ntyped = \"somewhere\"\n";

    for word in ["somewhere", "nowhere", "into_the_text"] {
        assert_fault(text, 3, word);
    }
}

#[test]
fn a_name_or_value_that_could_never_be_tested_is_refused() {
    assert_fault("name = \"\"\n", 1, "name");
    assert_fault("name = \"x\"\ncontext.pane = []\n", 2, "no values");
    assert_fault("name = \"x\"\ncontext.pane = [\"a\", \"a\"]\n", 2, "twice");
    assert_fault("name = \"x\"\ncontext.pane = [\"\"]\n", 2, "one word");
    assert_fault("name = \"x\"\ncontext.pane = [\"a b\"]\n", 2, "one word");
    assert_fault("name = \"x\"\ncontext.pane = [\"and\"]\n", 2, "and");
    assert_fault(
        "name = \"x\"\ncontext.\"my pane\" = [\"a\"]\n",
        2,
        "one word",
    );
    assert_fault("name = \"x\"\ncontext.and = [\"a\"]\n", 2, "and");
}

#[test]
fn two_spellings_of_one_sequence_are_a_fault_naming_the_first() {
    let fault =
        fault_of("name = \"x\"\n[[layer]]\nkeys.\"g g\" = \"quit\"\nkeys.\"g  g\" = \"quit\"\n");

    assert_eq!(fault.line, 4);
    assert!(fault.text.contains("line 3"), "{fault:?}");
}

#[test]
fn a_short_name_with_an_unknown_action_is_a_fault() {
    assert_fault("name = \"x\"\nnames.q = \"moov\"\n", 2, "moov");
}

fn parent_text() -> &'static str {
    "name = \"base\"\ncontext.pane = [\"left\", \"right\"]\nnames.q = \"quit\"\n[[layer]]\nkeys.\"a\" = \"quit\"\n"
}

#[test]
fn a_grandchild_has_the_layers_of_both_its_parents_first() {
    let base = read(parent_text());
    let middle = read_mapping(
        "name = \"middle\"\nparent = \"base\"\n[[layer]]\nkeys.\"b\" = \"quit\"\n",
        &|_| Some(base.clone()),
    )
    .unwrap();
    let last = read_mapping(
        "name = \"last\"\nparent = \"middle\"\n[[layer]]\nkeys.\"c\" = \"quit\"\n",
        &|_| Some(middle.clone()),
    )
    .unwrap();

    assert_eq!(last.name(), "last");
    assert_eq!(last.layers().len(), 3);
    assert_eq!(&last.layers()[..2], middle.layers());
    assert_eq!(last.contexts(), base.contexts());
    assert_eq!(last.short_name("q"), Some("quit"));
}

#[test]
fn a_child_short_name_replaces_the_parents() {
    let base = read(parent_text());
    let child = read_mapping(
        "name = \"c\"\nparent = \"base\"\nnames.q = \"cancel\"\n",
        &|_| Some(base.clone()),
    )
    .unwrap();

    assert_eq!(child.short_name("q"), Some("cancel"));
    assert_eq!(base.short_name("q"), Some("quit"));
}

#[test]
fn a_child_without_a_name_has_its_parents() {
    let base = read(parent_text());
    let parent_named = |_: &str| Some(base.clone());

    let child = read_mapping("parent = \"base\"\nnames.w = \"cancel\"\n", &parent_named).unwrap();
    assert_eq!(child.name(), "base");
    assert_eq!(child.short_name("w"), Some("cancel"));

    let fault = read_mapping("parent = \"base\"\nname = \"\"\n", &parent_named).unwrap_err();
    assert_eq!(
        (fault.line, fault.text.as_str()),
        (2, "the `name` is empty")
    );
}

#[test]
fn the_built_in_mapping_reads_clean() {
    let mapping = built_in("vim").expect("the built-in mapping");

    assert_eq!(mapping.name(), "vim");
    assert!(built_in("emacs").is_none());
}

#[test]
fn the_keys_after_a_space_are_bound_where_characters_are_not_typed() {
    let mapping = built_in("vim").expect("the built-in mapping");
    let key = |spelling: &str| Step::Key(Key::of_spelling(spelling).unwrap());
    let is_bound = |keys: [&str; 2], action: &str, mode: &str, prompt: &str| {
        let sequence = keys.map(key);
        let bound = Bound::Actions(vec![Action::of_text(action).unwrap()]);
        let is_the_one = |binding: &Binding| binding.sequence == sequence && binding.bound == bound;
        let mut active = mapping.layers().iter().filter(|layer| {
            layer.when.holds(&|name| match name {
                "mode" => Some(mode),
                "prompt" => Some(prompt),
                _ => None,
            })
        });
        active.any(|layer| layer.bindings.iter().any(is_the_one))
    };

    for (keys, action) in [
        (["space", "a"], "find_definition"),
        (["space", "f"], "find_file"),
        (["space", "n"], "new_file"),
        (["space", "x"], "remove_from_document"),
        (["space", "X"], "remove_all_from_document"),
        (["space", "z"], "whole_file"),
        (["space", "w"], "save"),
        (["space", "?"], "show_keys"),
    ] {
        for mode in ["normal", "visual", "visual_line"] {
            assert!(is_bound(keys, action, mode, "closed"), "{action}, {mode}");
            assert!(!is_bound(keys, action, mode, "open"), "{action}, {mode}");
        }
        assert!(!is_bound(keys, action, "insert", "closed"), "{action}");
    }
}

#[test]
fn the_editor_has_eight_contexts_of_its_own() {
    let contexts = editor_contexts();

    let words: Vec<_> = contexts
        .iter()
        .map(|context| (context.name.as_str(), context.values.join(" ")))
        .collect();
    assert_eq!(
        words,
        [
            (
                "waiting",
                "nothing copy delete change shift_right shift_left".to_string()
            ),
            ("count", "none begun".to_string()),
            ("register", "none named".to_string()),
            ("prompt", "closed open question".to_string()),
            ("list", "closed open".to_string()),
            ("panel", "closed review tree history".to_string()),
            ("buffer", "code notes".to_string()),
            ("text", "to_change to_read closed".to_string()),
        ]
    );
}

/// The keys of the design, and no other than these: while the panel is open only its own layers are in force.
#[test]
fn each_panel_has_its_own_keys() {
    let of_the_review = [
        "row down",
        "row up",
        "open_row",
        "accept",
        "reject",
        "stop_task",
        "go_to_code",
        "read_again",
        "close_panel",
        "undo",
        "redo",
        "row half_window_down",
        "row half_window_up",
        "close_panel give_task",
        "close_panel ask_question",
        "close_panel find_definition",
        "close_panel find_file",
        "close_panel new_file set mode normal",
        "close_panel search_lines",
        "close_panel other_buffer",
        "both_panes",
        "to_the_notes",
        "close_panel find_text",
        "close_panel search",
        "close_panel ask_action",
        "cancel",
        "scroll_with_wheel",
        "answer_yes",
    ];
    assert_eq!(actions_in_the_panel("review"), of_the_review);

    let of_the_tree = [
        "place_cursor close_panel set mode normal",
        "row down",
        "row up",
        "go_in",
        "go_out",
        "open_row",
        "toggle_row",
        "take_row",
        "take_row close_panel",
        "row first",
        "row last",
        "row half_window_down",
        "row half_window_up",
        "read_again",
        "close_panel",
        "close_panel",
        "close_panel",
        "close_panel review",
        "close_panel other_buffer",
        "both_panes",
        "to_the_notes",
        "close_panel give_task",
        "close_panel ask_question",
        "close_panel find_definition",
        "close_panel find_file",
        "close_panel new_file set mode normal",
        "close_panel search_lines",
        "close_panel find_text",
        "close_panel search",
        "close_panel ask_action",
        "row_at_pointer toggle_row",
        "scroll_with_wheel",
    ];
    assert_eq!(actions_in_the_panel("tree"), of_the_tree);
    let of_the_history = [
        "row down",
        "row up",
        "open_row",
        "bring_back set mode normal collapse head",
        "row first",
        "row last",
        "read_again",
        "row half_window_down",
        "row half_window_up",
        "close_panel",
        "close_panel",
        "close_panel",
        "close_panel tree",
        "close_panel review",
        "close_panel other_buffer",
        "both_panes",
        "to_the_notes",
        "close_panel give_task",
        "close_panel ask_question",
        "close_panel find_definition",
        "close_panel find_file",
        "close_panel new_file set mode normal",
        "close_panel search_lines",
        "close_panel find_text",
        "close_panel search",
        "close_panel ask_action",
        "scroll_with_wheel",
    ];
    assert_eq!(actions_in_the_panel("history"), of_the_history);
}

/// What each key and the wheel do in the layers that name the panel `value`, the actions of a row behind each other.
/// None of these layers is in force while no panel is open.
fn actions_in_the_panel(value: &str) -> Vec<String> {
    let mapping = built_in("vim").unwrap();
    let context = Context::at_the_start(&mapping);
    let is_for_the_panel = |layer: &&Layer| {
        let mut tests = layer.when.tests().iter();
        tests.any(|test| test.context == "panel" && test.value == value)
    };
    let at_the_start = active_layers(&mapping, &context);
    assert!(!at_the_start.iter().any(is_for_the_panel));

    let texts = |binding: &Binding| match &binding.bound {
        Bound::Actions(actions) => actions
            .iter()
            .map(Action::text)
            .collect::<Vec<_>>()
            .join(" "),
        Bound::Nothing => String::new(),
    };
    let layers = mapping.layers().iter().filter(is_for_the_panel);
    layers
        .flat_map(|layer| &layer.bindings)
        .map(texts)
        .collect()
}
