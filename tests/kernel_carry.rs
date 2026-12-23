//! The kernel's carry: which node of the new tree each node of the old tree is, and how that was
//! decided. Each test is a worked example of the kernel design, section 5.5.

mod support;

use std::collections::BTreeSet;
use std::ops::{Range, RangeInclusive};

use sorcerer_ide::kernel::carry::{CarryError, Map, Pair, carry};
use sorcerer_ide::kernel::diff::{diff, diff_within};
use sorcerer_ide::kernel::edit::{Change, Edit};
use sorcerer_ide::kernel::kept::{Applied, Coverage, Evidence, Kept};
use sorcerer_ide::kernel::text::Text;
use sorcerer_ide::kernel::tree::{Parse, Tree};
use support::{MONEY_TEST, NEGATIVE_TEST, NEW_TEST, brackets, typescript};

use Evidence::{Exact, Guessed, Moved};

fn pair(old: u32, new: u32, evidence: Evidence) -> Pair {
    Pair { old, new, evidence }
}

fn exact(range: Range<usize>, text: &str) -> Edit {
    Edit::Exact {
        range,
        text: text.to_string(),
    }
}

/// A moved edit that brings back `bytes` of the example file.
fn moved_from_a(at: usize, bytes: Range<usize>) -> Edit {
    let a = Text::new(MONEY_TEST);
    Edit::Moved {
        at,
        text: a.slice(bytes.clone()).unwrap(),
        from: a.version(),
        bytes,
    }
}

fn apply(text: &Text, edits: Vec<Edit>) -> Applied {
    Kept::of_change(text, &Change { edits }).unwrap()
}

/// Each range as (start, end), which reads better in an assertion than a list of ranges.
fn starts_and_ends(ranges: &[Range<usize>]) -> Vec<(usize, usize)> {
    ranges
        .iter()
        .map(|range| (range.start, range.end))
        .collect()
}

fn tree_of(text: &Text) -> Tree {
    typescript(&text.to_string())
}

/// The map from the example file's tree to the tree of what the change gave.
fn carried_from_a(applied: &Applied) -> Map {
    let a = typescript(MONEY_TEST);
    carry(&a, &tree_of(&applied.text), &applied.kept).unwrap()
}

fn positions(range: RangeInclusive<u32>) -> Vec<u32> {
    range.collect()
}

/// The position of the node of `kind` over exactly `range`.
fn position_of(tree: &Tree, kind: &str, range: Range<usize>) -> u32 {
    (0..tree.nodes().len() as u32)
        .find(|&position| {
            tree.kind(position) == kind && tree.nodes()[position as usize].range == range
        })
        .expect("a node of that kind over that range")
}

/// The example file with the line `expect(roundMoney(4.2)).toBe(4.2);` of the second test moved
/// into the first test, just before its closing `});`.
fn the_line_moved_by_hand() -> (Applied, Applied) {
    let a = Text::new(MONEY_TEST);
    let line = a.slice(184..223).unwrap();
    let deleted = apply(&a, vec![exact(184..223, "")]);
    let typed = apply(&deleted.text, vec![exact(143..143, &line)]);
    (deleted, typed)
}

#[test]
fn inserting_a_test() {
    let b = apply(&Text::new(MONEY_TEST), vec![exact(150..150, NEW_TEST)]);

    let map = carried_from_a(&b);

    assert_eq!(map.coverage(), Coverage::Whole);
    for position in 40..=61 {
        assert_eq!(
            map.new_of(position),
            Some(pair(position, position + 22, Exact))
        );
    }
    for position in [1, 9, 10, 12, 15, 17] {
        assert_eq!(map.new_of(position), Some(pair(position, position, Exact)));
    }
    assert_eq!(map.created(), positions(40..=61));
    assert_eq!(map.gone(), Vec::<u32>::new());
    assert!(map.pairs().iter().all(|pair| pair.evidence == Exact));
}

#[test]
fn typing_one_character() {
    let typed = apply(&Text::new(MONEY_TEST), vec![exact(209..209, "5")]);

    let map = carried_from_a(&typed);

    assert_eq!(tree_of(&typed.text).nodes()[58].range, 206..210);
    let every_node_in_place: Vec<Pair> = (0..62)
        .map(|position| pair(position, position, Exact))
        .collect();
    assert_eq!(map.pairs(), every_node_in_place);
    assert_eq!(map.gone(), Vec::<u32>::new());
    assert_eq!(map.created(), Vec::<u32>::new());
}

