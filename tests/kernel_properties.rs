//! The kernel's promises, tried on random inputs. Each property states one promise of the kernel
//! design (sections 5.2 and 5.5) and checks it on random bracket trees, random changes to them,
//! and random strings with multi-byte characters and CRLF line ends.
//!
//! The cases are the same on every run: the random numbers come from the fixed seed `SEED`, and a
//! failing case is not saved to a file. Each property runs proptest's default of 256 cases. To run
//! more by hand, set `PROPTEST_CASES`, for example
//! `PROPTEST_CASES=20000 cargo test --release --test kernel_properties`; to try other cases,
//! change `SEED`. A failure found that way becomes a named test in the file of the task it
//! belongs to.

mod support;

use std::cmp::min;
use std::collections::BTreeSet;
use std::ops::Range;

use proptest::prelude::*;
use proptest::sample::{Index, select};
use proptest::test_runner::{Config, RngSeed};
use sorcerer_ide::kernel::carry::{Map, carry};
use sorcerer_ide::kernel::diff::{diff, diff_within};
use sorcerer_ide::kernel::edit::{Change, Edit};
use sorcerer_ide::kernel::kept::{Applied, Coverage, Kept, Place, Run};
use sorcerer_ide::kernel::text::Text;
use sorcerer_ide::kernel::tree::Tree;
use support::brackets;

/// The seed every property's random numbers come from.
const SEED: u64 = 20_261_223;

/// The kinds of a group. Three, so that groups of one kind are common.
const KINDS: [&str; 3] = ["a", "b", "c"];

/// The words between groups. Few and short, so that equal nodes are common.
const WORDS: [&str; 3] = ["x", "y", "xy"];

/// The pieces arbitrary strings are made of: plain letters, a space, every kind of line end, and
/// characters of two, three and four bytes.
const PIECES: [&str; 9] = ["a", "b", " ", "\n", "\r\n", "\r", "é", "€", "😀"];

fn config() -> Config {
    Config {
        rng_seed: RngSeed::Fixed(SEED),
        failure_persistence: None,
        ..Config::default()
    }
}

