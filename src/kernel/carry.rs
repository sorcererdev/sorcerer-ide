//! Carrying nodes across a change: which node of the new tree each node of the old tree is, and
//! how that was decided. Everything that follows a node from one version to the next, a note, a
//! review or a link, rests on this.

use std::cmp::{Reverse, max, min};
use std::collections::{HashMap, HashSet};
use std::iter::successors;
use std::ops::Range;

use super::hash::Hash;
use super::kept::{Coverage, Evidence, Kept, Place, Run};
use super::tree::{Parse, Tree};

/// One old node and the new node it is, with how sure we are of it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Pair {
    /// The node's position in the old tree.
    pub old: u32,
    /// The node's position in the new tree.
    pub new: u32,
    /// Guessed when the old node lies inside a diffed range, when it has kept bytes and every
    /// one of them is guessed, or when it was paired by its text alone; otherwise moved when all
    /// of its kept bytes were put in place by moved edits; otherwise exact.
    pub evidence: Evidence,
}

/// Why two trees could not be carried across.
#[derive(Debug, PartialEq, Eq)]
pub enum CarryError {
    /// One of the trees comes from a parse that was not clean.
    NotClean,
    /// The kept bytes are not from the old tree's version to the new tree's version.
    KeptBytesOfOtherVersions,
}

/// Which new node each old node is: pairs of an old node and a new node of the same kind, each
/// node in at most one pair.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Map {
    coverage: Coverage,
    /// In order of `old`.
    pairs: Vec<Pair>,
    /// The same pairs in order of `new`.
    pairs_by_new: Vec<Pair>,
    gone: Vec<u32>,
    created: Vec<u32>,
}

impl Map {
    /// Whole when the map was made from whole kept bytes and says of every node whether it was
    /// carried; partial when it says only where the vouched-for nodes went.
    pub fn coverage(&self) -> Coverage {
        self.coverage
    }

    /// In order of `old`.
    pub fn pairs(&self) -> &[Pair] {
        &self.pairs
    }

    /// The pair the old node at `old` is in, if any.
    pub fn new_of(&self, old: u32) -> Option<Pair> {
        let index = self
            .pairs
            .binary_search_by_key(&old, |pair| pair.old)
            .ok()?;
        Some(self.pairs[index])
    }

    /// The pair the new node at `new` is in, if any.
    pub fn old_of(&self, new: u32) -> Option<Pair> {
        let index = self
            .pairs_by_new
            .binary_search_by_key(&new, |pair| pair.new)
            .ok()?;
        Some(self.pairs_by_new[index])
    }

    /// Old nodes with no partner, in order. Empty for a partial map, which says nothing about
    /// them.
    pub fn gone(&self) -> Vec<u32> {
        self.gone.clone()
    }

    /// New nodes with no partner, in order. Empty for a partial map.
    pub fn created(&self) -> Vec<u32> {
        self.created.clone()
    }
}

