//! The hunks of one file, and what each change to the file does to them.

use std::collections::{BTreeMap, BTreeSet};
use std::ops::Range;

use crate::kernel::diff::diff;
use crate::kernel::edit::Edit;
use crate::kernel::text::Text;
use crate::workspace::{Author, ChangeMade, ChangeNumber, KEPT_CHANGES, LastChange};

use super::agent::AgentSeen;
use super::hunk::{HeldHunk, Hunk, HunkNumber, HunkNumbers};
use super::line_edit::{LineEdit, Step, count_of_lines, steps_of};
use super::moved_lines::with_the_moved_lines;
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

impl PartialEq for FileHunks {
    /// Two are equal that say the same of the same text, whatever changes led there.
    fn eq(&self, other: &FileHunks) -> bool {
        self.hunks == other.hunks && self.text == other.text
    }
}

/// Whose a change is, which says what becomes of the hunks it touches.
enum Whose {
    /// Made by these agents: all its lines are to review.
    Agents(BTreeSet<AgentSeen>),
    /// Typed by a person: the lines it touches are reviewed.
    Persons,
    /// Made by the disk, which reviews nothing. Where it touches a hunk, or puts back the lines of one that has no new
    /// ones, it becomes part of it, as with `git checkout`. A line that it takes
    /// out of a hunk and puts in elsewhere stays to be reviewed there.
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

    /// The hunks that were kept with their text `text`. One that is not in the lines of the text is moved to where the text
    /// has lines, below the one before it: none is left out, whatever text was given.
    pub fn kept(text: Text, hunks: Vec<HeldHunk>) -> FileHunks {
        let below_the_text = count_of_lines(&text) + 1;
        let start = (1, Vec::new());
        let (_, hunks) = hunks.into_iter().fold(start, |(line, mut above), hunk| {
            let first_line = hunk.first_line.clamp(line, below_the_text);
            let hunk = HeldHunk {
                first_line,
                new_lines: hunk.new_lines.min(below_the_text - first_line),
                ..hunk
            };
            let below = hunk.end();
            above.push(hunk);
            (below, above)
        });
        FileHunks {
            numbers: HunkNumbers::after(&hunks),
            hunks,
            ..FileHunks::of_a_reviewed_text(text)
        }
    }

    /// This without what an undo needs, which goes with the core.
    pub fn to_be_kept(&self) -> FileHunks {
        FileHunks {
            followed: LastChange::NoneYet,
            text: self.text.clone(),
            hunks: self.hunks.clone(),
            numbers: self.numbers,
            taken: BTreeMap::new(),
        }
    }

    /// The file at the path of this one, once `agent` made it anew with `text`, which holds the changes up to `followed`:
    /// all its lines are one hunk that stands for nothing.
    pub fn made_anew(&self, text: Text, followed: LastChange, agent: AgentSeen) -> FileHunks {
        let mut numbers = self.numbers;
        let count = count_of_lines(&text);
        let hunk = (count > 0)
            .then(|| HeldHunk::of_lines_put_in(1, count, BTreeSet::from([agent]), &mut numbers));
        FileHunks {
            followed,
            text,
            hunks: hunk.into_iter().collect(),
            numbers,
            taken: BTreeMap::new(),
        }
    }

    /// This with nothing to review. Its numbers go on.
    pub fn all_reviewed(&self) -> FileHunks {
        FileHunks {
            hunks: Vec::new(),
            taken: BTreeMap::new(),
            ..self.clone()
        }
    }

    /// This with its next hunks numbered after those of `other` as well.
    pub fn numbered_after(self, other: &FileHunks) -> FileHunks {
        FileHunks {
            numbers: self.numbers.max(other.numbers),
            ..self
        }
    }

    /// Whether no line of it is reviewed and none stood there before, as in a file that an agent has just made.
    pub fn is_all_to_review(&self) -> bool {
        let new_lines: usize = self.hunks.iter().map(|hunk| hunk.new_lines).sum();
        new_lines == self.count_of_lines() && self.hunks.iter().all(|hunk| hunk.old.is_empty())
    }

    pub fn followed(&self) -> LastChange {
        self.followed
    }

    /// The live text.
    pub fn text(&self) -> &Text {
        &self.text
    }

    pub fn count_of_lines(&self) -> usize {
        count_of_lines(&self.text)
    }

    /// All of them, also those that wait.
    pub fn held(&self) -> &[HeldHunk] {
        &self.hunks
    }

    pub fn agents(&self) -> BTreeSet<AgentSeen> {
        let agents = self.hunks.iter().flat_map(|hunk| &hunk.by);
        agents.copied().collect()
    }

    /// The hunks in which something differs from what is reviewed, down the file.
    pub fn to_review(&self) -> Vec<Hunk> {
        let hunks = self.hunks.iter();
        hunks
            .filter(|hunk| !hunk.waits(&self.text))
            .map(|hunk| hunk.in_full(&self.text))
            .collect()
    }