#[test]
fn a_change_from_outside() {
    let a = Text::new(MONEY_TEST);
    let mut teammates = MONEY_TEST.to_string();
    teammates.insert_str(150, NEGATIVE_TEST);
    teammates.insert_str(59, ": cents");
    let pulled = Kept::of_change(&a, &diff(&a, &Text::new(&teammates))).unwrap();

    let map = carried_from_a(&pulled);

    assert_eq!(map.new_of(41), Some(pair(41, 65, Guessed)));
    assert_eq!(tree_of(&pulled.text).nodes()[65].range, 250..325);
    assert_eq!(map.new_of(13), Some(pair(13, 13, Guessed)));
    assert_eq!(map.created(), positions(40..=63));
    assert_eq!(map.gone(), Vec::<u32>::new());
    assert!(map.pairs().iter().all(|pair| pair.evidence == Guessed));
}

#[test]
fn a_tool_replaces_one_node() {
    let a = Text::new(MONEY_TEST);
    let replacement = a.slice(152..227).unwrap().replace("4.2", "4.25");
    let replaced = Kept::of_change(&a, &diff_within(&a, 152..227, &replacement).unwrap()).unwrap();

    let map = carried_from_a(&replaced);

    let guessed_inside_the_test = |position| if position >= 41 { Guessed } else { Exact };
    let every_node_in_place: Vec<Pair> = (0..62)
        .map(|position| pair(position, position, guessed_inside_the_test(position)))
        .collect();
    assert_eq!(map.pairs(), every_node_in_place);
    assert_eq!(map.gone(), Vec::<u32>::new());
    assert_eq!(map.created(), Vec::<u32>::new());
}

#[test]
fn moving_a_test() {
    let moved_down = apply(
        &Text::new(MONEY_TEST),
        vec![
            exact(70..150, ""),
            exact(149..149, "\n"),
            moved_from_a(150, 70..149),
        ],
    );

    let map = carried_from_a(&moved_down);

    for position in 18..=39 {
        assert_eq!(
            map.new_of(position),
            Some(pair(position, position + 22, Moved))
        );
    }
    for position in 40..=61 {
        assert_eq!(
            map.new_of(position),
            Some(pair(position, position - 22, Exact))
        );
    }
    assert_eq!(map.new_of(10), Some(pair(10, 10, Exact)));
}

#[test]
fn undo_straight_away() {
    let a = Text::new(MONEY_TEST);
    let delete = Change {
        edits: vec![exact(70..150, "")],
    };
    let deleted = Kept::of_change(&a, &delete).unwrap();
    let undone = Kept::of_change(&deleted.text, &delete.reverse(&a).unwrap()).unwrap();
    let (a_tree, b_tree, final_tree) = (tree_of(&a), tree_of(&deleted.text), tree_of(&undone.text));

    let there = carry(&a_tree, &b_tree, &deleted.kept).unwrap();
    let back = carry(&b_tree, &final_tree, &undone.kept).unwrap();

    assert_eq!(final_tree.version(), a_tree.version());
    assert_eq!(final_tree.find(&a_tree.id(19)), Some(19));
    assert_eq!(there.new_of(41).map(|pair| pair.new), Some(19));
    assert_eq!(back.new_of(19).map(|pair| pair.new), Some(41));
}

#[test]
fn undo_after_someone_elses_edit() {
    let a = Text::new(MONEY_TEST);
    let b = apply(&a, vec![exact(70..150, "")]);
    let b2 = apply(&b.text, vec![exact(59..59, ": cents")]);
    let c = apply(&b2.text, vec![moved_from_a(77, 70..150)]);
    let c_tree = tree_of(&c.text);

    let by_the_change = carry(&tree_of(&b2.text), &c_tree, &c.kept).unwrap();
    let brought_back = carry(&typescript(MONEY_TEST), &c_tree, &c.brought_back[0]).unwrap();

    let created = by_the_change.created();
    assert!((18..=39).all(|position| created.contains(&position)));
    assert_eq!(by_the_change.new_of(19).map(|pair| pair.new), Some(41));
    assert_eq!(brought_back.coverage(), Coverage::Partial);
    let first_test_moved: Vec<Pair> = (18..=39)
        .map(|position| pair(position, position, Moved))
        .collect();
    assert_eq!(brought_back.pairs(), first_test_moved);
    assert_eq!(brought_back.gone(), Vec::<u32>::new());
    assert_eq!(brought_back.created(), Vec::<u32>::new());
    assert!(
        brought_back
            .pairs()
            .iter()
            .all(|pair| by_the_change.old_of(pair.new).is_none())
    );
}