proptest! {
    #![proptest_config(config())]

    /// Section 5.2: the reverse takes the new text back to the old one byte for byte, so the old
    /// version and every id made in it are found again.
    #[test]
    fn a_change_then_its_reverse_gives_the_old_version(
        old in bracket_text(),
        recipe in recipe(),
    ) {
        let old = Text::new(&old);
        let change = change_of(&old, &recipe);
        let new = applied(&old, &change).text;
        let back = applied(&new, &change.reverse(&old).expect("a reverse")).text;

        prop_assert_eq!(back.to_string(), old.to_string());
        prop_assert_eq!(back.version(), old.version());
        let (old_tree, back_tree) = (tree_of(&old), tree_of(&back));
        for position in 0..old_tree.nodes().len() as u32 {
            prop_assert_eq!(back_tree.find(&old_tree.id(position)), Some(position));
        }
    }

    /// Section 5.2: kept bytes are one-to-one, whether a change was typed, moved or diffed.
    #[test]
    fn kept_bytes_land_at_most_once(old in bracket_text(), recipe in recipe()) {
        let old = Text::new(&old);
        let kept = applied(&old, &change_of(&old, &recipe)).kept;

        prop_assert!(kept_is_one_to_one(&kept), "runs {:?}", kept.runs());
    }

    /// Section 5.5: the map is one-to-one and never pairs nodes of different kinds, for the change
    /// as it was made and for `diff` of the same two texts.
    #[test]
    fn a_map_is_one_to_one_and_never_crosses_kinds(old in bracket_text(), recipe in recipe()) {
        let old = Text::new(&old);
        let made = applied(&old, &change_of(&old, &recipe));
        let diffed = applied(&old, &diff(&old, &made.text));
        let (old_tree, new_tree) = (tree_of(&old), tree_of(&made.text));

        for kept in [&made.kept, &diffed.kept] {
            let map = carry(&old_tree, &new_tree, kept).expect("a map");
            check_map(&old_tree, &new_tree, &map)?;
            check_whole_map_accounts_for_every_node(&old_tree, &new_tree, &map)?;
        }
    }

    /// Section 5.2: joining kept bytes gives what following each byte through both gives.
    #[test]
    fn joined_kept_bytes_agree_with_applying_one_after_another(
        first_text in bracket_text(),
        first in recipe(),
        second in recipe(),
    ) {
        let first_text = Text::new(&first_text);
        let one = applied(&first_text, &change_of(&first_text, &first));
        let two = applied(&one.text, &change_of(&one.text, &second));

        let joined = one.kept.then(&two.kept).expect("kept bytes that follow on");

        let by_each_byte = runs_by_following_each_byte(&one.kept, &two.kept, first_text.len());
        prop_assert_eq!(joined.runs(), &by_each_byte[..]);
        prop_assert_eq!(joined.coverage(), Coverage::Whole);
    }

    /// Section 5.2: a kept byte moved through the kept bytes is the same byte in the new text.
    #[test]
    fn moving_positions_agrees_with_the_text(old in bracket_text(), recipe in recipe()) {
        let old = Text::new(&old);
        let made = applied(&old, &change_of(&old, &recipe));

        check_kept_bytes_point_at_equal_bytes(&old, &made.text, &made.kept)?;
    }

    /// Section 5.5: a group deleted, another change made, and the group brought back by a moved
    /// edit naming the version it was deleted from. The whole map and the partial map from the
    /// earlier version never claim the same new node, and the partial map finds every node of
    /// the group again. The whole map is of the last change, or of a diff of the other change
    /// joined to the last, whose diffed range then covers the bytes brought back.
    #[test]
    fn a_whole_map_and_a_partial_map_never_claim_the_same_new_node(
        story in brought_back_story(),
    ) {
        let told = story.tell();
        prop_assume!(told.before_delete.version() != told.before_paste.version());

        let pasted = applied(&told.before_paste, &told.paste);
        let new_tree = tree_of(&pasted.text);
        let deleted_from = tree_of(&told.before_delete);
        let (whole_from, whole_kept) = match story.whole_map {
            WholeMap::OfThePaste => (tree_of(&told.before_paste), pasted.kept.clone()),
            WholeMap::OfADiffJoinedToThePaste => {
                let diff_of_typing = diff(&told.after_delete, &told.before_paste);
                let diffed = applied(&told.after_delete, &diff_of_typing);
                let joined = diffed.kept.then(&pasted.kept).expect("kept bytes that follow on");
                (tree_of(&told.after_delete), joined)
            }
        };
        let whole = carry(&whole_from, &new_tree, &whole_kept).expect("a whole map");
        let partial = carry(&deleted_from, &new_tree, &pasted.brought_back[0])
            .expect("a partial map");

        check_map(&whole_from, &new_tree, &whole)?;
        check_map(&deleted_from, &new_tree, &partial)?;
        prop_assert_eq!(partial.coverage(), Coverage::Partial);
        prop_assert!(partial.gone().is_empty() && partial.created().is_empty());
        let claimed_by_whole: BTreeSet<u32> = whole.pairs().iter().map(|pair| pair.new).collect();
        for pair in partial.pairs() {
            prop_assert!(!claimed_by_whole.contains(&pair.new), "both claim new node {}", pair.new);
        }
        for old in nodes_inside(&deleted_from, &told.cut) {
            prop_assert!(partial.new_of(old).is_some(), "node {} of the group is lost", old);
        }
    }

    /// Section 5.2: the change `diff` gives applies to exactly the new text, is all guessed over
    /// the whole old text, and its kept bytes point at equal bytes.
    #[test]
    fn a_diff_applies_to_exactly_the_new_text((old, new) in two_strings()) {
        let (old, new) = (Text::new(&old), Text::new(&new));
        let change = diff(&old, &new);
        let made = applied(&old, &change);

        prop_assert_eq!(made.text.to_string(), new.to_string());
        check_all_guessed_over(&change, 0..old.len())?;
        check_kept_bytes_point_at_equal_bytes(&old, &made.text, &made.kept)?;
        prop_assert!(kept_is_one_to_one(&made.kept), "runs {:?}", made.kept.runs());
    }

    /// Section 5.2: the change `diff_within` gives replaces exactly the range it names.
    #[test]
    fn a_diff_within_a_range_applies_to_exactly_the_replaced_text(
        (old, with) in two_strings(),
        start in any::<Index>(),
        end in any::<Index>(),
    ) {
        let old = Text::new(&old);
        let range = range_on_character_edges(&old.to_string(), start, end);
        let change = diff_within(&old, range.clone(), &with).expect("a range on character edges");
        let made = applied(&old, &change);

        let expected = old.replace(range.clone(), &with).expect("the same range");
        prop_assert_eq!(made.text.to_string(), expected.to_string());
        check_all_guessed_over(&change, range)?;
    }
}

