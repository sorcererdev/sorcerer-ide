//! The promise of the history, tried on random work: whatever a person, an agent and other programs do to the files, the
//! newest text that is kept of each is the last one that was saved, or that an agent or the disk made of it, and each
//! change goes on from the one before.
//!
//! The work is the same each time: it comes from the seed `SEED` and those after it.

mod support;

use std::collections::BTreeMap;

use sorcerer_ide::history::{By, ReadyChange, WasThere};
use sorcerer_ide::workspace::commands::hold_file::hold_file;
use sorcerer_ide::workspace::{Author, Event};
use support::history_core::{HistoryCore, PERSON, file};

const SEED: u64 = 20_261_230;

const RUNS: u64 = 10;
const COMMANDS: usize = 2_000;
const PATHS: [&str; 4] = ["src/a.txt", "src/b.txt", "src/c.txt", "d.txt"];
const TEXTS: [&str; 5] = ["", "one", "two", "three", "four"];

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

/// The text of each path that was last saved, or that an agent or the disk made of it, `None` for no file. The events are
/// read for it by a rule that knows nothing of open changes: a text counts once it is the one on the disk, or somebody else
/// than the person made it.
#[derive(Default)]
struct Expected {
    kept: BTreeMap<String, Option<String>>,
    files: BTreeMap<String, FileNow>,
    /// The text before the first change of each file. One that is back at it was never handed in. Here no file begins
    /// empty: the empty text is that of a path held with no file.
    began: BTreeMap<String, Option<String>>,
}

struct FileNow {
    now: String,
    /// `None` for a file that was never saved.
    saved: Option<String>,
}

impl Expected {
    fn after(&mut self, event: &Event) {
        match event {
            Event::FileChanged {
                file,
                before,
                text,
                author,
                ..
            } => {
                let began = self.began.entry(file.to_string());
                began.or_insert_with(|| Some(before.to_string()).filter(|text| !text.is_empty()));
                let known = self.files.remove(file.as_str());
                let saved = known.map_or(Some(before.to_string()), |known| known.saved);
                let now = text.to_string();
                let saved = match author {
                    Author::Disk => Some(now.clone()),
                    Author::Person | Author::Session(_) => saved,
                };
                let is_kept = *author != Author::Person || saved.as_ref() == Some(&now);
                self.is_now(file.as_str(), FileNow { now, saved });
                if is_kept {
                    self.is_kept(file.as_str());
                }
            }
            Event::FileCreated {
                file, text, author, ..
            } => {
                self.began.entry(file.to_string()).or_default();
                let now = text.to_string();
                self.is_now(file.as_str(), FileNow { now, saved: None });
                if *author != Author::Person {
                    self.is_kept(file.as_str());
                }
            }
            Event::FileSaved { file, .. } => {
                if let Some(known) = self.files.get_mut(file.as_str()) {
                    known.saved = Some(known.now.clone());
                    self.is_kept(file.as_str());
                }
            }
            Event::FileDeleted { file, .. } => {
                self.files.remove(file.as_str());
                self.is_kept(file.as_str());
            }
            Event::FileRenamed { from, to, text, .. } => {
                let now = text.to_string();
                let known = self.files.remove(from.as_str());
                let saved = known.map_or(Some(now.clone()), |known| known.saved);
                self.is_now(to.as_str(), FileNow { now, saved });
                self.is_kept(from.as_str());
                self.is_kept(to.as_str());
            }
            Event::FileUnreadable { .. } | Event::FileSettled { .. } => {}
        }
    }

    fn is_now(&mut self, path: &str, now: FileNow) {
        self.files.insert(path.to_string(), now);
    }

    fn is_kept(&mut self, path: &str) {
        let now = self.files.get(path).map(|file| file.now.clone());
        self.kept.insert(path.to_string(), now);
    }
}

#[test]
fn the_newest_text_kept_is_the_last_that_was_saved_or_made() {
    (SEED..SEED + RUNS).for_each(one_run);
}

/// 2,000 commands on the files of a new core, with a look at the disk after about every eighth. After each look all is kept,
/// and what is kept is compared.
fn one_run(seed: u64) {
    let core = HistoryCore::over(&[("src/a.txt", "one"), ("src/b.txt", "two")]);
    let agent = core.agent();
    hold_every_file(&core);
    let mut random = Random(seed);
    let mut expected = Expected::default();
    let mut newest: BTreeMap<String, Option<String>> = BTreeMap::new();
    let mut read = 0;

    for _ in 0..COMMANDS {
        let events = one_command(&core, agent, &mut random);
        events.iter().for_each(|event| expected.after(event));
        if random.below(8) > 0 {
            continue;
        }
        let events = core.looks_and_ends_the_round();
        events.iter().for_each(|event| expected.after(event));
        core.has_the_line_kept();
        let kept = core.versions.kept();
        for one in &kept[read..] {
            goes_on(&mut newest, one);
        }
        read = kept.len();
        for (path, text) in &expected.kept {
            let as_it_began = || expected.began.get(path).cloned().flatten();
            let newest = newest.get(path).cloned().unwrap_or_else(as_it_began);
            assert_eq!(newest, *text, "{path}, seed {seed}");
        }
    }
    assert!(read > 250, "only {read} changes were kept, seed {seed}");
}

/// Something is done to a file, by whoever, if it can be done: a file that is not there cannot be saved. Gives the events.
fn one_command(core: &HistoryCore, agent: Author, random: &mut Random) -> Vec<Event> {
    let path = random.one_of(&PATHS);
    let other = random.one_of(&PATHS);
    let text = random.one_of(&TEXTS);
    let author = random.one_of(&[PERSON, PERSON, agent]);
    let done = match random.below(12) {
        0..=4 => core.tries_to_write(author, path, text).map(drop),
        5 | 6 => core.tries_to_save(path),
        7 => core.tries_to_discard(path),
        8 => core.tries_to_make(author, path, text),
        9 => core.tries_to_rename(author, path, other),
        10 => core.tries_to_delete(author, path),
        _ => {
            something_happens_on_the_disk(core, path, text, random);
            Ok(())
        }
    };
    // What cannot be done is refused, and may have told of the disk all the same.
    drop(done);
    hold_every_file(core);
    core.follows()
}

/// Every path is held, also one with no file: so nothing happens at one of which nobody tells.
fn hold_every_file(core: &HistoryCore) {
    for path in PATHS {
        hold_file(&core.workspace, &file(path)).unwrap();
    }
}

/// Another program does it.
fn something_happens_on_the_disk(core: &HistoryCore, path: &str, text: &str, random: &mut Random) {
    match random.below(4) {
        0 => core.disk.delete(path),
        1 => core.disk.write_bytes(path, &[0xff]),
        _ => core.disk.write(path, text),
    }
}

/// Each file of the change goes on from what the change before left. Only of the first one may it say that nothing is
/// known.
fn goes_on(newest: &mut BTreeMap<String, Option<String>>, one: &ReadyChange) {
    for file in &one.change.files {
        let path = file.file.to_string();
        let before = match &file.before {
            WasThere::Text(text) => Some(text.to_string()),
            WasThere::NoFile => None,
            WasThere::NotKnown => {
                assert_eq!(one.change.by, By::Nobody, "{path} in {one:?}");
                newest.get(&path).cloned().flatten()
            }
        };
        let after = file.after.as_ref().map(ToString::to_string);
        if let Some(known) = newest.insert(path, after) {
            assert_eq!(before, known, "{one:?}");
        }
    }
}
