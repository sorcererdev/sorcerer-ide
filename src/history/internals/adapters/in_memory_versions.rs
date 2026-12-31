//! The in-memory versions: the double of the version store port.

use std::sync::{Mutex, MutexGuard, PoisonError};

use crate::history::internals::domain::change_to_keep::{
    By, FileOfAChange, How, ReadyChange, WasThere,
};
use crate::history::internals::domain::not_kept::NotKept;
use crate::history::internals::ports::version_store::VersionStore;
use crate::workspace::FilePath;

/// Keeps the changes in the order they came. It refuses what the real store refuses, and has the trouble that a test gives
/// it.
#[derive(Debug, Default)]
pub struct InMemoryVersions {
    state: Mutex<Held>,
}

#[derive(Debug, Default)]
struct Held {
    /// Each change that was handed in, also when it was not kept.
    tried: Vec<ReadyChange>,
    kept: Vec<ReadyChange>,
    trouble: Trouble,
    /// A change of this file is refused, whatever it is.
    refused: Option<String>,
    /// A change of this file ends in a panic.
    panics_at: Option<String>,
    /// How often it was read back, also where that was refused.
    reads_tried: usize,
    /// The last of those reads that is not refused, where the test has one be the last.
    readable_until: Option<usize>,
}

/// What is wrong with the store.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Trouble {
    #[default]
    None,
    IsInUse,
    IsFull,
    IsOfANewerFormat,
}

impl InMemoryVersions {
    pub fn has(&self, trouble: Trouble) {
        self.locked().trouble = trouble;
    }

    pub fn refuse(&self, file: &str) {
        self.locked().refused = Some(file.to_string());
    }

    pub fn panic_at(&self, file: &str) {
        self.locked().panics_at = Some(file.to_string());
    }

    pub fn kept(&self) -> Vec<ReadyChange> {
        self.locked().kept.clone()
    }

    pub fn tried(&self) -> Vec<ReadyChange> {
        self.locked().tried.clone()
    }

    /// The changes that are kept, for who reads them back, or the trouble that the store has.
    pub fn readable(&self) -> Result<Vec<ReadyChange>, NotKept> {
        let mut held = self.locked();
        held.reads_tried += 1;
        if held
            .readable_until
            .is_some_and(|last| held.reads_tried > last)
        {
            refuse_in_trouble(Trouble::IsInUse)?;
        }
        refuse_in_trouble(held.trouble)?;
        Ok(held.kept.clone())
    }

    pub fn is_in_use_after_reads(&self, times: usize) {
        let mut held = self.locked();
        held.readable_until = Some(held.reads_tried + times);
    }

    pub fn reads_tried(&self) -> usize {
        self.locked().reads_tried
    }

    fn locked(&self) -> MutexGuard<'_, Held> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl VersionStore for InMemoryVersions {
    fn keep(&self, change: &ReadyChange) -> Result<(), NotKept> {
        let mut held = self.locked();
        held.tried.push(change.clone());
        if names(change, held.panics_at.as_ref()) {
            panic!("the test has the store panic here");
        }
        refuse_in_trouble(held.trouble)?;
        refuse_what_does_not_fit(change)?;
        if names(change, held.refused.as_ref()) {
            return Err(refused("the test has it refused"));
        }
        match held.kept.iter().find(|kept| kept.id == change.id) {
            Some(kept) if kept == change => Ok(()),
            Some(_) => Err(refused("another change has this id")),
            None => {
                held.kept.push(change.clone());
                Ok(())
            }
        }
    }
    fn has(&self, file: &FilePath) -> Result<bool, NotKept> {
        let held = self.locked();
        refuse_in_trouble(held.trouble)?;
        let of_all = held.kept.iter().flat_map(|kept| &kept.change.files);
        let last = of_all.filter(|one| one.file == *file).last();
        Ok(last.is_some_and(|one| one.after.is_some()))
    }
}

fn names(change: &ReadyChange, file: Option<&String>) -> bool {
    let mut files = change.change.files.iter();
    file.is_some_and(|file| files.any(|one| one.file.as_str() == file))
}

fn refuse_in_trouble(trouble: Trouble) -> Result<(), NotKept> {
    let again = |why: &str| {
        let why = why.to_string();
        Err(NotKept::TryAgain { why })
    };
    match trouble {
        Trouble::None => Ok(()),
        Trouble::IsInUse => again("another program has it in use"),
        Trouble::IsFull => again("the disk is full"),
        Trouble::IsOfANewerFormat => Err(NotKept::NoStore {
            why: "a newer version of the editor wrote it".to_string(),
        }),
    }
}

/// As the real store does: who made a change and how have to fit, and a file goes only from what was there.
fn refuse_what_does_not_fit(ready: &ReadyChange) -> Result<(), NotKept> {
    let change = &ready.change;
    let fits = match change.by {
        By::ThePerson => !matches!(change.how, How::ByAnAgent | How::OnTheDisk),
        By::Agent(_) => change.how == How::ByAnAgent,
        By::Nobody => change.how == How::OnTheDisk,
    };
    let has_its_person = ready.person.is_some() == (change.by != By::Nobody);
    if !fits || !has_its_person {
        return Err(refused("who made it and how do not fit"));
    }
    let goes_from_nothing_known =
        |one: &FileOfAChange| one.before == WasThere::NotKnown && one.after.is_none();
    if change.files.is_empty() || change.files.iter().any(goes_from_nothing_known) {
        return Err(refused("nothing is said of a file"));
    }
    Ok(())
}

fn refused(why: &str) -> NotKept {
    NotKept::Refused {
        why: why.to_string(),
    }
}
