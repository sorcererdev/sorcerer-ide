//! What is in the record of a repository, read by Leyline itself: so no fault of the editor's own code can hide what it
//! wrote. This is the one file of the tests that names Leyline.

use std::path::Path;

use sorcerer_leyline_record::{
    Author, Cause, KeptStep, Known, LocalRecord, Note, RecordId, Records, Stored,
};

pub struct KeptRecord {
    record: LocalRecord,
}

impl KeptRecord {
    /// The record in `histories` of the repository at `root`, which must have one.
    pub fn of(histories: &Path, root: &Path) -> KeptRecord {
        assert!(id_of(histories, root).is_some(), "there is no record");
        let records = Records::in_folder(histories.to_path_buf());
        KeptRecord {
            record: records.open(root).unwrap(),
        }
    }

    /// The versions of the file at `path`, the oldest first, each as `src/a.txt: Ann saved "one"`. Those of a file that is
    /// gone end with `src/a.txt: Ann saved none`. Empty for a file that the record never had.
    pub fn versions(&self, path: &str) -> Vec<String> {
        let steps = self.steps(path);
        steps.iter().rev().map(|kept| self.said(kept)).collect()
    }

    /// The bytes that the file has now, as this working tree has it.
    pub fn newest(&self, path: &str) -> Vec<u8> {
        self.bytes(&self.record.definition_at(path, "").unwrap().unwrap())
    }

    /// The names of the sessions of the agents that made versions of the file, the newest first.
    pub fn sessions(&self, path: &str) -> Vec<String> {
        let steps = self.steps(path);
        let notes = steps.iter().flat_map(|kept| &kept.notes);
        let sessions = notes.filter_map(|note| match self.author(note) {
            Author::Agent { session, .. } => Some(session),
            Author::Person(_) | Author::Unknown => None,
        });
        sessions.collect()
    }

    /// The newest first.
    fn steps(&self, path: &str) -> Vec<KeptStep> {
        let file = self.record.definition_at(path, "").unwrap();
        let gone = || {
            let gone = self.record.deleted_at(path).unwrap();
            gone.into_iter()
                .find(|kept| kept.step.place.name.is_empty())
        };
        let Some(last) = file.or_else(gone) else {
            return Vec::new();
        };
        self.record.history(&last.definition, 1_000).unwrap()
    }

    fn said(&self, kept: &KeptStep) -> String {
        let text = match kept.step.text {
            Some(_) => format!("{:?}", String::from_utf8(self.bytes(kept)).unwrap()),
            None => "none".to_string(),
        };
        let notes: Vec<String> = kept.notes.iter().map(|note| self.noted(note)).collect();
        format!("{}: {} {text}", kept.step.place.path, notes.join(" and "))
    }

    fn noted(&self, note: &Note) -> String {
        let who = match self.author(note) {
            Author::Person(person) => person.name,
            Author::Agent {
                name, worked_for, ..
            } => format!("{name} for {}", worked_for.name),
            Author::Unknown => "nobody".to_string(),
        };
        let how = match note.cause {
            Cause::Saved => "saved",
            Cause::ByAnAgent => "changed",
            Cause::PointedAt => "was built on",
            Cause::BroughtBack(_) => "brought back",
            Cause::FromTheDisk => "on the disk",
            Cause::FirstSeen => "first seen",
            ref other => panic!("{other:?}"),
        };
        format!("{who} {how}")
    }

    fn author(&self, note: &Note) -> Author {
        self.record.author(&note.author).unwrap().unwrap()
    }

    fn bytes(&self, kept: &KeptStep) -> Vec<u8> {
        match self.record.text(&kept.step.text.unwrap()).unwrap() {
            Stored::Bytes(bytes) => bytes,
            other => panic!("{other:?}"),
        }
    }
}

/// Which record is that of the repository at `root`, `None` for no record yet. It changes nothing.
pub fn id_of(histories: &Path, root: &Path) -> Option<RecordId> {
    let records = Records::in_folder(histories.to_path_buf());
    match records.of_project(root).unwrap() {
        Known::This(id) => Some(id),
        Known::New { .. } => None,
    }
}
