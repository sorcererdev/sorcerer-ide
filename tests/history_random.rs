//! The promise of the history, tried on random work: whatever a person, an agent and other programs do to the files, the
//! newest text that is kept of each is the last one that was saved, or that an agent or the disk made of it. Each change
//! goes on from the one before, and names nobody for a text of somebody else.
//!
//! What is expected comes from what was done and from what is held, and never from the events. The history follows those
//! itself, so a fault of theirs, or of how they are read, would be in both.
//!
//! The work is the same each time: it comes from the seed `SEED` and those after it. Nobody holds a file on purpose, so
//! some change on the disk is told by nobody.

mod support;

use std::collections::{BTreeMap, BTreeSet};

use sorcerer_ide::history::{By, FileOfAChange, ReadyChange, WasThere};
use sorcerer_ide::workspace::Author;
use sorcerer_ide::workspace::commands::take_back::{TakeBackRequest, TypedEdit, take_back};
use sorcerer_ide::workspace::queries::held_files::held_files;
use sorcerer_ide::workspace::queries::unsaved_files::unsaved_files;
use support::history_core::{HistoryCore, PERSON, said};

const SEED: u64 = 20_261_230;

const RUNS: u64 = 100;
const STEPS: usize = 250;
const PATHS: [&str; 5] = ["a.txt", "b.txt", "src/c.txt", "src/d.txt", "e.txt"];

/// Numbers from a seed, by the generator of Marsaglia (xorshift).
struct Random(u64);

impl Random {
    fn below(&mut self, end: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        usize::try_from(self.0 % end as u64).unwrap()
    }

    fn one_of<T: Copy>(&mut self, from: &[T]) -> T {
        from[self.below(from.len())]
    }
}

#[test]
fn the_newest_text_kept_is_the_last_that_was_saved_or_made_by_whoever_made_it() {
    let kept: usize = (SEED..SEED + RUNS).map(one_run).sum();
    assert!(kept > 5_000, "only {kept} changes were kept");
}

/// 250 steps on the files of a new core. Gives how many changes were kept.
///
/// With an even seed all is kept and compared after each step. With an odd one that happens only after about every fourth
/// of the steps that leave nothing to compare, so changes wait in line together too.
fn one_run(seed: u64) -> usize {
    let mut work = Work::begun(seed);
    let mut store = StoreSoFar::default();
    for step in 0..STEPS {
        let to_compare = work.next_step(step, &mut store);
        work.core.follows();
        if seed % 2 == 1 && to_compare.is_empty() && work.random.below(4) > 0 {
            continue;
        }
        work.core.looks_and_ends_the_round();
        work.core.has_the_line_kept();
        for change in &work.core.versions.kept()[store.read..] {
            work.log.push(format!("    kept: {}", said(change)));
            store.takes_in(change, &work);
        }
        for path in to_compare {
            store.has_what_is_there(path, &work);
        }
    }
    store.read
}

/// What is done to the files. Each text says who wrote it: `P12` is the person's of step 12, `A12` an agent's and `D12`
/// another program's.
struct Work {
    seed: u64,
    core: HistoryCore,
    agent: Author,
    random: Random,
    /// The edits that can be undone, by whoever.
    edits: Vec<TypedEdit>,
    /// What was done and kept, for the reader of a failure.
    log: Vec<String>,
}

impl Work {
    fn begun(seed: u64) -> Work {
        let core = HistoryCore::over(&[("a.txt", "D-a"), ("b.txt", "D-b")]);
        Work {
            seed,
            agent: core.agent(),
            core,
            random: Random(seed),
            edits: Vec::new(),
            log: Vec::new(),
        }
    }