#[test]
fn equal_text_typed_by_hand() {
    let (deleted, typed) = the_line_moved_by_hand();
    let joined = deleted.kept.then(&typed.kept).unwrap();
    let final_tree = tree_of(&typed.text);

    let map = carry(&typescript(MONEY_TEST), &final_tree, &joined).unwrap();

    let typed_statement = position_of(&final_tree, "expression_statement", 147..181);
    assert!(map.gone().contains(&49));
    assert!(map.created().contains(&typed_statement));
}

#[test]
fn equal_text_from_outside_is_a_guess() {
    let (_, typed) = the_line_moved_by_hand();
    let a = Text::new(MONEY_TEST);
    let pulled = Kept::of_change(&a, &diff(&a, &typed.text)).unwrap();

    let map = carried_from_a(&pulled);

    let statement = position_of(&tree_of(&pulled.text), "expression_statement", 147..181);
    assert_eq!(map.new_of(49), Some(pair(49, statement, Guessed)));
}

#[test]
fn splitting_a_test_loses_it() {
    let a = Text::new(MONEY_TEST);
    let two = "it(\"keeps whole cents\", () => {\n    expect(roundMoney(4)).toBe(4);\n  });\n\n  it(\"keeps fractions of a cent\", () => {\n    expect(roundMoney(4.2)).toBe(4.2);\n  })";
    let split = Kept::of_change(&a, &diff_within(&a, 152..227, two).unwrap()).unwrap();

    let map = carried_from_a(&split);

    assert!(map.gone().contains(&40));
    assert!(map.gone().contains(&41));
}

#[test]
fn maps_do_not_always_compose() {
    let one = Text::new("const total = roundMoney(sum);\n");
    let wrapped = apply(&one, vec![exact(14..14, "format("), exact(36..36, ")")]);
    let unwrapped = apply(&wrapped.text, vec![exact(21..32, ""), exact(25..26, "")]);
    assert_eq!(unwrapped.text.to_string(), "const total = format(sum);\n");
    let trees = [
        tree_of(&one),
        tree_of(&wrapped.text),
        tree_of(&unwrapped.text),
    ];

    let first_step = carry(&trees[0], &trees[1], &wrapped.kept).unwrap();
    let second_step = carry(&trees[1], &trees[2], &unwrapped.kept).unwrap();
    let joined = wrapped.kept.then(&unwrapped.kept).unwrap();
    let in_one_step = carry(&trees[0], &trees[2], &joined).unwrap();

    assert_eq!(first_step.new_of(5).map(|pair| pair.new), Some(8));
    assert!(second_step.gone().contains(&8));
    assert_eq!(in_one_step.new_of(5).map(|pair| pair.new), Some(5));
}

#[test]
fn nested_nodes_of_one_range_pair_outermost_first() {
    let old_text = Text::new("x(y)");
    let old_spans = [("a", 1..4), ("b", 1..4), ("a", 1..4), ("name", 2..3)];
    let old = Tree::build(&old_text, &old_spans, Parse::Clean).unwrap();
    let inserted = apply(&old_text, vec![exact(0..0, "z")]);
    let new_spans = [
        ("a", 2..5),
        ("b", 2..5),
        ("a", 2..5),
        ("a", 2..5),
        ("name", 3..4),
    ];
    let new = Tree::build(&inserted.text, &new_spans, Parse::Clean).unwrap();

    let map = carry(&old, &new, &inserted.kept).unwrap();

    assert_eq!(map.new_of(1), Some(pair(1, 1, Exact)));
    assert_eq!(map.new_of(2), Some(pair(2, 2, Exact)));
    assert_eq!(map.new_of(3), Some(pair(3, 3, Exact)));
    assert_eq!(map.new_of(4), Some(pair(4, 5, Exact)));
    assert_eq!(map.created(), [4]);
}