proptest! {
    #![proptest_config(config())]

    /// A range of the old text that the change did not touch has the same bytes in the new text.
    #[test]
    fn a_range_not_touched_keeps_its_bytes(
        old in bracket_text(),
        recipe in recipe(),
        start in any::<Index>(),
        end in any::<Index>(),
    ) {
        let old = Text::new(&old);
        let made = applied(&old, &change_of(&old, &recipe));
        let range = range_on_character_edges(&old.to_string(), start, end);

        let followed = made.kept.follow_range(range.clone());

        if !followed.touched {
            prop_assert_eq!(
                made.text.slice(followed.range).unwrap(),
                old.slice(range).unwrap()
            );
        }
    }
}

// The random inputs.

/// A bracket tree text: one group at the top, with groups inside it at most five deep.
/// `(a x (b y xy) (c))` is one.
fn bracket_text() -> impl Strategy<Value = String> {
    group_of(item())
}

/// What may stand inside a group: a word, or a group of its own up to four levels deep.
fn item() -> impl Strategy<Value = String> {
    word().prop_recursive(4, 64, 4, group_of)
}

fn word() -> impl Strategy<Value = String> {
    select(&WORDS[..]).prop_map(str::to_string)
}

/// A group of a random kind holding up to four items.
fn group_of(items: impl Strategy<Value = String>) -> impl Strategy<Value = String> {
    (select(&KINDS[..]), prop::collection::vec(items, 0..5))
        .prop_map(|(kind, items)| written_group(kind, &items))
}

/// `(kind item item …)`, each item after one space.
fn written_group(kind: &str, items: &[String]) -> String {
    let items: String = items.iter().map(|item| format!(" {item}")).collect();
    format!("({kind}{items})")
}

/// One exact edit to a bracket text, chosen by where it falls once the text is known.
#[derive(Clone, Debug)]
enum Typing {
    /// Delete a word or a group inside a group, with the space before it.
    Delete(Index),
    /// Replace a word or a group, the top group included, with a new item.
    Replace(Index, String),
    /// Insert a space and a new item before a space or a `)`.
    Insert(Index, String),
}

/// How a group is pasted, all in one change: cut first, pasted first and cut after, or pasted
/// without a cut, which copies it.
#[derive(Clone, Copy, Debug)]
enum HowPasted {
    CutFirst,
    CutAfter,
    Copied,
}

/// How to make a random change to a bracket text, whatever the text turns out to be.
#[derive(Clone, Debug)]
enum Recipe {
    /// Exact edits, one after another.
    Typed(Vec<Typing>),
    /// A group inside the top group pasted somewhere else in the same change, by a moved edit
    /// naming the change's own old version; then exact edits, which may fall inside the pasted
    /// text.
    Pasted {
        group: Index,
        place: Index,
        how: HowPasted,
        then: Vec<Typing>,
    },
    /// The text the exact edits give, found again by `diff`.
    Diffed(Vec<Typing>),
}

fn recipe() -> impl Strategy<Value = Recipe> {
    prop_oneof![
        typings().prop_map(Recipe::Typed),
        (any::<Index>(), any::<Index>(), how_pasted(), typings()).prop_map(
            |(group, place, how, then)| Recipe::Pasted {
                group,
                place,
                how,
                then
            }
        ),
        typings().prop_map(Recipe::Diffed),
    ]
}

fn typings() -> impl Strategy<Value = Vec<Typing>> {
    prop::collection::vec(typing(), 0..4)
}

fn typing() -> impl Strategy<Value = Typing> {
    prop_oneof![
        any::<Index>().prop_map(Typing::Delete),
        (any::<Index>(), item()).prop_map(|(target, item)| Typing::Replace(target, item)),
        (any::<Index>(), item()).prop_map(|(place, item)| Typing::Insert(place, item)),
    ]
}

fn how_pasted() -> impl Strategy<Value = HowPasted> {
    prop_oneof![
        Just(HowPasted::CutFirst),
        Just(HowPasted::CutAfter),
        Just(HowPasted::Copied)
    ]
}

