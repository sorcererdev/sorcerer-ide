//! The steps since a file was opened, and the version check: whether an id an author read still
//! names the node it named, in the file as it is now.

use std::collections::VecDeque;
use std::iter;
use std::sync::Arc;

use crate::kernel::carry::Map;
use crate::kernel::hash::{Hash, Version};
use crate::kernel::kept::Evidence;
use crate::kernel::tree::Tree;

use super::author::Author;
use super::held_node::HeldNode;
use super::refusal::{ReadAgain, Refusal};

/// How many steps a file keeps. An id read before the oldest of them must be read again.
pub const KEPT_STEPS: usize = 256;

/// One change to an open file: the kernel's map from the tree before it to the tree after, the
/// tree it gave, and who made it.
#[derive(Clone, Debug)]
pub struct Step {
    map: Arc<Map>,
    to: KnownTree,
    by: Author,
}

impl Step {
    /// The step `by` made to `tree`, which `map` leads to.
    pub fn new(map: Arc<Map>, tree: &Tree, by: Author) -> Step {
        Step {
            map,
            to: KnownTree::of(tree),
            by,
        }
    }
}

/// What is kept of a tree the file had: its version, and the hash of each node, in pre-order.
///
/// The version is of the text alone, and two languages can give one text two trees, so only the
/// hash says whether an id was read in this one. In `a.md` the text `a: 1` has a paragraph at
/// position 3; in `a.yaml` it has a `block_mapping` there, with another hash.
///
/// A clone shares the hashes. They take 16 bytes for each node.
#[derive(Clone, Debug)]
struct KnownTree {
    version: Version,
    hashes: Arc<[Hash]>,
}

impl KnownTree {
    fn of(tree: &Tree) -> KnownTree {
        KnownTree {
            version: tree.version(),
            hashes: tree.nodes().iter().map(|node| node.hash).collect(),
        }
    }
}

/// The steps since a file was opened, oldest first, at most [`KEPT_STEPS`] of them. The trees
/// they know are `start`, then each step's `to`: a file opened at version A and changed twice
/// knows those of A, B and C. All are of one language: a rename to a name of another one starts
/// again.
#[derive(Clone, Debug)]
pub struct Steps {
    start: KnownTree,
    steps: VecDeque<Step>,
}

/// What the version check found of a held id, in the file now.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Checked {
    /// The node is at this position now, with the hash the author read.
    Same(u32),
    /// The node is at this position now, but its hash is not the one the author read.
    Changed(u32),
    /// The id cannot be followed for certain to a node of the file now.
    Refused(Refusal),
}

impl Steps {
    /// No steps yet: the file was opened with `tree`, or nothing leads to `tree` from before. An id
    /// read in another tree cannot be followed.
    pub fn starting_at(tree: &Tree) -> Steps {
        Steps {
            start: KnownTree::of(tree),
            steps: VecDeque::new(),
        }
    }

    /// These steps and `step` after them. Past [`KEPT_STEPS`] the oldest is dropped, and the
    /// tree it gave becomes the first one known.
    pub fn then(&self, step: Step) -> Steps {
        let mut after = self.clone();
        after.steps.push_back(step);
        if after.steps.len() > KEPT_STEPS
            && let Some(oldest) = after.steps.pop_front()
        {
            after.start = oldest.to;
        }
        after
    }

    /// Where the node `held` names is in `now`, the tree after the last step, and whether it is
    /// the node the author read.
    ///
    /// 1. Find the tree the id was read in (see `place_of`): the latest of its version. The node at
    ///    the id's position there must have the id's hash, or the id must be read again.
    /// 2. Follow the position through each later step's map. A node with no partner is gone.
    /// 3. A node whose hash is not the one read has changed.
    /// 4. A node followed through any guess must be read again: changed outside when the disk
    ///    made a guessed step, else guessed inside a replace.
    /// 5. Otherwise it is the same node.
    ///
    /// In §5.4, `now` read at 106 in version A is followed one step to 107 in version B, exact,
    /// with its hash `76887934` unchanged: `Same(107)`.
    pub fn check(&self, held: &HeldNode, now: &Tree) -> Checked {
        match self.followed(held, now) {
            Ok(followed) => followed.checked(held, now),
            Err(refusal) => Checked::Refused(refusal),
        }
    }

    /// Where the node `held` names is in `now`, whatever its hash, when it can be followed for
    /// certain: the check of `read_node`. Steps 1, 2 and 4 of [`Steps::check`], without step 3,
    /// since a read answers with the node as it is now.
    ///
    /// In §5.4, `now` read at 106 in version A is at 107 of version B, exact: `Ok(107)`. After
    /// the same rename arrives from the disk (version D), the step to D is a guess, so the id is
    /// refused as changed outside, though the hash of node 107 is still `76887934`.
    pub fn followed_for_certain(&self, held: &HeldNode, now: &Tree) -> Result<u32, Refusal> {
        let followed = self.followed(held, now)?;
        match followed.guess() {
            Some(why) => Err(Refusal::ReadAgain(why)),
            None => Ok(followed.position),
        }
    }

