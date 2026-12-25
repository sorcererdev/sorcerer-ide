//! The steps since a file was opened, and the version check: whether an id an author read still
//! names the node it named, in the file as it is now.

use std::collections::VecDeque;
use std::iter;
use std::sync::Arc;

use crate::kernel::carry::Map;
use crate::kernel::hash::{Hash, Version};
use crate::kernel::kept::{Coverage, Evidence};
use crate::kernel::tree::Tree;

use super::author::Author;
use super::held_node::HeldNode;
use super::refusal::{ReadAgain, Refusal};

/// How many steps a file keeps. An id read before the oldest of them must be read again.
pub const KEPT_STEPS: usize = 256;

/// One change to an open file: the kernel's map from the tree before it to the tree after, the
/// version it gave, and who made it.
#[derive(Clone, Debug)]
pub struct Step {
    pub map: Arc<Map>,
    pub to: Version,
    pub by: Author,
}

/// The steps since a file was opened, oldest first, at most [`KEPT_STEPS`] of them. The versions
/// they know are `start`, then each step's `to`: a file opened at version A and changed twice
/// knows A, B and C.
#[derive(Clone, Debug)]
pub struct Steps {
    start: Version,
    steps: VecDeque<Step>,
    /// What was read of the file when a rename gave it other nodes, if one ever did.
    read_anew: Option<Arc<ReadAnew>>,
}

/// A text read a second time, under a name of another language: its version, which is still the
/// one it had under the old name, and the hash of each node it has under the new one. The hashes
/// tell an id read under the new name from one read under the old.
#[derive(Debug)]
struct ReadAnew {
    version: Version,
    hashes: Vec<Hash>,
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
    /// No steps yet: the file was opened at `version`.
    pub fn starting_at(version: Version) -> Steps {
        Steps {
            start: version,
            steps: VecDeque::new(),
            read_anew: None,
        }
    }

    /// No steps yet: a rename to a name of another language gave the file's text the nodes of
    /// `tree`. An id read under the old name has the same version, and is refused by its hash,
    /// however many steps follow.
    ///
    /// In `a.md` the text `a: 1` has a paragraph at position 3. Renamed to `a.yaml`, it has a
    /// `block_mapping` there, which the id of the paragraph must not name.
    pub fn starting_again_as(tree: &Tree) -> Steps {
        let read_anew = ReadAnew {
            version: tree.version(),
            hashes: tree.nodes().iter().map(|node| node.hash).collect(),
        };
        Steps {
            read_anew: Some(Arc::new(read_anew)),
            ..Steps::starting_at(tree.version())
        }
    }

    /// These steps cut off at `version`, which no map leads to: ids from before it cannot be
    /// followed. What a rename read anew is still known, as the text may come back.
    pub fn cut_off_at(&self, version: Version) -> Steps {
        Steps {
            read_anew: self.read_anew.clone(),
            ..Steps::starting_at(version)
        }
    }

    /// These steps and `step` after them. Past [`KEPT_STEPS`] the oldest is dropped, and the
    /// version it gave becomes the first one known.
    pub fn then(&self, step: Step) -> Steps {
        let mut steps = self.steps.clone();
        steps.push_back(step);
        let start = if steps.len() > KEPT_STEPS {
            steps.pop_front().map_or(self.start, |oldest| oldest.to)
        } else {
            self.start
        };
        Steps {
            start,
            steps,
            read_anew: self.read_anew.clone(),
        }
    }

    /// Where the node `held` names is in `now`, the tree after the last step, and whether it is
    /// the node the author read.
    ///
    /// 1. Find the version the id was read in. A start no known version fits must be read again;
    ///    a start two different versions fit is refused. A version known at several places (a
    ///    node replaced, then put back) is taken at its latest. An id read under another name
    ///    that gave the text other nodes must be read again too.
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
        let place = self.place_of(held, now)?;
        let followed = self.follow(place, held.position)?;
        if followed.position as usize >= now.nodes().len() {
            return Err(Refusal::NoSuchNode);
        }
        Ok(followed)
    }

    /// Every known version, oldest first, each with the index of the first step after it.
    fn versions(&self) -> impl Iterator<Item = (usize, Version)> + '_ {
        let after_each_step = self.steps.iter().map(|step| step.to);
        iter::once(self.start).chain(after_each_step).enumerate()
    }

    /// The index of the first step after the latest version `held.version` fits, unless the id was
    /// read before a rename gave that version other nodes.
    fn place_of(&self, held: &HeldNode, now: &Tree) -> Result<usize, Refusal> {
        let fitting: Vec<(usize, Version)> = self
            .versions()
            .filter(|(_, version)| held.version.fits(&version.hash()))
            .collect();
        let Some(&(latest, version)) = fitting.last() else {
            return Err(Refusal::ReadAgain(ReadAgain::VersionNotKept));
        };
        if fitting.iter().any(|(_, other)| *other != version) {
            return Err(Refusal::TwoVersionsFit {
                start: held.version.as_str().to_string(),
            });
        }
        if self.was_read_under_another_name(held, version, now) {
            return Err(Refusal::ReadAgain(ReadAgain::VersionNotKept));
        }
        Ok(latest)
    }

    /// Whether `held`, read in `version`, was read before a rename that gave the file other nodes: it
    /// names no node that version has under the file's name now. The nodes of the version now are
    /// those of `now`, and those of the version the rename found were kept.
    ///
    /// A known limit: in any other version since the rename, an id cannot be told apart. When the
    /// text comes back to a version read under the old name and is then edited again, the old id is
    /// taken for one read under the new name.
    fn was_read_under_another_name(&self, held: &HeldNode, version: Version, now: &Tree) -> bool {
        let position = held.position as usize;
        let Some(read_anew) = &self.read_anew else {
            return false;
        };
        let hash = if version == now.version() {
            now.nodes().get(position).map(|node| node.hash)
        } else if version == read_anew.version {
            read_anew.hashes.get(position).copied()
        } else {
            return false;
        };
        !hash.is_some_and(|hash| held.hash.fits(&hash))
    }

    /// Where `position` is after the steps from `place` on. Refused as gone when it pairs with
    /// nothing at some step, and as no such node when it lies past the end of the tree it was
    /// read in, which only a made-up id can do.
    fn follow(&self, place: usize, position: u32) -> Result<Followed, Refusal> {
        let read_in_an_older_tree = self.steps.get(place).map(|step| nodes_before(&step.map));
        if read_in_an_older_tree.is_some_and(|nodes| position as usize >= nodes) {
            return Err(Refusal::NoSuchNode);
        }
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

/// How many nodes the tree before a step had. A step's map is whole, so each old node is either
/// in a pair or gone. Replaces and changes taken in from the disk both give whole maps, since
/// their kept bytes describe the whole change.
fn nodes_before(map: &Map) -> usize {
    debug_assert_eq!(
        map.coverage(),
        Coverage::Whole,
        "a step's map says of every old node whether it was carried"
    );
    map.pairs().len() + map.gone().len()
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