/// Two strings of `PIECES`: unrelated, or the second made from the first by replacing a stretch
/// of its pieces, so that the diff has something in common to find.
fn two_strings() -> impl Strategy<Value = (String, String)> {
    let pieces = || prop::collection::vec(select(&PIECES[..]), 0..40);
    let unrelated = (pieces(), pieces())
        .prop_map(|(old, new)| (old.concat(), new.concat()))
        .boxed();
    let related = (pieces(), any::<Index>(), any::<Index>(), pieces())
        .prop_map(|(old, start, end, with)| {
            let range = ordered_range(old.len() + 1, start, end);
            let new = [&old[..range.start], &with[..], &old[range.end..]].concat();
            (old.concat(), new.concat())
        })
        .boxed();
    prop_oneof![unrelated, related]
}

/// A range between two of the `edges` positions 0 to `edges - 1`, start first.
fn ordered_range(edges: usize, start: Index, end: Index) -> Range<usize> {
    let (start, end) = (start.index(edges), end.index(edges));
    min(start, end)..start.max(end)
}

/// A range of `text` that starts and ends on the edge of a character.
fn range_on_character_edges(text: &str, start: Index, end: Index) -> Range<usize> {
    let edges: Vec<usize> = text
        .char_indices()
        .map(|(offset, _)| offset)
        .chain([text.len()])
        .collect();
    let range = ordered_range(edges.len(), start, end);
    edges[range.start]..edges[range.end]
}

// Making the change a recipe describes.

/// The change `recipe` describes, made for `old`.
fn change_of(old: &Text, recipe: &Recipe) -> Change {
    match recipe {
        Recipe::Typed(typings) => typed(old, typings).change,
        Recipe::Pasted {
            group,
            place,
            how,
            then,
        } => pasted(old, *group, *place, *how, then),
        Recipe::Diffed(typings) => diff(old, &typed(old, typings).text),
    }
}

/// A change and the text it gives.
struct Typed {
    change: Change,
    text: Text,
}

/// Exact edits for `typings`, each chosen in the text the ones before it left. A typing with
/// nothing to act on, such as a delete in a group with no items, is left out.
fn typed(old: &Text, typings: &[Typing]) -> Typed {
    let start = Typed {
        change: Change { edits: Vec::new() },
        text: old.clone(),
    };
    typings.iter().fold(start, |sofar, typing| {
        match exact_edit(&sofar.text.to_string(), typing) {
            Some(edit) => sofar.with(edit),
            None => sofar,
        }
    })
}

impl Typed {
    fn with(self, edit: Edit) -> Typed {
        let text = applied(
            &self.text,
            &Change {
                edits: vec![edit.clone()],
            },
        )
        .text;
        let edits = [self.change.edits, vec![edit]].concat();
        Typed {
            change: Change { edits },
            text,
        }
    }
}

/// The exact edit `typing` stands for in `text`, if `text` has a place for it.
fn exact_edit(text: &str, typing: &Typing) -> Option<Edit> {
    match typing {
        Typing::Delete(target) => {
            let range = pick(&items_with_their_space(text), *target)?;
            Some(exact(range, ""))
        }
        Typing::Replace(target, item) => {
            let range = pick(&replaceable(text), *target)?;
            Some(exact(range.clone(), &replacement(&range, item)))
        }
        Typing::Insert(place, item) => {
            let at = pick(&insertion_points(text), *place)?;
            Some(exact(at..at, &format!(" {item}")))
        }
    }
}

/// `item`, made a group when it replaces the top group, so the text stays one group.
fn replacement(range: &Range<usize>, item: &str) -> String {
    let is_top_group = range.start == 0;
    if is_top_group && !item.starts_with('(') {
        format!("(a {item})")
    } else {
        item.to_string()
    }
}

/// A group inside the top group pasted as `how` says, then `then` typed.
fn pasted(old: &Text, group: Index, place: Index, how: HowPasted, then: &[Typing]) -> Change {
    let text = old.to_string();
    let groups = groups_with_their_space(&text);
    let Some(bytes) = pick(&groups, group) else {
        return typed(old, then).change;
    };
    let moved_edits = match how {
        HowPasted::CutFirst => cut_then_paste(old, &bytes, place),
        HowPasted::CutAfter => paste_then_cut(old, &bytes, place),
        HowPasted::Copied => copied(old, &bytes, place),
    };
    let moved = Change { edits: moved_edits };
    let after_move = applied(old, &moved).text;
    let typed_after = typed(&after_move, then).change;
    Change {
        edits: [moved.edits, typed_after.edits].concat(),
    }
}