    /// Does something, if it can be done: a file that is not there cannot be saved. Gives the paths of which the store must
    /// have the text that is there after that.
    fn next_step(&mut self, step: usize, store: &mut StoreSoFar) -> Vec<&'static str> {
        let (path, other) = (self.random.one_of(&PATHS), self.random.one_of(&PATHS));
        let who = self.random.one_of(&[PERSON, PERSON, self.agent]);
        let is_the_agents = who == self.agent;
        let text = format!("{}{step}", if is_the_agents { "A" } else { "P" });
        let what = self.random.below(15);
        self.log
            .push(format!("{what}: {who} {path} {other} {text}"));
        let held_before = self.held(path);
        let core = &self.core;
        let to_compare = match what {
            0..=3 => {
                let edit = core.tries_to_write(who, path, &text);
                let done = edit.map(|edit| self.edits.push(edit));
                only_if(done.is_ok() && is_the_agents, &[path])
            }
            4 | 5 => only_if(core.tries_to_save(path).is_ok(), &[path]),
            6 => only_if(core.tries_to_discard(path).is_ok(), &[path]),
            7 => {
                let made = core.tries_to_make(who, path, &text);
                only_if(made.is_ok() && is_the_agents, &[path])
            }
            8 => {
                let renamed = core.tries_to_rename(who, path, other);
                let is_only_typed = !is_the_agents && self.is_unsaved(other);
                let paths = if is_only_typed {
                    &[path][..]
                } else {
                    &[path, other]
                };
                only_if(renamed.is_ok(), paths)
            }
            9 => only_if(core.tries_to_delete(who, path).is_ok(), &[path]),
            10 | 11 | 13 => {
                store.changed_by_another_program(path);
                match what {
                    10 => core.disk.write(path, &format!("D{step}")),
                    11 => core.disk.delete(path),
                    _ => self.another_program_writes_what_is_held_and_goes_on(path, step),
                }
                Vec::new()
            }
            12 => self.undoes_any(),
            _ => {
                core.looks_and_ends_the_round();
                self.held_with_nothing_unsaved()
            }
        };
        let is_a_save = matches!(what, 4 | 5);
        let is_an_agents_change = is_the_agents && matches!(what, 0..=3 | 8 | 9);
        if (is_a_save || is_an_agents_change) && !to_compare.is_empty() {
            store.saved_or_gone_on_from.extend(held_before);
        }
        to_compare
    }

    /// Any edit so far, also one from before a save or a rename, and whoever made it.
    fn undoes_any(&mut self) -> Vec<&'static str> {
        if !self.edits.is_empty() {
            let edit = self.edits[self.random.below(self.edits.len())].clone();
            let request = TakeBackRequest {
                edits: vec![edit],
                author: PERSON,
            };
            drop(take_back(&self.core.workspace, &request));
        }
        Vec::new()
    }

    /// Another program writes the very text that is held, which the look tells nobody, and then goes on from it.
    fn another_program_writes_what_is_held_and_goes_on(&self, path: &str, step: usize) {
        if let Some(text) = self.held(path) {
            self.core.disk.write(path, &text);
            self.core.looks_and_ends_the_round();
        }
        self.core.disk.write(path, &format!("D{step}"));
    }

    fn held_with_nothing_unsaved(&self) -> Vec<&'static str> {
        let held = PATHS.into_iter().filter(|path| self.held(path).is_some());
        held.filter(|path| !self.is_unsaved(path)).collect()
    }

    fn is_unsaved(&self, path: &str) -> bool {
        let unsaved = unsaved_files(&self.core.workspace).unwrap();
        unsaved.iter().any(|one| one.file.as_str() == path)
    }

    fn held(&self, path: &str) -> Option<String> {
        let held = held_files(&self.core.workspace).unwrap();
        let this = held.into_iter().find(|(file, _)| file.as_str() == path);
        this.map(|(_, text)| text.to_string())
    }

    /// The end of the log, for a failure.
    fn told(&self) -> String {
        let last = &self.log[self.log.len().saturating_sub(40)..];
        format!("seed {}:\n{}", self.seed, last.join("\n"))
    }
}

