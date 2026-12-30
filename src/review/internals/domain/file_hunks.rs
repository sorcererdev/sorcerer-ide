//! The hunks of one file, and what each change to the file does to them.

use std::collections::{BTreeMap, BTreeSet};
use std::ops::Range;

use crate::kernel::diff::diff;
use crate::kernel::edit::Edit;
use crate::kernel::hash::Version;
use crate::kernel::text::Text;
use crate::workspace::{Author, ChangeMade, ChangeNumber, KEPT_CHANGES, LastChange};

use super::agent::AgentSeen;
use super::hunk::{HeldHunk, Hunk, HunkNumber, HunkNumbers};
use super::line_edit::{LineEdit, Step, count_of_lines, steps_of};
use super::rejection::{edits_that_turn_back, hunks_left};
use super::taken::Taken;

/// The hunks of a file, down the file, as they are after the change `followed`.
///
/// The reviewed text of the file is `text` with the old lines of each hunk in place of its new ones. The two texts are
/// the same everywhere else.
#[derive(Clone, Debug)]
pub struct FileHunks {
    followed: LastChange,
    /// The live text then.
    text: Text,
    hunks: Vec<HeldHunk>,
    /// Those that the next hunks get. Each file counts its own, so whoever takes a copy through the changes that wait
    /// gives the hunks the same numbers as `follow_changes` does afterwards.
    numbers: HunkNumbers,
    /// What each change that can be taken back did to the hunks, for as long as the workspace keeps the change.
    taken: BTreeMap<ChangeNumber, Taken>,
}

/// Whose a change is, which says what becomes of the hunks it touches.
enum Whose {
    /// Made by these agents: all its lines are to review.
    Agents(BTreeSet<AgentSeen>),
    /// Typed by a person: the lines it touches are reviewed.
    Persons,
    /// Made by the disk, which reviews nothing. Where it touches a hunk, or puts lines at the place of one that has no
    /// new ones, it becomes part of it: `git checkout` puts back there what an agent had taken out.
    TheDisks,
    /// Made by an undo of a change that did nothing to the hunks. It reviews nothing either.
    AnUndos,
}

impl FileHunks {
    /// A file with the live text `text`, and nothing in it to review.
    pub fn of_a_reviewed_text(text: Text) -> FileHunks {
        FileHunks {
            followed: LastChange::NoneYet,
            text,
            hunks: Vec::new(),
            numbers: HunkNumbers::default(),
            taken: BTreeMap::new(),
        }
    }

    pub fn followed(&self) -> LastChange {
        self.followed
    }

    /// The version of the live text.
    pub fn version(&self) -> Version {
        self.text.version()
    }

    pub fn count_of_lines(&self) -> usize {
        count_of_lines(&self.text)
    }

    /// The hunks in which something differs from what is reviewed, down the file.
    pub fn to_review(&self) -> Vec<Hunk> {
        let hunks = self.hunks.iter();
        hunks
            .filter(|hunk| !hunk.waits(&self.text))
            .map(|hunk| hunk.in_full(&self.text))
            .collect()
    }

    /// The hunks after `change`, which came next, in the run `run` of the core. A change that they have been through does
    /// nothing.
    ///
    /// - An agent's change makes one hunk of the lines it touches and of the hunks in them or next to them.
    /// - A person's change is made in both texts, and each new line of a hunk that it touches is reviewed.
    /// - A change of the disk is made in both texts too, and where it touches a hunk it becomes part of it.
    /// - A change that takes another back puts the hunks of its place back as they were before that one. Where something
    ///   else has changed the place since, what comes back is to review, under the names that the hunks there had. An
    ///   undo reviews nothing.
    pub fn after(&self, change: &ChangeMade, run: u64) -> FileHunks {
        if self.followed.holds(change.number) {
            return self.clone();
        }
        let mut numbers = self.numbers;
        let before = self.at_the_text_before(change, &mut numbers);
        let hunks = before.hunks_after(change, run, &mut numbers);
        FileHunks {
            numbers,
            ..before.with_the_hunks_after(change, hunks)
        }
    }

    /// This at the text that `change` was made to. It is another one than this has only when changes were lost, and
    /// then nobody knows whose they were: the difference is followed as the disk's.
    fn at_the_text_before(&self, change: &ChangeMade, numbers: &mut HunkNumbers) -> FileHunks {
        if self.text.version() == change.old {
            return self.clone();
        }
        let lost = diff(&self.text, &change.before);
        let disks = Whose::TheDisks;
        FileHunks {
            text: change.before.clone(),
            hunks: after_each(&self.hunks, &self.text, &lost.edits, &disks, numbers),
            ..self.clone()
        }
    }

    fn hunks_after(
        &self,
        change: &ChangeMade,
        run: u64,
        numbers: &mut HunkNumbers,
    ) -> Vec<HeldHunk> {
        let taken_back = change.takes_back.and_then(|number| self.taken.get(&number));
        let put_back = taken_back.and_then(|taken| taken.put_back(&self.hunks, change));
        put_back.unwrap_or_else(|| {
            let whose = Whose::of(change, taken_back, run);
            after_each(&self.hunks, &change.before, &change.edits, &whose, numbers)
        })
    }