fn cut_then_paste(old: &Text, cut: &Range<usize>, place: Index) -> Vec<Edit> {
    let delete = exact(cut.clone(), "");
    let after_cut = applied(
        old,
        &Change {
            edits: vec![delete.clone()],
        },
    )
    .text;
    let points = insertion_points(&after_cut.to_string());
    let at = pick(&points, place).expect("the top group has a `)`");
    vec![delete, moved_from(old, cut, at)]
}

/// Paste where the bytes are outside the cut group, then cut the group from where the paste
/// left it.
fn paste_then_cut(old: &Text, cut: &Range<usize>, place: Index) -> Vec<Edit> {
    let points: Vec<usize> = insertion_points(&old.to_string())
        .into_iter()
        .filter(|&at| at <= cut.start || at >= cut.end)
        .collect();
    let at = pick(&points, place).expect("the top group's `)` is outside the cut");
    let shift = if at <= cut.start { cut.len() } else { 0 };
    let cut_after_paste = cut.start + shift..cut.end + shift;
    vec![moved_from(old, cut, at), exact(cut_after_paste, "")]
}

/// Paste the group anywhere, the group itself included, and leave it where it was too.
fn copied(old: &Text, group: &Range<usize>, place: Index) -> Vec<Edit> {
    let points = insertion_points(&old.to_string());
    let at = pick(&points, place).expect("the top group has a `)`");
    vec![moved_from(old, group, at)]
}

/// Insert at `at` the bytes `bytes` of `from`.
fn moved_from(from: &Text, bytes: &Range<usize>, at: usize) -> Edit {
    Edit::Moved {
        at,
        text: from.slice(bytes.clone()).expect("bytes of the text"),
        from: from.version(),
        bytes: bytes.clone(),
    }
}

// Where in a bracket text an edit can fall and still leave the brackets nested.

/// Each word or group inside a group, with the space before it. Every item inside a group has
/// one space before it, so a space always starts one.
fn items_with_their_space(text: &str) -> Vec<Range<usize>> {
    text.match_indices(' ')
        .map(|(space, _)| space..end_of_item(text, space + 1))
        .collect()
}

/// The groups among `items_with_their_space`.
fn groups_with_their_space(text: &str) -> Vec<Range<usize>> {
    items_with_their_space(text)
        .into_iter()
        .filter(|range| text[range.start + 1..].starts_with('('))
        .collect()
}

/// Each item inside a group without its space, and the top group.
fn replaceable(text: &str) -> Vec<Range<usize>> {
    let top_group = (!text.is_empty()).then(|| 0..end_of_item(text, 0));
    let items = items_with_their_space(text)
        .into_iter()
        .map(|range| range.start + 1..range.end);
    top_group.into_iter().chain(items).collect()
}

/// Every place just before a space or a `)`: a space and an item inserted there become an item
/// of the group around it.
fn insertion_points(text: &str) -> Vec<usize> {
    text.match_indices([' ', ')']).map(|(at, _)| at).collect()
}

/// Where the word or group that starts at `start` ends.
fn end_of_item(text: &str, start: usize) -> usize {
    if text[start..].starts_with('(') {
        end_of_group(text, start)
    } else {
        start + text[start..].find([' ', ')']).unwrap_or(text.len() - start)
    }
}

/// One past the `)` that closes the `(` at `start`.
fn end_of_group(text: &str, start: usize) -> usize {
    let mut depth = 0usize;
    for (offset, character) in text[start..].char_indices() {
        match character {
            '(' => depth += 1,
            ')' if depth == 1 => return start + offset + 1,
            ')' => depth -= 1,
            _ => {}
        }
    }
    panic!("a `(` with no `)`")
}

fn pick<T: Clone>(choices: &[T], index: Index) -> Option<T> {
    (!choices.is_empty()).then(|| index.get(choices).clone())
}

fn exact(range: Range<usize>, text: &str) -> Edit {
    Edit::Exact {
        range,
        text: text.to_string(),
    }
}

// The story of a group deleted and brought back.