fn only_if(is_so: bool, paths: &[&'static str]) -> Vec<&'static str> {
    if is_so { paths.to_vec() } else { Vec::new() }
}

/// What a reader of the store knows after the changes so far.
#[derive(Default)]
struct StoreSoFar {
    /// How many changes were taken in.
    read: usize,
    /// The text of each path that a change told of, `None` for no file.
    now: BTreeMap<String, Option<String>>,
    /// Each text that was at a path before, or in the file that was renamed to it. An undo or a discard brings one back,
    /// whoever does it.
    were_there: BTreeSet<(String, String)>,
    /// The paths that another program changed since a change last told of them. Nobody may ever say so, where no file is
    /// held.
    changed_outside: BTreeSet<String>,
    /// The texts that the person saved, or that were in a file as an agent changed, renamed or deleted it.
    saved_or_gone_on_from: BTreeSet<String>,
}

impl StoreSoFar {
    fn changed_by_another_program(&mut self, path: &str) {
        self.changed_outside.insert(path.to_string());
    }

    /// Checks `change` against those before it.
    fn takes_in(&mut self, change: &ReadyChange, work: &Work) {
        let files = &change.change.files;
        for one in files {
            self.was_not_only_typed(one, work);
            if let WasThere::Text(before) = &one.before {
                let was_there = (one.file.to_string(), before.to_string());
                self.were_there.insert(was_there);
            }
        }
        self.a_rename_brings_what_was_there(files);
        for one in files {
            let path = one.file.to_string();
            self.goes_on_from_the_last(&path, one, work);
            if let Some(text) = &one.after {
                self.is_by_who_wrote_it(&path, one, change, work);
                self.were_there.insert((path.clone(), text.to_string()));
            }
            self.changed_outside.remove(&path);
            self.now
                .insert(path, one.after.as_ref().map(ToString::to_string));
        }
        self.read += 1;
    }

    /// Text that the person typed is in the store only where they saved it, or an agent went on from it.
    fn was_not_only_typed(&self, one: &FileOfAChange, work: &Work) {
        let before = match &one.before {
            WasThere::Text(text) => Some(text.to_string()),
            WasThere::NoFile | WasThere::NotKnown => None,
        };
        let after = one.after.as_ref().map(ToString::to_string);
        for text in before.into_iter().chain(after) {
            let is_so = !text.starts_with('P') || self.saved_or_gone_on_from.contains(&text);
            assert!(is_so, "{text} was only typed, {}", work.told());
        }
    }

    fn a_rename_brings_what_was_there(&mut self, files: &[FileOfAChange]) {
        let went = files.iter().filter(|one| one.after.is_none());
        let went: BTreeSet<String> = went.map(|one| one.file.to_string()).collect();
        for came in files.iter().filter(|one| one.before == WasThere::NoFile) {
            let were_there = self
                .were_there
                .iter()
                .filter(|(path, _)| went.contains(path));
            let along = were_there.map(|(_, text)| (came.file.to_string(), text.clone()));
            let along: Vec<_> = along.collect();
            self.were_there.extend(along);
        }
    }

    fn goes_on_from_the_last(&self, path: &str, one: &FileOfAChange, work: &Work) {
        let before = match &one.before {
            WasThere::Text(text) => Some(text.to_string()),
            WasThere::NoFile => None,
            WasThere::NotKnown => return,
        };
        let last = self.now.get(path);
        if last.is_some_and(|last| *last != before) && !self.changed_outside.contains(path) {
            panic!(
                "{path} goes from {before:?}, not from {last:?}, {}",
                work.told()
            );
        }
    }

    /// Where it is not known what was there before, the store names nobody.
    fn is_by_who_wrote_it(
        &self,
        path: &str,
        one: &FileOfAChange,
        change: &ReadyChange,
        work: &Work,
    ) {
        let text = one.after.as_ref().unwrap().to_string();
        let wrote = match change.change.by {
            By::ThePerson => "P",
            By::Agent(_) => "A",
            By::Nobody => "D",
        };
        let was_there = self.were_there.contains(&(path.to_string(), text.clone()));
        if text.starts_with(wrote) || was_there || one.before == WasThere::NotKnown {
            return;
        }
        panic!("{path}: {text} is not by {wrote}, {}", work.told());
    }

    /// Where the store was told of the path, it has the text that is held there, or that on the disk where none is. Where it
    /// was not, nobody here wrote that text.
    fn has_what_is_there(&self, path: &str, work: &Work) {
        if self.changed_outside.contains(path) {
            return;
        }
        let there = work.held(path).or_else(|| work.core.disk.read(path));
        let is_so = match self.now.get(path) {
            Some(now) => *now == there,
            None => there.as_ref().is_none_or(|text| text.starts_with('D')),
        };
        let now = self.now.get(path);
        assert!(is_so, "{path} is {there:?}, not {now:?}, {}", work.told());
    }
}