/// Which node of `new` each node of `old` is, given the kept bytes from `old`'s text to `new`'s.
///
/// With whole kept bytes the rule is, in order, each step looking only at nodes the earlier
/// steps left unpaired:
///
/// 0. The file node is the file node.
/// 1. **Untouched.** An old node whose bytes all lie in one kept run is the new node of the same
///    kind at exactly the place that run landed. Nested nodes of one kind and one range pair
///    outermost with outermost, inwards.
/// 2. **Touched.** Old node N and new node M of one kind are the same when M is the smallest new
///    node of that kind holding every kept byte of N, and N is the smallest old node of that
///    kind holding every kept byte of M. Of two equally short nodes the deeper one counts as
///    smaller. This repeats until it pairs nothing more.
/// 3. **Equal text, inside diffed ranges only.** An old and a new node that both lie inside a
///    diffed range and have a hash that no other such unpaired node has, on either side, are the
///    same node, and their descendants pair by position. Larger nodes are looked at first. A new
///    node inside bytes that a moved edit brought from another version is left alone: the
///    partial map of that edit pairs it, and the two maps must not both claim it.
/// 4. Every other node is gone or created.
///
/// With partial kept bytes only step 1 runs, the file node is not paired, and the map says
/// nothing of the nodes it leaves out.
///
/// Typing `y` at the start of `f(x)` moves the call one byte on, untouched:
///
/// ```
/// use sorcerer_ide::kernel::carry::{Pair, carry};
/// use sorcerer_ide::kernel::edit::{Change, Edit};
/// use sorcerer_ide::kernel::kept::{Evidence, Kept};
/// use sorcerer_ide::kernel::text::Text;
/// use sorcerer_ide::kernel::tree::{Parse, Tree};
///
/// let old_text = Text::new("f(x)");
/// let typed = Edit::Exact { range: 0..0, text: "y".to_string() };
/// let applied = Kept::of_change(&old_text, &Change { edits: vec![typed] }).unwrap();
/// let old = Tree::build(&old_text, &[("call", 0..4), ("name", 2..3)], Parse::Clean).unwrap();
/// let new = Tree::build(&applied.text, &[("call", 1..5), ("name", 3..4)], Parse::Clean).unwrap();
///
/// let map = carry(&old, &new, &applied.kept).unwrap();
///
/// assert_eq!(map.new_of(1), Some(Pair { old: 1, new: 1, evidence: Evidence::Exact }));
/// assert!(map.gone().is_empty());
/// ```
pub fn carry(old: &Tree, new: &Tree, kept: &Kept) -> Result<Map, CarryError> {
    check_trees_and_kept_bytes(old, new, kept)?;
    let carrying = Carrying::of(old, new, kept);
    let pairing = match kept.coverage() {
        Coverage::Whole => Pairing::none(old, new)
            .with_file_nodes()
            .with_untouched(&carrying)
            .with_touched(&carrying)
            .with_equal_text(&carrying),
        Coverage::Partial => Pairing::none(old, new).with_untouched(&carrying),
    };
    Ok(carrying.marked(pairing))
}

fn check_trees_and_kept_bytes(old: &Tree, new: &Tree, kept: &Kept) -> Result<(), CarryError> {
    if old.parse() != Parse::Clean || new.parse() != Parse::Clean {
        return Err(CarryError::NotClean);
    }
    if kept.from_version() != old.version() || kept.to_version() != new.version() {
        return Err(CarryError::KeptBytesOfOtherVersions);
    }
    Ok(())
}

/// The two trees and what the kept bytes say of them, laid out for quick questions.
struct Carrying<'a> {
    old: &'a Tree,
    new: &'a Tree,
    coverage: Coverage,
    /// Where bytes of the old text landed in the new text.
    landings: RunsSeenFrom,
    /// Where bytes of the new text came from in the old text.
    origins: RunsSeenFrom,
    diffed_in_old: Ranges,
    diffed_in_new: Ranges,
    /// The bytes of the new text that moved edits brought from other versions.
    brought: Ranges,
}

/// How a pair was found: by the bytes it kept (steps 0 to 2), or by equal text alone (step 3).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum FoundBy {
    KeptBytes,
    EqualText,
}

/// The pairs found so far, seen from both sides.
struct Pairing {
    /// For each old node, its new partner and how it was found.
    new_of_old: Vec<Option<(u32, FoundBy)>>,
    old_of_new: Vec<Option<u32>>,
}