/// A text with at least one group inside its top group, which of those groups to delete, what
/// to type after that, where to paste the group back, and which whole map to check.
#[derive(Clone, Debug)]
struct BroughtBackStory {
    text: String,
    group: Index,
    between: Vec<Typing>,
    place: Index,
    whole_map: WholeMap,
}

/// The whole map the story checks against the partial map.
#[derive(Clone, Copy, Debug)]
enum WholeMap {
    /// From the text the paste applies to, with the paste's kept bytes.
    OfThePaste,
    /// From the text just after the delete, with the kept bytes of `diff` of the typing joined
    /// to the paste's.
    OfADiffJoinedToThePaste,
}

fn brought_back_story() -> impl Strategy<Value = BroughtBackStory> {
    let whole_map = prop_oneof![
        Just(WholeMap::OfThePaste),
        Just(WholeMap::OfADiffJoinedToThePaste)
    ];
    (
        bracket_text(),
        group_of(item()),
        any::<Index>(),
        typings(),
        any::<Index>(),
        whole_map,
    )
        .prop_map(
            |(text, group, which, between, place, whole_map)| BroughtBackStory {
                text: with_group_at_the_end(&text, &group),
                group: which,
                between,
                place,
                whole_map,
            },
        )
}

/// `text` with ` group` added as the last item of its top group.
fn with_group_at_the_end(text: &str, group: &str) -> String {
    format!("{} {group})", &text[..text.len() - 1])
}

/// The texts of the story, and the change that pastes the group back.
struct Told {
    /// The text the group was deleted from.
    before_delete: Text,
    /// The group and the space before it, in `before_delete`.
    cut: Range<usize>,
    /// The text just after the delete, before the typing.
    after_delete: Text,
    /// The text after the delete and the typing, which the paste applies to.
    before_paste: Text,
    paste: Change,
}

impl BroughtBackStory {
    fn tell(&self) -> Told {
        let before_delete = Text::new(&self.text);
        let groups = groups_with_their_space(&self.text);
        let cut = pick(&groups, self.group).expect("the story's text has a group");
        let deleted = applied(
            &before_delete,
            &Change {
                edits: vec![exact(cut.clone(), "")],
            },
        );
        let before_paste = typed(&deleted.text, &self.between).text;
        let points = insertion_points(&before_paste.to_string());
        let at = pick(&points, self.place).expect("the top group has a `)`");
        let paste = Change {
            edits: vec![moved_from(&before_delete, &cut, at)],
        };
        Told {
            before_delete,
            cut,
            after_delete: deleted.text,
            before_paste,
            paste,
        }
    }
}

// The checks.

fn applied(text: &Text, change: &Change) -> Applied {
    Kept::of_change(text, change).expect("a change made for this text")
}

fn tree_of(text: &Text) -> Tree {
    brackets(&text.to_string())
}

/// No two runs share a byte of the old text, and no two share a byte of the new text.
fn kept_is_one_to_one(kept: &Kept) -> bool {
    let do_not_overlap = |mut ranges: Vec<Range<usize>>| {
        ranges.sort_by_key(|range| range.start);
        ranges.windows(2).all(|two| two[0].end <= two[1].start)
    };
    let old = kept
        .runs()
        .iter()
        .map(|run| run.old..run.old + run.len)
        .collect();
    let new = kept
        .runs()
        .iter()
        .map(|run| run.new..run.new + run.len)
        .collect();
    do_not_overlap(old) && do_not_overlap(new)
}

/// Each node is in at most one pair, both nodes of a pair have one kind, and the look-ups agree
/// with the pairs.
fn check_map(old: &Tree, new: &Tree, map: &Map) -> Result<(), TestCaseError> {
    let pairs = map.pairs();
    prop_assert!(
        pairs.windows(2).all(|two| two[0].old < two[1].old),
        "{:?}",
        pairs
    );
    let news: BTreeSet<u32> = pairs.iter().map(|pair| pair.new).collect();
    prop_assert_eq!(
        news.len(),
        pairs.len(),
        "a new node in two pairs: {:?}",
        pairs
    );
    for pair in pairs {
        prop_assert_eq!(old.kind(pair.old), new.kind(pair.new), "{:?}", pair);
        prop_assert_eq!(map.new_of(pair.old), Some(*pair));
        prop_assert_eq!(map.old_of(pair.new), Some(*pair));
    }
    Ok(())
}

