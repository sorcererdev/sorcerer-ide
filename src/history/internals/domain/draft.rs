//! What becomes a change that is kept: the events of the workspace go in, in order, and changes come out.

use std::collections::BTreeMap;
use std::mem;
use std::time::SystemTime;

use crate::agents::WhoItIs;
use crate::kernel::hash::Version;
use crate::kernel::text::Text;
use crate::workspace::{Author, ChangeNumber, Event, FilePath, LastChange, SessionNumber};

use super::change_to_keep::{By, ChangeInLine, FileOfAChange, How, WasThere};

use super::kept_version::VersionId;

/// For each file, what the last change in line left of it, and what the person has typed since.
///
/// What a person types is one change, which stays open until something closes it: a save, the saved text itself, as after a
/// discard, or an agent that goes on from it. An agent's change is closed as it is made. What was found on the disk is one
/// change of many files, which is closed when the round of looks has ended, or by any other change that goes in line. Typed
/// text that is neither saved nor gone on from is in no change: a person can paste a password and take it out again.
///
/// For example: the person types ten keys in `src/a.rs`, an agent changes a function there, and the person saves. That is
/// two changes, the ten keys by the person and then the agent's. The save adds none, as nothing was typed after the
/// agent's.
#[derive(Debug, Default)]
pub struct Draft {
    files: BTreeMap<FilePath, FileDraft>,
    /// What this round of looks at the disk has found.
    found: Option<Found>,
    /// What came out of the event at hand.
    closed: Vec<ChangeInLine>,
    /// Which version each change brought back that is still to be told of, by the file and its number.
    brought_back: BTreeMap<(FilePath, ChangeNumber), VersionId>,
}

#[derive(Debug)]
struct FileDraft {
    /// What the last change in line left of the file, or what it was before the first.
    in_line: WasThere,
    /// The text that is on the disk. `None` for a file that was never saved.
    saved: Option<Version>,
    /// What the person has made of it since.
    typed: Option<Text>,
    /// The change that the making of the file told of already, as an event of its own may come after it.
    told_with_the_file: LastChange,
}

/// The files that one round of looks found changed, each once.
#[derive(Debug)]
struct Found {
    at: SystemTime,
    files: BTreeMap<FilePath, FileOfAChange>,
}

/// What is asked of the outside for one event: the time, and who a session is.
struct Told<'a> {
    at: SystemTime,
    who: &'a dyn Fn(SessionNumber) -> Option<WhoItIs>,
}

impl Draft {
    /// What goes in line after `event`, in order: nothing for a key, one change for a save, and two where an agent builds
    /// on what a person had typed. `who` says who a session is.
    pub fn after(
        &mut self,
        event: &Event,
        at: SystemTime,
        who: impl Fn(SessionNumber) -> Option<WhoItIs>,
    ) -> Vec<ChangeInLine> {
        self.follow(event, &Told { at, who: &who });
        mem::take(&mut self.closed)
    }

    /// The change that this round of looks found, now that it has ended.
    pub fn the_round_has_ended(&mut self) -> Option<ChangeInLine> {
        let found = self.found.take()?;
        let files = found.files.into_values().collect();
        ChangeInLine::of(files, By::Nobody, How::OnTheDisk, found.at)
    }

    /// What goes in line when the core starts with the files `held`: one change by nobody, of files that nobody knows the text
    /// before of. A file that the draft has heard of already is left out: what is held of it may be older than that.
    pub fn held_at_the_start(
        &mut self,
        held: Vec<(FilePath, Text)>,
        at: SystemTime,
    ) -> Vec<ChangeInLine> {
        let not_heard_of = |(file, _): &(FilePath, Text)| !self.files.contains_key(file);
        let files = held.into_iter().filter(not_heard_of);
        let files = files.map(|(file, text)| FileOfAChange {
            file,
            before: WasThere::NotKnown,
            after: Some(text),
        });
        let files = files.collect();
        self.close(ChangeInLine::of(files, By::Nobody, How::OnTheDisk, at));
        mem::take(&mut self.closed)
    }

    /// The change `number` of the file, which this draft was not told of yet, had `version` brought back.
    pub fn was_brought_back(&mut self, file: FilePath, number: ChangeNumber, version: VersionId) {
        self.brought_back.insert((file, number), version);
    }