impl<'a> Carrying<'a> {
    fn of(old: &'a Tree, new: &'a Tree, kept: &Kept) -> Carrying<'a> {
        let (diffed_in_old, diffed_in_new): (Vec<_>, Vec<_>) =
            kept.diffed().iter().cloned().unzip();
        Carrying {
            old,
            new,
            coverage: kept.coverage(),
            landings: RunsSeenFrom::old_side(kept.runs()),
            origins: RunsSeenFrom::new_side(kept.runs()),
            diffed_in_old: Ranges::of(diffed_in_old),
            diffed_in_new: Ranges::of(diffed_in_new),
            brought: Ranges::of(kept.brought().to_vec()),
        }
    }

    /// Whether the new node at `new` lies inside bytes brought from another version, which step
    /// 3 leaves to the partial map.
    fn is_brought(&self, new: u32) -> bool {
        self.brought.hold(&self.new.nodes()[new as usize].range)
    }

    /// Step 1 for the old node at `old`: the new node at exactly the place its one run landed,
    /// of its kind and of its rank among the nested nodes of that kind and range.
    fn untouched_partner(&self, old: u32) -> Option<u32> {
        let range = &self.old.nodes()[old as usize].range;
        let landing = self.landings.landing_in_one_run(range)?;
        let kind = self.old.kind(old);
        let rank = same_range_before(self.old, old)
            .filter(|&outer| self.old.kind(outer) == kind)
            .count();
        nodes_over(self.new, &landing)
            .filter(|&new| self.new.kind(new) == kind)
            .nth(rank)
    }

    /// Step 2 for the old node at `old`: the smallest unpaired new node of its kind holding its
    /// kept bytes, when the old node is in turn the smallest unpaired old node of that kind
    /// holding that new node's kept bytes.
    fn touched_partner(&self, old: u32, pairing: &Pairing) -> Option<u32> {
        let kind = self.old.kind(old);
        let landing = self.landings.hull(&self.old.nodes()[old as usize].range)?;
        let new = smallest_holding(self.new, &landing, kind, |new| !pairing.has_new(new))?;
        let origin = self.origins.hull(&self.new.nodes()[new as usize].range)?;
        let back = smallest_holding(self.old, &origin, kind, |old| !pairing.has_old(old))?;
        (back == old).then_some(new)
    }

    /// The marked pairs, and the nodes left over on each side.
    fn marked(&self, pairing: Pairing) -> Map {
        let pairs: Vec<Pair> = pairing
            .new_of_old
            .iter()
            .enumerate()
            .filter_map(|(old, partner)| {
                let (new, found_by) = (*partner)?;
                let old = old as u32;
                let evidence = self.evidence_of(old, found_by);
                Some(Pair { old, new, evidence })
            })
            .collect();
        let mut pairs_by_new = pairs.clone();
        pairs_by_new.sort_by_key(|pair| pair.new);
        let (gone, created) = match self.coverage {
            Coverage::Whole => (pairing.unpaired_old(), pairing.unpaired_new()),
            Coverage::Partial => (Vec::new(), Vec::new()),
        };
        Map {
            coverage: self.coverage,
            pairs,
            pairs_by_new,
            gone,
            created,
        }
    }

    /// Guessed when found by equal text, when the old node lies inside a diffed range, or when
    /// every one of its kept bytes is guessed; otherwise moved when every one of its kept bytes
    /// is in a moved run; otherwise exact. A node with no kept bytes at all, such as the file
    /// node of an empty file, is exact.
    ///
    /// The third case is for joined kept bytes. In `aaaaabbbbbccccc`, the node over 3 to 12 has
    /// its bytes 8 to 12 deleted, and then a diff of the whole text, 0 to 8, adds a `z` at the
    /// start. Joined, the diffed range is 0 to 8 of the first text, so the node reaches past it,
    /// but only with deleted bytes: none of its kept bytes was seen to stay.
    fn evidence_of(&self, old: u32, found_by: FoundBy) -> Evidence {
        let range = &self.old.nodes()[old as usize].range;
        if found_by == FoundBy::EqualText
            || self.diffed_in_old.hold(range)
            || self.landings.all_guessed(range)
        {
            Evidence::Guessed
        } else if self.landings.all_moved(range) {
            Evidence::Moved
        } else {
            Evidence::Exact
        }
    }
}

impl Pairing {
    fn none(old: &Tree, new: &Tree) -> Pairing {
        Pairing {
            new_of_old: vec![None; old.nodes().len()],
            old_of_new: vec![None; new.nodes().len()],
        }
    }

    fn has_old(&self, old: u32) -> bool {
        self.new_of_old[old as usize].is_some()
    }

    fn has_new(&self, new: u32) -> bool {
        self.old_of_new[new as usize].is_some()
    }

    fn with(mut self, pairs: impl IntoIterator<Item = (u32, u32)>, found_by: FoundBy) -> Pairing {
        for (old, new) in pairs {
            self.new_of_old[old as usize] = Some((new, found_by));
            self.old_of_new[new as usize] = Some(old);
        }
        self
    }