/// A whole map pairs the file nodes, and says of every other node that it was paired, gone or
/// created, never two of these.
fn check_whole_map_accounts_for_every_node(
    old: &Tree,
    new: &Tree,
    map: &Map,
) -> Result<(), TestCaseError> {
    prop_assert_eq!(map.coverage(), Coverage::Whole);
    prop_assert_eq!(map.new_of(0).map(|pair| pair.new), Some(0));
    let paired_old = map.pairs().iter().map(|pair| pair.old);
    let mut old_accounted: Vec<u32> = paired_old.chain(map.gone()).collect();
    old_accounted.sort();
    prop_assert_eq!(
        old_accounted,
        (0..old.nodes().len() as u32).collect::<Vec<_>>()
    );
    let paired_new = map.pairs().iter().map(|pair| pair.new);
    let mut new_accounted: Vec<u32> = paired_new.chain(map.created()).collect();
    new_accounted.sort();
    prop_assert_eq!(
        new_accounted,
        (0..new.nodes().len() as u32).collect::<Vec<_>>()
    );
    Ok(())
}

/// Every kept byte of `old`, moved through `kept`, is the same byte of `new`.
fn check_kept_bytes_point_at_equal_bytes(
    old: &Text,
    new: &Text,
    kept: &Kept,
) -> Result<(), TestCaseError> {
    let (old_bytes, new_bytes) = (old.to_string().into_bytes(), new.to_string().into_bytes());
    for run in kept.runs() {
        let run_bytes = &old_bytes[run.old..run.old + run.len];
        for (byte, old_byte) in (run.old..).zip(run_bytes) {
            let landed = kept.move_position(byte);
            prop_assert_eq!(new_bytes.get(landed), Some(old_byte), "byte {}", byte);
            prop_assert_eq!(kept.move_range(byte..byte + 1), Some(landed..landed + 1));
        }
    }
    Ok(())
}

/// Every edit is guessed, with `range` as its diffed range.
fn check_all_guessed_over(change: &Change, range: Range<usize>) -> Result<(), TestCaseError> {
    for edit in &change.edits {
        match edit {
            Edit::Guessed { diffed, .. } => prop_assert_eq!(diffed, &range),
            other => prop_assert!(false, "not a guessed edit: {:?}", other),
        }
    }
    Ok(())
}

/// The positions of the nodes of `tree` whose bytes all lie inside `range`.
fn nodes_inside(tree: &Tree, range: &Range<usize>) -> Vec<u32> {
    (0..tree.nodes().len() as u32)
        .filter(|&position| {
            let node = &tree.nodes()[position as usize].range;
            range.start <= node.start && node.end <= range.end
        })
        .collect()
}

/// The kept bytes from the first text to the third, worked out one byte at a time: a byte is
/// kept when both kept it, where the second put it, with the weaker evidence, and moved when
/// either moved it. Touching bytes of one place and one evidence make one run.
fn runs_by_following_each_byte(first: &Kept, next: &Kept, first_len: usize) -> Vec<Run> {
    (0..first_len)
        .filter_map(|byte| byte_followed(first, next, byte))
        .fold(Vec::new(), joined_onto)
}

fn byte_followed(first: &Kept, next: &Kept, byte: usize) -> Option<Run> {
    let once = byte_landing(first, byte)?;
    let twice = byte_landing(next, once.new)?;
    let place = if once.place == Place::Moved || twice.place == Place::Moved {
        Place::Moved
    } else {
        Place::Stayed
    };
    Some(Run {
        old: byte,
        new: twice.new,
        len: 1,
        place,
        evidence: min(once.evidence, twice.evidence),
    })
}

/// The run of one byte that says where `byte` landed, if it was kept.
fn byte_landing(kept: &Kept, byte: usize) -> Option<Run> {
    let run = kept
        .runs()
        .iter()
        .find(|run| run.old <= byte && byte < run.old + run.len)?;
    Some(Run {
        old: byte,
        new: run.new + (byte - run.old),
        len: 1,
        ..*run
    })
}

fn joined_onto(mut runs: Vec<Run>, byte: Run) -> Vec<Run> {
    match runs.last_mut() {
        Some(last)
            if last.old + last.len == byte.old
                && last.new + last.len == byte.new
                && last.place == byte.place
                && last.evidence == byte.evidence =>
        {
            last.len += 1
        }
        _ => runs.push(byte),
    }
    runs
}