#[test]
fn an_insert_at_a_nodes_edge_leaves_it_untouched() {
    let old_text = Text::new("(f (x))");
    let inserted = apply(&old_text, vec![exact(3..3, "y"), exact(7..7, "y")]);
    assert_eq!(inserted.text.to_string(), "(f y(x)y)");

    let map = carry(&brackets("(f (x))"), &brackets("(f y(x)y)"), &inserted.kept).unwrap();

    assert_eq!(map.new_of(2), Some(pair(2, 2, Exact)));
    assert_eq!(map.pairs().len(), 3);
}

#[test]
fn a_node_that_grows_is_touched() {
    let inserted = apply(&Text::new("(f (x))"), vec![exact(5..5, " y")]);

    let map = carry(&brackets("(f (x))"), &brackets("(f (x y))"), &inserted.kept).unwrap();

    assert_eq!(map.new_of(2), Some(pair(2, 2, Exact)));
    assert_eq!(map.new_of(1), Some(pair(1, 1, Exact)));
}

#[test]
fn two_equal_neighbours_from_outside() {
    let old_text = Text::new("(f (x) (x))");
    let pulled = Kept::of_change(&old_text, &diff(&old_text, &Text::new("(f (x))"))).unwrap();

    let map = carry(&brackets("(f (x) (x))"), &brackets("(f (x))"), &pulled.kept).unwrap();

    assert_eq!(map.new_of(1), Some(pair(1, 1, Guessed)));
    let partner = map
        .old_of(2)
        .expect("one of the two pairs with the one left");
    assert!(partner.old == 2 || partner.old == 3);
    assert_eq!(partner.evidence, Guessed);
    assert_eq!(map.gone(), [5 - partner.old]);
    let news: BTreeSet<u32> = map.pairs().iter().map(|pair| pair.new).collect();
    assert_eq!(news.len(), map.pairs().len());
}

#[test]
fn a_broken_tree_is_refused() {
    let a = Text::new(MONEY_TEST);
    let typing = apply(&a, vec![exact(150..150, &NEW_TEST[..33])]);
    let (a_tree, broken) = (tree_of(&a), tree_of(&typing.text));
    let back = apply(&typing.text, vec![exact(150..183, "")]);

    assert_eq!(broken.parse(), Parse::Broken);
    assert_eq!(
        carry(&a_tree, &broken, &typing.kept),
        Err(CarryError::NotClean)
    );
    assert_eq!(
        carry(&broken, &a_tree, &back.kept),
        Err(CarryError::NotClean)
    );
}

#[test]
fn kept_bytes_of_other_versions_are_refused() {
    let b = apply(&Text::new(MONEY_TEST), vec![exact(150..150, NEW_TEST)]);
    let (a_tree, b_tree) = (typescript(MONEY_TEST), tree_of(&b.text));

    assert_eq!(
        carry(&a_tree, &a_tree, &b.kept),
        Err(CarryError::KeptBytesOfOtherVersions)
    );
    assert_eq!(
        carry(&b_tree, &b_tree, &b.kept),
        Err(CarryError::KeptBytesOfOtherVersions)
    );
    assert_eq!(
        carry(&b_tree, &a_tree, &b.kept),
        Err(CarryError::KeptBytesOfOtherVersions)
    );
}

#[test]
fn two_empty_files() {
    let nothing = apply(&Text::new(""), vec![]);

    let map = carry(&brackets(""), &brackets(""), &nothing.kept).unwrap();

    assert_eq!(map.pairs(), [pair(0, 0, Exact)]);
    assert_eq!(map.gone(), Vec::<u32>::new());
    assert_eq!(map.created(), Vec::<u32>::new());
}

#[test]
fn while_the_file_is_broken_the_test_is_at_185_to_260() {
    let typing = apply(
        &Text::new(MONEY_TEST),
        vec![exact(150..150, &NEW_TEST[..33])],
    );

    assert_eq!(tree_of(&typing.text).parse(), Parse::Broken);
    assert_eq!(typing.kept.move_range(152..227), Some(185..260));
}