    /// Step 0.
    fn with_file_nodes(self) -> Pairing {
        self.with([(0, 0)], FoundBy::KeptBytes)
    }

    /// Step 1. Each old node is looked at on its own: the kept bytes are one-to-one and nested
    /// nodes of one range pair by rank, so no two old nodes can find the same new node.
    fn with_untouched(self, carrying: &Carrying) -> Pairing {
        let found: Vec<(u32, u32)> = (1..carrying.old.nodes().len() as u32)
            .filter_map(|old| Some((old, carrying.untouched_partner(old)?)))
            .collect();
        self.with(found, FoundBy::KeptBytes)
    }

    /// Step 2, visiting only the old nodes the earlier steps left unpaired and that kept a byte.
    fn with_touched(self, carrying: &Carrying) -> Pairing {
        let candidates: Vec<u32> = (0..carrying.old.nodes().len() as u32)
            .filter(|&old| !self.has_old(old))
            .filter(|&old| {
                let range = &carrying.old.nodes()[old as usize].range;
                carrying.landings.hull(range).is_some()
            })
            .collect();
        self.touched_rounds(carrying, candidates)
    }

    /// One round of step 2 and then the next, until a round pairs nothing. Every candidate is
    /// looked at against the pairs as they stood when the round began; each node has one
    /// smallest partner, so the pairs of one round never clash.
    fn touched_rounds(self, carrying: &Carrying, candidates: Vec<u32>) -> Pairing {
        let found: Vec<(u32, u32)> = candidates
            .iter()
            .filter_map(|&old| Some((old, carrying.touched_partner(old, &self)?)))
            .collect();
        if found.is_empty() {
            return self;
        }
        let paired = self.with(found, FoundBy::KeptBytes);
        let left: Vec<u32> = candidates
            .into_iter()
            .filter(|&old| !paired.has_old(old))
            .collect();
        paired.touched_rounds(carrying, left)
    }

    /// Step 3. Old nodes are looked at from the longest down, so a statement pairs before what
    /// is inside it; each hash is looked at once, counting the nodes still unpaired at that
    /// moment.
    fn with_equal_text(self, carrying: &Carrying) -> Pairing {
        let old_side = EqualText::unpaired_inside(carrying.old, &carrying.diffed_in_old, |old| {
            self.has_old(old)
        });
        let new_side = EqualText::unpaired_inside(carrying.new, &carrying.diffed_in_new, |new| {
            self.has_new(new) || carrying.is_brought(new)
        });
        let mut pairing = self;
        let mut looked_at: HashSet<Hash> = HashSet::new();
        for old in old_side.longest_first(carrying.old) {
            let hash = carrying.old.nodes()[old as usize].hash;
            if pairing.has_old(old) || !looked_at.insert(hash) {
                continue;
            }
            let only_old = old_side.only_unpaired(hash, |old| pairing.has_old(old));
            let only_new = new_side.only_unpaired(hash, |new| pairing.has_new(new));
            if let (Some(_), Some(new)) = (only_old, only_new) {
                let found = pairing.descendants_by_position(carrying, old, new);
                pairing = pairing.with(found, FoundBy::EqualText);
            }
        }
        pairing
    }

    /// The node at `old` with the node at `new`, and each of their descendants with the one at
    /// the same place under the other, leaving out any already paired and any new node inside
    /// bytes brought from another version.
    fn descendants_by_position(&self, carrying: &Carrying, old: u32, new: u32) -> Vec<(u32, u32)> {
        let old_end = carrying.old.nodes()[old as usize].end;
        let new_end = carrying.new.nodes()[new as usize].end;
        (old..old_end)
            .zip(new..new_end)
            .filter(|&(old, new)| !self.has_old(old) && !self.has_new(new))
            .filter(|&(_, new)| !carrying.is_brought(new))
            .filter(|&(old, new)| carrying.old.kind(old) == carrying.new.kind(new))
            .collect()
    }