    fn follow(&mut self, event: &Event, told: &Told) {
        match event {
            Event::FileChanged {
                file,
                number,
                before,
                text,
                author,
                ..
            } => {
                let brought_back = self.brought_back.remove(&(file.clone(), *number));
                if self.was_told_with_the_file(file, *number) {
                    return;
                }
                self.goes_on_from(file, before, *author);
                match brought_back {
                    Some(version) => self.comes_back(file, text, version, told),
                    None => self.is_now(file, text, *author, told),
                }
            }
            Event::FileCreated {
                file,
                text,
                last_change,
                author,
                ..
            } => {
                let made = FileDraft::made(*last_change);
                self.files.insert(file.clone(), made);
                self.is_now(file, text, *author, told);
            }
            Event::FileDeleted {
                file, text, author, ..
            } => {
                self.goes_on_from(file, text, *author);
                self.is_gone(file, *author, told);
            }
            Event::FileRenamed {
                from,
                to,
                text,
                author,
            } => {
                self.goes_on_from(from, text, *author);
                self.is_renamed(from, to, *author, told);
            }
            Event::FileSaved { file, version, .. } => self.is_saved(file, *version, told),
            Event::FileUnreadable { .. } | Event::FileSettled { .. } => {}
        }
    }

    /// Whether the change `number` was in the text that the file was made with.
    fn was_told_with_the_file(&self, file: &FilePath, number: ChangeNumber) -> bool {
        let known = self.files.get(file);
        known.is_some_and(|known| known.told_with_the_file == LastChange::Numbered(number))
    }

    /// `author` is about to change the file, which has the text `before`. A file that the draft hears of for the first time
    /// begins with it, and so does one that somebody opened again after it was away: nobody told of the text it came back
    /// with, so it is nobody's. What the disk did to a file that is known goes on from what is known.
    fn goes_on_from(&mut self, file: &FilePath, before: &Text, author: Author) {
        let is_as_known = match self.files.get(file) {
            Some(known) => author == Author::Disk || known.text() == Some(before),
            None => false,
        };
        if !is_as_known {
            let first_seen = FileDraft::first_seen(before, author);
            self.files.insert(file.clone(), first_seen);
        }
    }

    fn is_now(&mut self, file: &FilePath, text: &Text, author: Author, told: &Told) {
        if author == Author::Person {
            self.is_typed(file, text, told);
            return;
        }
        self.end_what_was_typed(file, author, told);
        self.becomes(file, Some(text), author, told);
    }

    /// Typed text that is the saved one again closes the change, which is most often none by then.
    fn is_typed(&mut self, file: &FilePath, text: &Text, told: &Told) {
        let Some(draft) = self.files.get_mut(file) else {
            return;
        };
        draft.typed = Some(text.clone());
        if draft.saved == Some(text.version()) {
            self.close_what_was_typed(file, How::Saved, told);
        }
    }

    fn is_saved(&mut self, file: &FilePath, version: Version, told: &Told) {
        self.close_what_was_typed(file, How::Saved, told);
        if let Some(draft) = self.files.get_mut(file) {
            draft.saved = Some(version);
        }
    }

    /// A file that was made and dropped, with nothing of it in line, was never there.
    fn is_gone(&mut self, file: &FilePath, author: Author, told: &Told) {
        let Some(draft) = self.files.get_mut(file) else {
            return;
        };
        if draft.in_line == WasThere::NoFile {
            draft.typed = None;
            return;
        }
        self.end_what_was_typed(file, author, told);
        self.becomes(file, None, author, told);
    }

    /// One change of two files: the old path has none, and the new one has the text in line. What the person has typed since
    /// goes along with the file, and is in no change before a save or an agent closes it there. So a rename of a new file
    /// that was never saved is no change yet.
    fn is_renamed(&mut self, from: &FilePath, to: &FilePath, author: Author, told: &Told) {
        if goes_on_from_typed_text(author) {
            self.close_what_was_typed(from, How::BuiltOn, told);
        }
        let Some(draft) = self.files.remove(from) else {
            return;
        };
        let went = FileOfAChange {
            file: from.clone(),
            before: draft.in_line.clone(),
            after: None,
        };
        let came = FileOfAChange {
            file: to.clone(),
            before: WasThere::NoFile,
            after: draft.text_in_line().cloned(),
        };
        self.files
            .insert(from.clone(), FileDraft::made(LastChange::NoneYet));
        self.files.insert(to.clone(), draft);
        self.put(vec![went, came], author, told);
    }

    /// `author` changes or deletes the file: what the person has typed in it goes in line first, or is dropped. It was not
    /// saved, so it is dropped wherever nobody goes on from it: the person deletes the file, or has given the typed text up
    /// for what is on the disk, or another program had written the same and then went on.
    fn end_what_was_typed(&mut self, file: &FilePath, author: Author, told: &Told) {
        if goes_on_from_typed_text(author) {
            self.close_what_was_typed(file, How::BuiltOn, told);
        } else if let Some(draft) = self.files.get_mut(file) {
            draft.typed = None;
        }
    }