/// A node that reaches past its diffed range only with bytes that were deleted has no kept byte
/// that was seen to stay, so it is guessed, whether carried in two steps or in one.
#[test]
fn a_node_whose_kept_bytes_are_all_guessed_is_guessed() {
    let a = Text::new("aaaaabbbbbccccc");
    let deleted = apply(&a, vec![exact(8..15, "")]);
    let pulled =
        Kept::of_change(&deleted.text, &diff(&deleted.text, &Text::new("zaaaaabbb"))).unwrap();
    let in_one_change = apply(
        &a,
        vec![
            exact(8..15, ""),
            Edit::Guessed {
                range: 0..0,
                text: "z".to_string(),
                diffed: 0..8,
            },
        ],
    );
    let node = |text: &Text, range: Range<usize>| {
        Tree::build(text, &[("n", range)], Parse::Clean).unwrap()
    };
    let trees = [
        node(&a, 3..12),
        node(&deleted.text, 3..8),
        node(&pulled.text, 4..9),
    ];

    let second_step = carry(&trees[1], &trees[2], &pulled.kept).unwrap();
    let joined = deleted.kept.then(&pulled.kept).unwrap();
    let in_one_step = carry(&trees[0], &trees[2], &joined).unwrap();
    let one_change = carry(&trees[0], &trees[2], &in_one_change.kept).unwrap();

    assert_eq!(in_one_change.text, pulled.text);
    let all_guessed = [pair(0, 0, Guessed), pair(1, 1, Guessed)];
    assert_eq!(second_step.pairs(), all_guessed);
    assert_eq!(in_one_step.pairs(), all_guessed);
    assert_eq!(one_change.pairs(), all_guessed);
}

/// Bytes a moved edit brought back from an earlier version are the partial map's to pair. Step 3
/// of the whole map leaves the nodes inside them alone, even when a diff joined before the paste
/// would let it pair them by equal text.
#[test]
fn equal_text_does_not_pair_bytes_brought_from_another_version() {
    let a = Text::new("(a x)(b y)(b y)");
    let b = apply(&a, vec![exact(10..15, "")]);
    let pulled = Kept::of_change(&b.text, &diff(&b.text, &Text::new("(a x)"))).unwrap();
    let undo = Edit::Moved {
        at: 5,
        text: "(b y)".to_string(),
        from: a.version(),
        bytes: 10..15,
    };
    let c = apply(&pulled.text, vec![undo]);
    let joined = pulled.kept.then(&c.kept).unwrap();
    let (b_tree, c_tree) = (brackets("(a x)(b y)"), brackets("(a x)(b y)"));

    let whole = carry(&b_tree, &c_tree, &joined).unwrap();
    let partial = carry(&brackets("(a x)(b y)(b y)"), &c_tree, &c.brought_back[0]).unwrap();

    assert_eq!(c.text.to_string(), "(a x)(b y)");
    assert_eq!(starts_and_ends(joined.brought()), [(5, 10)]);
    assert_eq!(partial.pairs(), [pair(3, 2, Moved)]);
    assert_eq!(whole.old_of(2), None);
    assert_eq!(whole.gone(), [2]);
    assert_eq!(whole.created(), [2]);
}

/// Spec section 5.5: putting back an old version of a node that still exists is a replace of its
/// text, and the node keeps its identity as a touched node.
#[test]
fn putting_back_an_old_version_of_a_node_that_still_exists() {
    let a = Text::new(MONEY_TEST);
    let version_a = a.slice(152..227).unwrap();
    let expects_4_25 = version_a.replace("4.2", "4.25");
    let changed = Kept::of_change(&a, &diff_within(&a, 152..227, &expects_4_25).unwrap()).unwrap();
    let restore = diff_within(&changed.text, 152..229, &version_a).unwrap();
    let restored = Kept::of_change(&changed.text, &restore).unwrap();

    let map = carry(
        &tree_of(&changed.text),
        &tree_of(&restored.text),
        &restored.kept,
    )
    .unwrap();

    assert_eq!(restored.text, a);
    assert_eq!(map.new_of(41), Some(pair(41, 41, Guessed)));
}