    fn unpaired_old(&self) -> Vec<u32> {
        unpaired(self.new_of_old.iter().map(Option::is_some))
    }

    fn unpaired_new(&self) -> Vec<u32> {
        unpaired(self.old_of_new.iter().map(Option::is_some))
    }
}

fn unpaired(paired: impl Iterator<Item = bool>) -> Vec<u32> {
    paired
        .enumerate()
        .filter(|(_, paired)| !paired)
        .map(|(position, _)| position as u32)
        .collect()
}

/// The positions before `position` of the nodes over the same range, outermost first. Such
/// nodes nest, so they sit together in pre-order just before it. The file node is left out.
fn same_range_before(tree: &Tree, position: u32) -> impl Iterator<Item = u32> + '_ {
    let range = &tree.nodes()[position as usize].range;
    let outermost = (1..position)
        .rev()
        .take_while(|&outer| &tree.nodes()[outer as usize].range == range)
        .last()
        .unwrap_or(position);
    outermost..position
}

/// The positions of the nodes over exactly `range`, outermost first, leaving out the file node.
/// In pre-order the nodes are sorted by start, and of nodes with one start the longer comes
/// first, so they are found by a binary search.
fn nodes_over<'a>(tree: &'a Tree, range: &Range<usize>) -> impl Iterator<Item = u32> + 'a {
    let key = |node_range: &Range<usize>| (node_range.start, Reverse(node_range.end));
    let wanted = key(range);
    let nodes = tree.nodes();
    let first = 1 + nodes[1..].partition_point(|node| key(&node.range) < wanted);
    let range = range.clone();
    (first as u32..nodes.len() as u32)
        .take_while(move |&position| nodes[position as usize].range == range)
}

/// The smallest node of `kind` that holds all of `bytes` and that `free` allows, or `None`.
/// Every node holding `bytes` is an ancestor of the last node to start at or before them, or
/// that node itself, so walking up from it meets them smallest first, the deeper of two equally
/// short ones first.
fn smallest_holding(
    tree: &Tree,
    bytes: &Range<usize>,
    kind: &str,
    free: impl Fn(u32) -> bool,
) -> Option<u32> {
    let nodes = tree.nodes();
    let last_starting = nodes.partition_point(|node| node.range.start <= bytes.start);
    let start = last_starting.checked_sub(1)? as u32;
    successors(Some(start), |&position| nodes[position as usize].parent)
        .filter(|&position| holds(&nodes[position as usize].range, bytes))
        .find(|&position| tree.kind(position) == kind && free(position))
}

fn holds(outer: &Range<usize>, inner: &Range<usize>) -> bool {
    outer.start <= inner.start && inner.end <= outer.end
}

/// The kept runs seen from one of the two texts, sorted by where they are in it, with what lets
/// a question about a range be answered without walking every run.
struct RunsSeenFrom {
    stretches: Vec<Stretch>,
    /// For any span of runs, the lowest start and highest end of where they lie in the other
    /// text.
    extremes: Extremes,
    /// For each count k, how many of the first k runs stayed in place.
    stayed_before: Vec<usize>,
    /// For each count k, how many of the first k runs are not guessed.
    not_guessed_before: Vec<usize>,
}

/// One run seen from one side: `len` bytes at `here` in this text are at `there` in the other.
#[derive(Clone, Copy)]
struct Stretch {
    here: usize,
    there: usize,
    len: usize,
    place: Place,
    evidence: Evidence,
}

impl RunsSeenFrom {
    fn old_side(runs: &[Run]) -> RunsSeenFrom {
        let stretches = runs
            .iter()
            .map(|run| Stretch {
                here: run.old,
                there: run.new,
                len: run.len,
                place: run.place,
                evidence: run.evidence,
            })
            .collect();
        RunsSeenFrom::of(stretches)
    }

    fn new_side(runs: &[Run]) -> RunsSeenFrom {
        let mut stretches: Vec<Stretch> = runs
            .iter()
            .map(|run| Stretch {
                here: run.new,
                there: run.old,
                len: run.len,
                place: run.place,
                evidence: run.evidence,
            })
            .collect();
        stretches.sort_by_key(|stretch| stretch.here);
        RunsSeenFrom::of(stretches)
    }