    /// Puts what the person has typed in the file in line, if they have.
    fn close_what_was_typed(&mut self, file: &FilePath, how: How, told: &Told) {
        let Some(draft) = self.files.get_mut(file) else {
            return;
        };
        if let Some(typed) = draft.typed.take() {
            let one = draft.goes_to(file, Some(typed));
            self.close(ChangeInLine::of(vec![one], By::ThePerson, how, told.at));
        }
    }

    /// The person had `version` brought back, which made `text` of the file. It is a change of its own at once, and what
    /// they had typed before goes in line first: else the change would say that they brought that back too. The save after
    /// it has nothing more to say.
    fn comes_back(&mut self, file: &FilePath, text: &Text, version: VersionId, told: &Told) {
        self.close_what_was_typed(file, How::BuiltOn, told);
        if let Some(draft) = self.files.get_mut(file) {
            let one = draft.goes_to(file, Some(text.clone()));
            let how = How::BroughtBack(version);
            self.close(ChangeInLine::of(vec![one], By::ThePerson, how, told.at));
        }
    }

    /// Puts in line that `author` made `after` of the file, or keeps it with what else was found on the disk.
    fn becomes(&mut self, file: &FilePath, after: Option<&Text>, author: Author, told: &Told) {
        let Some(draft) = self.files.get_mut(file) else {
            return;
        };
        let one = draft.goes_to(file, after.cloned());
        if author == Author::Disk {
            draft.saved = after.map(Text::version);
            let found = self.found.get_or_insert_with(|| Found::since(told.at));
            found.add(one);
        } else {
            self.put(vec![one], author, told);
        }
    }

    fn put(&mut self, files: Vec<FileOfAChange>, author: Author, told: &Told) {
        let (by, how) = told.by_and_how(author);
        self.close(ChangeInLine::of(files, by, how, told.at));
    }

    /// What was found on the disk before it goes first.
    fn close(&mut self, change: Option<ChangeInLine>) {
        if let Some(change) = change {
            let found_before = self.the_round_has_ended();
            self.closed.extend(found_before);
            self.closed.push(change);
        }
    }
}

/// Whether `author` builds on what the person has typed and not saved. Only an agent does: it read the file as it was held,
/// so its change is made to that text.
fn goes_on_from_typed_text(author: Author) -> bool {
    matches!(author, Author::Session(_))
}

impl FileDraft {
    /// A file that the draft hears of for the first time, by a change of `author` to the text `before`. The workspace holds
    /// a file that is not there with an empty text: so where the disk changes an empty one, nobody knows whether it was
    /// there.
    fn first_seen(before: &Text, author: Author) -> FileDraft {
        let is_known = author != Author::Disk || !before.is_empty();
        FileDraft {
            in_line: match is_known {
                true => WasThere::Text(before.clone()),
                false => WasThere::NotKnown,
            },
            saved: Some(before.version()),
            typed: None,
            told_with_the_file: LastChange::NoneYet,
        }
    }

    /// A path with no file, at which one is made whose text holds the change `last_change`.
    fn made(last_change: LastChange) -> FileDraft {
        FileDraft {
            in_line: WasThere::NoFile,
            saved: None,
            typed: None,
            told_with_the_file: last_change,
        }
    }

    /// The text of the file as far as it was told, `None` where there is no file.
    fn text(&self) -> Option<&Text> {
        self.typed.as_ref().or(self.text_in_line())
    }

    /// The text that the last change in line left, `None` where it left no file or nobody knows.
    fn text_in_line(&self) -> Option<&Text> {
        match &self.in_line {
            WasThere::Text(text) => Some(text),
            WasThere::NoFile | WasThere::NotKnown => None,
        }
    }

    /// The file going to `after`, from what the last change in line left of it.
    fn goes_to(&mut self, file: &FilePath, after: Option<Text>) -> FileOfAChange {
        let now_in_line = after.clone().map_or(WasThere::NoFile, WasThere::Text);
        FileOfAChange {
            file: file.clone(),
            before: mem::replace(&mut self.in_line, now_in_line),
            after,
        }
    }
}

impl Found {
    fn since(at: SystemTime) -> Found {
        Found {
            at,
            files: BTreeMap::new(),
        }
    }

    /// A file that is found twice in a round goes from what it was first to what it is last.
    fn add(&mut self, one: FileOfAChange) {
        match self.files.get_mut(&one.file) {
            Some(known) => known.after = one.after,
            None => {
                self.files.insert(one.file.clone(), one);
            }
        }
    }
}

impl Told<'_> {
    fn by_and_how(&self, author: Author) -> (By, How) {
        let agent = match author {
            Author::Person => return (By::ThePerson, How::Saved),
            Author::Disk => None,
            Author::Session(number) => (self.who)(number),
        };
        match agent {
            Some(agent) => (By::Agent(agent), How::ByAnAgent),
            None => (By::Nobody, How::OnTheDisk),
        }
    }
}