    /// Steps 1 and 2 of the check: the node the id lands on in `now`, or why there is none.
    fn followed(&self, held: &HeldNode, now: &Tree) -> Result<Followed, Refusal> {
        debug_assert_eq!(
            self.known().last().map(|(_, tree)| tree.version),
            Some(now.version()),
            "the steps lead to the file now"
        );
        let place = self.place_of(held)?;
        self.follow(place, held.position)
    }

    /// Every known tree, oldest first, each with the index of the first step after it.
    fn known(&self) -> impl Iterator<Item = (usize, &KnownTree)> {
        let after_each_step = self.steps.iter().map(|step| &step.to);
        iter::once(&self.start).chain(after_each_step).enumerate()
    }

    /// The index of the first step after the tree `held` was read in: the latest one of its
    /// version, which must have a node of its hash at its position.
    ///
    /// - No known version fits the start given: it must be read again. Two different ones fit: it
    ///   is refused.
    /// - A version may be known at several places, as when a node is replaced and then put back.
    ///   Its trees are the same, since these steps are all of one language.
    /// - The position is past the end of the tree: no such node.
    /// - The node there has another hash: the id was read in another tree of the same text, under
    ///   a name of another language, or was mistyped. It must be read again.
    fn place_of(&self, held: &HeldNode) -> Result<usize, Refusal> {
        let of_its_version: Vec<(usize, &KnownTree)> = self
            .known()
            .filter(|(_, tree)| held.version.fits(&tree.version.hash()))
            .collect();
        let Some(&(place, latest)) = of_its_version.last() else {
            return Err(Refusal::ReadAgain(ReadAgain::VersionNotKept));
        };
        if of_its_version
            .iter()
            .any(|(_, tree)| tree.version != latest.version)
        {
            return Err(Refusal::TwoVersionsFit {
                start: held.version.as_str().to_string(),
            });
        }
        debug_assert!(
            of_its_version
                .iter()
                .all(|(_, tree)| tree.hashes == latest.hashes),
            "the steps are all of one language"
        );
        match latest.hashes.get(held.position as usize) {
            None => Err(Refusal::NoSuchNode),
            Some(hash) if held.hash.fits(hash) => Ok(place),
            Some(_) => Err(Refusal::ReadAgain(ReadAgain::NotANodeOfItsVersion)),
        }
    }

    /// Where `position` is after the steps from `place` on. Refused as gone when it pairs with
    /// nothing at some step.
    fn follow(&self, place: usize, position: u32) -> Result<Followed, Refusal> {
        let start = Followed {
            position,
            weakest: Evidence::Exact,
            guessed_by_the_disk: false,
        };
        self.steps
            .range(place..)
            .try_fold(start, |followed, step| followed.through(step))
            .ok_or(Refusal::NodeGone)
    }
}

/// A position followed through the steps, with the weakest evidence on the way and whether a
/// guessed step was the disk's.
struct Followed {
    position: u32,
    weakest: Evidence,
    guessed_by_the_disk: bool,
}

impl Followed {
    /// The position after `step`, or `None` when the node pairs with nothing there.
    fn through(self, step: &Step) -> Option<Followed> {
        let pair = step.map.new_of(self.position)?;
        let guessed = pair.evidence == Evidence::Guessed;
        Some(Followed {
            position: pair.new,
            weakest: self.weakest.min(pair.evidence),
            guessed_by_the_disk: self.guessed_by_the_disk || (guessed && step.by == Author::Disk),
        })
    }

    /// Steps 3 to 5 of the check, on the node landed on in `now`. After a change outside the
    /// editor every id needs a fresh read, so a guess by the disk is named before one inside a
    /// replace.
    fn checked(self, held: &HeldNode, now: &Tree) -> Checked {
        let hash = now.nodes()[self.position as usize].hash;
        if !held.hash.fits(&hash) {
            return Checked::Changed(self.position);
        }
        match self.guess() {
            Some(why) => Checked::Refused(Refusal::ReadAgain(why)),
            None => Checked::Same(self.position),
        }
    }

    /// Why the node must be read again when a step on the way was a guess, or `None` when every
    /// step was certain.
    fn guess(&self) -> Option<ReadAgain> {
        match (self.weakest, self.guessed_by_the_disk) {
            (Evidence::Guessed, true) => Some(ReadAgain::ChangedOutside),
            (Evidence::Guessed, false) => Some(ReadAgain::GuessedInsideAReplace),
            _ => None,
        }
    }
}