    fn of(stretches: Vec<Stretch>) -> RunsSeenFrom {
        let extents = stretches
            .iter()
            .map(|stretch| (stretch.there, stretch.there + stretch.len))
            .collect();
        let stayed_before = counts_before(&stretches, |stretch| stretch.place == Place::Stayed);
        let not_guessed_before =
            counts_before(&stretches, |stretch| stretch.evidence != Evidence::Guessed);
        RunsSeenFrom {
            stretches,
            extremes: Extremes::of(extents),
            stayed_before,
            not_guessed_before,
        }
    }

    /// The indices of the runs that overlap `range`.
    fn overlapping(&self, range: &Range<usize>) -> Range<usize> {
        let first = self
            .stretches
            .partition_point(|stretch| stretch.here + stretch.len <= range.start);
        let end = self
            .stretches
            .partition_point(|stretch| stretch.here < range.end);
        first..max(first, end)
    }

    /// Where `range` landed, when all of it lies in one run.
    fn landing_in_one_run(&self, range: &Range<usize>) -> Option<Range<usize>> {
        let overlapping = self.overlapping(range);
        let stretch = self.stretches[overlapping.clone()].first()?;
        let in_one = overlapping.len() == 1 && holds(&stretch.range_here(), range);
        in_one.then(|| stretch.landing_of(range))
    }

    /// The smallest range of the other text holding every byte of `range` that is in a run, or
    /// `None` when no byte is. The runs between the first and the last are asked as one span.
    fn hull(&self, range: &Range<usize>) -> Option<Range<usize>> {
        let overlapping = self.overlapping(range);
        let first = self.stretches[overlapping.clone()]
            .first()?
            .landing_of(range);
        let last = self.stretches[overlapping.end - 1].landing_of(range);
        let ends = min(first.start, last.start)..max(first.end, last.end);
        let between = overlapping.start + 1..overlapping.end.saturating_sub(1);
        Some(match self.extremes.of_span(between) {
            Some((lowest, highest)) => min(ends.start, lowest)..max(ends.end, highest),
            None => ends,
        })
    }

    /// Whether `range` has a byte in a run and every such byte is in a moved run.
    fn all_moved(&self, range: &Range<usize>) -> bool {
        let overlapping = self.overlapping(range);
        let stayed = self.stayed_before[overlapping.end] - self.stayed_before[overlapping.start];
        !overlapping.is_empty() && stayed == 0
    }

    /// Whether `range` has a byte in a run and every such byte is in a guessed run.
    fn all_guessed(&self, range: &Range<usize>) -> bool {
        let overlapping = self.overlapping(range);
        let not_guessed =
            self.not_guessed_before[overlapping.end] - self.not_guessed_before[overlapping.start];
        !overlapping.is_empty() && not_guessed == 0
    }
}

/// For each count k, how many of the first k stretches `counted` picks out.
fn counts_before(stretches: &[Stretch], counted: impl Fn(&Stretch) -> bool) -> Vec<usize> {
    std::iter::once(0)
        .chain(stretches.iter().scan(0, |count, stretch| {
            *count += usize::from(counted(stretch));
            Some(*count)
        }))
        .collect()
}

impl Stretch {
    fn range_here(&self) -> Range<usize> {
        self.here..self.here + self.len
    }

    /// Where the part of `range` inside this run landed.
    fn landing_of(&self, range: &Range<usize>) -> Range<usize> {
        let start = max(range.start, self.here);
        let end = min(range.end, self.here + self.len);
        self.there + (start - self.here)..self.there + (end - self.here)
    }
}

/// The lowest start and the highest end of any span of a list of ranges, each in constant time.
/// Level k holds, for each index i, the extremes of the 2^k ranges from i on; a span is covered
/// by two such blocks that may overlap.
struct Extremes {
    levels: Vec<Vec<(usize, usize)>>,
}