    /// The first line of each of these hunks and how many new lines it has, down the file. It copies no text.
    pub fn places_to_review(&self) -> Vec<(usize, usize)> {
        let hunks = self.hunks.iter();
        hunks
            .filter(|hunk| !hunk.waits(&self.text))
            .map(|hunk| (hunk.first_line, hunk.new_lines))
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
    ///   undo reviews nothing, and a line that lay in no hunk is in none when it comes back.
    /// - A change that leaves the file with the text of `kept`, which is what is kept of it with its saved text, gives it
    ///   those hunks, as after a discard. Only what an undo puts back exactly comes before that.
    pub fn after(&self, change: &ChangeMade, run: u64, kept: Option<&FileHunks>) -> FileHunks {
        if self.followed.holds(change.number) {
            return self.clone();
        }
        if self.is_found_anew_by(change) {
            let followed = LastChange::Numbered(change.number);
            return self.found_with(&change.text, followed, Author::Disk, run);
        }
        let kept = kept.filter(|kept| kept.text.version() == change.new);
        let before = self.at_the_text_before(change, run);
        let mut numbers = kept.map_or(before.numbers, |kept| kept.numbers.max(before.numbers));
        let hunks = before.hunks_after(change, run, kept, &mut numbers);
        FileHunks {
            numbers,
            ..before.with_the_hunks_after(change, hunks)
        }
    }

    /// Whether `change` is the disk's, and was made to another text than this one. A file that was gone when the core
    /// started comes back so, from the empty text: what differs from the text that was kept is all one change of the disk.
    fn is_found_anew_by(&self, change: &ChangeMade) -> bool {
        change.author == Author::Disk && self.text.version() != change.old
    }

    /// This at the text that `change` was made to. It is another one than this has only when changes were lost, and
    /// then nobody knows whose they were: the difference is followed as the disk's.
    fn at_the_text_before(&self, change: &ChangeMade, run: u64) -> FileHunks {
        if self.text.version() == change.old {
            return self.clone();
        }
        self.found_with(&change.before, self.followed, Author::Disk, run)
    }

    /// This once its text was found to be `text`, which holds the changes up to `followed`, and all that is known of what
    /// led there is that `author` did it: what differs is worked out by a diff.
    pub fn found_with(
        &self,
        text: &Text,
        followed: LastChange,
        author: Author,
        run: u64,
    ) -> FileHunks {
        let mut numbers = self.numbers;
        let edits = diff(&self.text, text).edits;
        let whose = Whose::by(author, run);
        FileHunks {
            hunks: after_each(&self.hunks, &self.text, &edits, &whose, &mut numbers),
            followed,
            text: text.clone(),
            numbers,
            taken: self.taken.clone(),
        }
    }

    fn hunks_after(
        &self,
        change: &ChangeMade,
        run: u64,
        kept: Option<&FileHunks>,
        numbers: &mut HunkNumbers,
    ) -> Vec<HeldHunk> {
        let taken_back = change.takes_back.and_then(|number| self.taken.get(&number));
        let put_back = taken_back.and_then(|taken| taken.put_back(&self.hunks, change));
        let as_kept = || kept.map(|kept| kept.hunks.clone());
        let that_reviewed = taken_back.filter(|taken| !taken.agents().is_empty());
        match (put_back.or_else(as_kept), that_reviewed) {
            (Some(hunks), _) => hunks,
            (None, Some(taken)) => self.with_what_comes_back(change, taken, numbers),
            (None, None) => {
                let whose = Whose::of(change, run);
                after_each(&self.hunks, &change.before, &change.edits, &whose, numbers)
            }
        }
    }

    /// The hunks after `change`, an undo of the change that did `taken`, where somebody else has changed the place since.
    /// What it brings back is to review, but for the lines that lay outside the hunks when they went.
    ///
    /// A person takes out their own line together with an agent's below it, and another agent changes what is beside
    /// them. After the undo the agent's line is in a hunk, and the person's in none, so no reject takes it out.
    fn with_what_comes_back(
        &self,
        change: &ChangeMade,
        taken: &Taken,
        numbers: &mut HunkNumbers,
    ) -> Vec<HeldHunk> {
        let to_review = Whose::Agents(taken.agents());
        let reviewed = taken.lines_gone_from_both_texts();
        let steps = steps_of(&change.before, &change.edits).into_iter();
        let runs = steps.flat_map(|step| step.in_runs(|line| reviewed.contains(line)));
        runs.fold(self.hunks.clone(), |hunks, (step, is_reviewed)| {
            let whose = if is_reviewed {
                &Whose::AnUndos
            } else {
                &to_review
            };
            after_one(&hunks, &step, whose, numbers)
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
    /// Whose `change` is, when no undo of it has anything of its own to bring back.
    fn of(change: &ChangeMade, run: u64) -> Whose {
        if change.author == Author::Person && change.takes_back.is_some() {
            Whose::AnUndos
        } else {
            Whose::by(change.author, run)
        }
    }

    /// Whose a change by `author` is, when it takes none back.
    fn by(author: Author, run: u64) -> Whose {
        match author {
            Author::Session(session) => Whose::Agents(BTreeSet::from([AgentSeen { run, session }])),
            Author::Person => Whose::Persons,
            Author::Disk => Whose::TheDisks,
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
    let steps = steps_of(text, edits);
    let after = steps
        .iter()
        .filter(|step| !step.lines.does_nothing())
        .fold(hunks.to_vec(), |hunks, step| {
            after_one(&hunks, step, whose, numbers)
        });
    match whose {
        Whose::TheDisks => with_the_moved_lines(hunks, after, &steps, numbers),
        Whose::Agents(_) | Whose::Persons | Whose::AnUndos => after,
    }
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
    let is_filled = |hunk: &HeldHunk| hunk.gets_its_lines_back_by(step);
    match whose {
        Whose::Agents(agents) => {
            let (joined, others) = apart(hunks, |hunk| hunk.borders(edit));
            let one = HeldHunk::of_these(&joined, edit, agents, &step.before, numbers);
            with_one_among(others, one.without_equal_ends(&step.after), edit)
        }
        Whose::Persons => {
            let typed = step.lines_typed_in();
            let left = hunks
                .iter()
                .flat_map(|hunk| hunk.after_typing(&typed, numbers));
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