    /// This after `change`, which left `hunks`.
    fn with_the_hunks_after(mut self, change: &ChangeMade, hunks: Vec<HeldHunk>) -> FileHunks {
        let can_be_taken_back = change.author == Author::Person || change.takes_back.is_some();
        if can_be_taken_back && let Some(taken) = Taken::by(change, &self.hunks, &hunks) {
            self.taken.insert(change.number, taken);
        }
        let is_kept =
            |number: &ChangeNumber| number.get() + KEPT_CHANGES as u64 > change.number.get();
        self.taken.retain(|number, _| is_kept(number));
        FileHunks {
            followed: LastChange::Numbered(change.number),
            text: change.text.clone(),
            hunks,
            numbers: self.numbers,
            taken: self.taken,
        }
    }

    /// This once a person accepted the hunks `chosen`: their new lines are reviewed.
    pub fn accepted(&self, chosen: &BTreeSet<HunkNumber>) -> FileHunks {
        let hunks = self.hunks.iter();
        FileHunks {
            hunks: hunks
                .filter(|hunk| !chosen.contains(&hunk.number))
                .cloned()
                .collect(),
            ..self.clone()
        }
    }

    /// The edits of the live text that put the old lines of the hunks `chosen` in place of their new ones.
    pub fn edits_that_reject(&self, chosen: &BTreeSet<HunkNumber>) -> Vec<(Range<usize>, String)> {
        let hunks = self.hunks.iter();
        let hunks: Vec<&HeldHunk> = hunks.filter(|hunk| chosen.contains(&hunk.number)).collect();
        edits_that_turn_back(&hunks, &self.text)
    }

    /// This once the hunks `chosen` were rejected by `change`, which made the edits that `edits_that_reject` gave. It is
    /// kept as what any change of a person did, so an undo of it has them again.
    pub fn rejected(&self, chosen: &BTreeSet<HunkNumber>, change: &ChangeMade) -> FileHunks {
        let left = hunks_left(&self.hunks, chosen);
        self.clone().with_the_hunks_after(change, left)
    }
}

impl Whose {
    /// Whose `change` is, where `taken_back` is what the change that it takes back did to the hunks, if it did
    /// anything.
    fn of(change: &ChangeMade, taken_back: Option<&Taken>, run: u64) -> Whose {
        let had_been_looked_at = taken_back.map(Taken::agents).filter(|it| !it.is_empty());
        match (change.author, had_been_looked_at) {
            (_, Some(agents)) => Whose::Agents(agents),
            (Author::Session(session), None) => {
                Whose::Agents(BTreeSet::from([AgentSeen { run, session }]))
            }
            (Author::Person, None) if change.takes_back.is_some() => Whose::AnUndos,
            (Author::Person, None) => Whose::Persons,
            (Author::Disk, None) => Whose::TheDisks,
        }
    }
}

/// `hunks` after `edits`, the first of which was made to `text`.
fn after_each(
    hunks: &[HeldHunk],
    text: &Text,
    edits: &[Edit],
    whose: &Whose,
    numbers: &mut HunkNumbers,
) -> Vec<HeldHunk> {
    let steps = steps_of(text, edits).into_iter();
    steps
        .filter(|step| !step.lines.does_nothing())
        .fold(hunks.to_vec(), |hunks, step| {
            after_one(&hunks, &step, whose, numbers)
        })
}

/// `hunks` after the lines of `edit` changed, which made the text `before` the text `after`.
fn after_one(
    hunks: &[HeldHunk],
    step: &Step,
    whose: &Whose,
    numbers: &mut HunkNumbers,
) -> Vec<HeldHunk> {
    let edit = &step.lines;
    let is_touched = |hunk: &HeldHunk| hunk.is_touched_by(edit);
    let is_filled = |hunk: &HeldHunk| hunk.has_its_place_filled_by(edit);
    match whose {
        Whose::Agents(agents) => {
            let (joined, others) = apart(hunks, |hunk| hunk.borders(edit));
            let one = HeldHunk::of_these(&joined, edit, agents, &step.before, numbers);
            with_one_among(others, one.without_equal_ends(&step.after), edit)
        }
        Whose::Persons => {
            let left = hunks
                .iter()
                .flat_map(|hunk| hunk.after_typing(edit, numbers));
            left.collect()
        }
        Whose::TheDisks => {
            let becomes_part_of = |hunk: &HeldHunk| is_touched(hunk) || is_filled(hunk);
            after_one_who_did_not_look(hunks, step, becomes_part_of, numbers)
        }
        Whose::AnUndos => after_one_who_did_not_look(hunks, step, is_touched, numbers),
    }
}

fn after_one_who_did_not_look(
    hunks: &[HeldHunk],
    step: &Step,
    becomes_part_of: impl Fn(&HeldHunk) -> bool,
    numbers: &mut HunkNumbers,
) -> Vec<HeldHunk> {
    let edit = &step.lines;
    let (joined, others) = apart(hunks, becomes_part_of);
    let one = (!joined.is_empty())
        .then(|| HeldHunk::of_these(&joined, edit, &BTreeSet::new(), &step.before, numbers));
    with_one_among(others, one, edit)
}

fn apart(
    hunks: &[HeldHunk],
    is_joined: impl Fn(&HeldHunk) -> bool,
) -> (Vec<HeldHunk>, Vec<HeldHunk>) {
    hunks.iter().cloned().partition(is_joined)
}

/// The `others`, which `edit` did not touch, after it, with `one` in its place among them.
fn with_one_among(others: Vec<HeldHunk>, one: Option<HeldHunk>, edit: &LineEdit) -> Vec<HeldHunk> {
    let (below, above) = apart(&others, |hunk| hunk.is_below(edit));
    let below = below.iter().map(|hunk| hunk.moved_by(edit));
    above.into_iter().chain(one).chain(below).collect()
}