impl Extremes {
    fn of(extents: Vec<(usize, usize)>) -> Extremes {
        let width_of = |level: usize| 1usize << level;
        let mut levels = vec![extents];
        while width_of(levels.len()) <= levels[0].len() {
            let width = width_of(levels.len() - 1);
            let previous = levels.last().expect("level 0 is always there");
            let next = (0..previous.len() - width)
                .map(|index| joined(previous[index], previous[index + width]))
                .collect();
            levels.push(next);
        }
        Extremes { levels }
    }

    /// The extremes of the ranges at `span`, or `None` for an empty span.
    fn of_span(&self, span: Range<usize>) -> Option<(usize, usize)> {
        let level = span.len().checked_ilog2()? as usize;
        let blocks = &self.levels[level];
        Some(joined(blocks[span.start], blocks[span.end - (1 << level)]))
    }
}

fn joined(first: (usize, usize), second: (usize, usize)) -> (usize, usize) {
    (min(first.0, second.0), max(first.1, second.1))
}

/// Ranges of one text, such as the diffed ranges, to ask whether a range lies inside one of
/// them. Sorted by start, each with the furthest end among it and those before it: a range lies
/// inside one of them when the furthest end among those starting at or before it reaches its
/// end.
struct Ranges {
    starts: Vec<usize>,
    furthest_ends: Vec<usize>,
}

impl Ranges {
    fn of(mut ranges: Vec<Range<usize>>) -> Ranges {
        ranges.sort_by_key(|range| range.start);
        let furthest_ends = ranges
            .iter()
            .scan(0, |furthest, range| {
                *furthest = max(*furthest, range.end);
                Some(*furthest)
            })
            .collect();
        Ranges {
            starts: ranges.iter().map(|range| range.start).collect(),
            furthest_ends,
        }
    }

    fn is_empty(&self) -> bool {
        self.starts.is_empty()
    }

    fn hold(&self, range: &Range<usize>) -> bool {
        let starting_before = self.starts.partition_point(|&start| start <= range.start);
        starting_before
            .checked_sub(1)
            .is_some_and(|last| self.furthest_ends[last] >= range.end)
    }
}

/// The nodes of one side that step 3 may pair: unpaired, inside a diffed range of that side,
/// and on the new side not inside bytes brought from another version.
struct EqualText {
    nodes: Vec<u32>,
    /// The same nodes by hash, each list in pre-order. Only looked up, never walked as a whole.
    by_hash: HashMap<Hash, Vec<u32>>,
}

impl EqualText {
    /// The nodes of `tree` inside a diffed range, leaving out those `left_out` names: the nodes
    /// already paired, and on the new side those inside bytes brought from another version.
    fn unpaired_inside(tree: &Tree, diffed: &Ranges, left_out: impl Fn(u32) -> bool) -> EqualText {
        let nodes: Vec<u32> = if diffed.is_empty() {
            Vec::new()
        } else {
            (0..tree.nodes().len() as u32)
                .filter(|&position| !left_out(position))
                .filter(|&position| diffed.hold(&tree.nodes()[position as usize].range))
                .collect()
        };
        let by_hash = nodes.iter().fold(HashMap::new(), |mut by_hash, &position| {
            let hash = tree.nodes()[position as usize].hash;
            by_hash.entry(hash).or_insert_with(Vec::new).push(position);
            by_hash
        });
        EqualText { nodes, by_hash }
    }

    /// The nodes, longest first, and of equally long ones the earlier in pre-order first.
    fn longest_first(&self, tree: &Tree) -> Vec<u32> {
        let mut ordered = self.nodes.clone();
        ordered.sort_by_key(|&position| {
            (
                Reverse(tree.nodes()[position as usize].range.len()),
                position,
            )
        });
        ordered
    }

    /// The one node with `hash` that is still unpaired, or `None` when there is none or more
    /// than one.
    fn only_unpaired(&self, hash: Hash, paired: impl Fn(u32) -> bool) -> Option<u32> {
        let mut unpaired = self
            .by_hash
            .get(&hash)?
            .iter()
            .copied()
            .filter(|&position| !paired(position));
        let only = unpaired.next()?;
        unpaired.next().is_none().then_some(only)
    }
}
