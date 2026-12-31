//! The JSON review store adapter: the review store port of the review feature, as the running core uses it.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::{Duration, SystemTime};

use serde::{Deserialize, Serialize};

use crate::kernel::text::Text;
use crate::platform::adapters::store_file::{StoreFile, StoreKind, report};
use crate::review::internals::domain::agent::{AgentNow, AgentSeen};
use crate::review::internals::domain::file_hunks::FileHunks;
use crate::review::internals::domain::file_mark::{DeletedFile, FileMarks, ItsPath, Renamed};
use crate::review::internals::domain::hunk::{HeldHunk, HunkNumber};
use crate::review::internals::domain::kept_review::{KeptPath, KeptReview};
use crate::review::internals::ports::review_store::ReviewStore;
use crate::workspace::{FilePath, SessionNumber};

/// Any change of the shape below needs the next format here, one more field too (see `StoreKind`).
const KIND: StoreKind = StoreKind {
    file: "review",
    what: "changes to review",
    format: 1,
    oldest_format_read: 1,
};

/// What is to review in one JSON file, `sorcerer-ide/review.json` in the Git folder of the working tree. Where there is
/// no Git folder nothing is kept.
///
/// The hunks of a file are lines of one text, and the file may have another by the next start. So that text is kept
/// beside the JSON file, in a file with its version in its name, such as `review.5613ed51….text`. It is written before
/// the JSON names it, and removed once the JSON names it no more.
///
/// Only one core at a time reads and writes it (see `StoreFile`).
#[derive(Debug)]
pub struct JsonReviewStore {
    root: PathBuf,
    now: Mutex<Now>,
}

/// What this store knows of its file. As it is by default, nothing is written.
#[derive(Debug, Default)]
struct Now {
    /// The file to write. `None` before the store is read, and when `StoreFile` gives none to write.
    file: Option<StoreFile>,
    last_written: Option<KeptReview>,
    /// The names of the texts that the file names.
    texts: BTreeSet<String>,
}

impl JsonReviewStore {
    /// The store of the repository at `root`. Nothing is looked at before the store is read.
    pub fn of_the_repository_at(root: &Path) -> JsonReviewStore {
        JsonReviewStore {
            root: root.to_path_buf(),
            now: Mutex::default(),
        }
    }

    fn now(&self) -> MutexGuard<'_, Now> {
        // A poisoned lock is taken over: what it guards is only changed once a write has ended.
        self.now.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl ReviewStore for JsonReviewStore {
    fn kept(&self) -> Option<KeptReview> {
        let file = StoreFile::of_the_repository_at(&self.root, KIND)?;
        let texts = KeptTexts {
            folder: file.folder().to_path_buf(),
            root: self.root.clone(),
        };
        let (file, read) = file.read(|json: JsonReview| {
            let names = json.names_of_the_texts();
            Ok((json.kept(&texts)?, names))
        });
        let (review, texts) = read.unzip();
        *self.now() = Now {
            file,
            last_written: review.clone(),
            texts: texts.unwrap_or_default(),
        };
        review
    }

    fn keep(&self, review: &KeptReview) {
        let mut now = self.now();
        let now = &mut *now;
        let Some(file) = &mut now.file else {
            return;
        };
        if !review.is_worth_a_write_after(now.last_written.as_ref()) {
            return;
        }
        let texts = texts_of(review);
        let is_new = |(name, _): &(&String, &Text)| !now.texts.contains(*name);
        let new = texts.iter().filter(is_new);
        let new: Vec<(String, Vec<u8>)> = new
            .map(|(name, text)| (name.clone(), text.to_string().into_bytes()))
            .collect();
        if file.write(&new, &json_of(review)).is_ok() {
            let names: BTreeSet<String> = texts.into_keys().collect();
            remove(file.folder(), now.texts.difference(&names));
            now.texts = names;
            now.last_written = Some(review.clone());
        }
    }
}

/// Every text that `review` has lines of, by the name of its file.
fn texts_of(review: &KeptReview) -> BTreeMap<String, Text> {
    let hunks = review.paths.values().flat_map(|path| {
        let deleted = path.deleted.iter().map(|deleted| &deleted.hunks);
        path.hunks.iter().chain(deleted)
    });
    hunks
        .map(|hunks| (name_of_the_text(&version_of(hunks)), hunks.text().clone()))
        .collect()
}

fn name_of_the_text(version: &str) -> String {
    format!("review.{version}.text")
}

fn version_of(hunks: &FileHunks) -> String {
    hunks.text().version().to_string()
}

/// Removes the texts `names` in `folder`. One that stays behind harms nothing.
fn remove<'a>(folder: &Path, names: impl Iterator<Item = &'a String>) {
    for name in names {
        let _ = std::fs::remove_file(folder.join(name));
    }
}

/// Where the texts of the hunks are.
struct KeptTexts {
    /// The folder of the store.
    folder: PathBuf,
    /// The working tree.
    root: PathBuf,
}

impl KeptTexts {
    /// The text of `version`, or what is wrong with it.
    fn read(&self, version: &str) -> Result<Text, String> {
        let file = self.folder.join(name_of_the_text(version));
        let text = std::fs::read_to_string(file).map_err(|error| error.to_string())?;
        let text = Text::new(&text);
        if text.version().to_string() == version {
            Ok(text)
        } else {
            Err("it was changed since".to_string())
        }
    }

    /// The text of `version` that `file` had. When it cannot be read that is said, and the text is the one that the file
    /// has now, or none: its hunks are listed all the same, at the lines where they were.
    fn read_or_now(&self, file: &FilePath, version: &str) -> Text {
        self.read(version).unwrap_or_else(|reason| {
            report(&text_not_read_text(file, &reason));
            let now = std::fs::read_to_string(self.root.join(file.as_str()));
            Text::new(&now.unwrap_or_default())
        })
    }
}

fn text_not_read_text(file: &FilePath, reason: &str) -> String {
    format!(
        "the kept text of {file} could not be read: {reason}. What is to review there is listed at the lines \
         where it was, which may be others by now."
    )
}

fn deleted_text_not_read_text(file: &FilePath, reason: &str) -> String {
    format!(
        "the kept text of {file}, which an agent deleted, could not be read: {reason}. The file is not listed \
         any more, as nothing is left to bring back."
    )
}

// The shape of the file. A name that is not known is a fault, as it would be gone after the next write.

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct JsonReview {
    format: u64,
    run: u64,
    agents: Vec<JsonAgent>,
    files: Vec<JsonFile>,
    deleted: Vec<JsonDeleted>,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct JsonAgent {
    agent: JsonSeen,
    client: Option<String>,
    /// Milliseconds since 1970.
    first_change: u64,
}

#[derive(Clone, Copy, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct JsonSeen {
    run: u64,
    session: u64,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct JsonFile {
    file: String,
    lines: Option<JsonLines>,
    marks: JsonMarks,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct JsonDeleted {
    file: String,
    by: JsonSeen,
    is_path_taken: bool,
    lines: JsonLines,
    marks: JsonMarks,
}

/// The hunks of a text.
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct JsonLines {
    /// The version of the text.
    text: String,
    hunks: Vec<JsonHunk>,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct JsonHunk {
    number: u64,
    first_line: usize,
    new_lines: usize,
    old: Vec<String>,
    by: Vec<JsonSeen>,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct JsonMarks {
    made: Option<JsonSeen>,
    renamed: Option<JsonRenamed>,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct JsonRenamed {
    from: String,
    by: Vec<JsonSeen>,
}

fn json_of(review: &KeptReview) -> Vec<u8> {
    let deleted = review.paths.values().flat_map(|path| &path.deleted);
    let is_there = |path: &&KeptPath| path.hunks.is_some() || path.marks != FileMarks::default();
    let files = review.paths.iter().filter(|(_, path)| is_there(path));
    let json = JsonReview {
        format: KIND.format,
        run: review.run,
        agents: review.agents.iter().map(JsonAgent::of).collect(),
        files: files.map(|(file, path)| JsonFile::of(file, path)).collect(),
        deleted: deleted.map(JsonDeleted::of).collect(),
    };
    serde_json::to_vec(&json).expect("names, numbers and lists are always JSON")
}

impl JsonReview {
    fn names_of_the_texts(&self) -> BTreeSet<String> {
        let there = self.files.iter().filter_map(|file| file.lines.as_ref());
        let deleted = self.deleted.iter().map(|deleted| &deleted.lines);
        let names = there.chain(deleted);
        names.map(|lines| name_of_the_text(&lines.text)).collect()
    }

    /// The review that this says, with the texts of its hunks, or what is wrong with it.
    fn kept(self, texts: &KeptTexts) -> Result<KeptReview, String> {
        let agents = self.agents.into_iter().map(JsonAgent::kept);
        let mut paths: BTreeMap<FilePath, KeptPath> = BTreeMap::new();
        for json in self.files {
            let (file, path) = json.kept(texts)?;
            if paths.insert(file.clone(), path).is_some() {
                return Err(format!("{file} is there twice"));
            }
        }
        for json in self.deleted {
            let (file, deleted) = json.kept(texts)?;
            paths.entry(file).or_default().deleted.extend(deleted);
        }
        Ok(KeptReview {
            run: self.run,
            agents: agents.collect::<Result<_, _>>()?,
            paths,
        })
    }
}

impl JsonFile {
    fn of(file: &FilePath, path: &KeptPath) -> JsonFile {
        JsonFile {
            file: file.to_string(),
            lines: path.hunks.as_ref().map(JsonLines::of),
            marks: JsonMarks::of(&path.marks),
        }
    }

    fn kept(self, texts: &KeptTexts) -> Result<(FilePath, KeptPath), String> {
        let file = path_of(&self.file)?;
        let hunks = self.lines.map(|lines| {
            let hunks = hunks_of(lines.hunks)?;
            let text = texts.read_or_now(&file, &lines.text);
            Ok::<_, String>(FileHunks::kept(text, hunks))
        });
        let path = KeptPath {
            hunks: hunks.transpose()?,
            marks: self.marks.kept()?,
            deleted: Vec::new(),
        };
        Ok((file, path))
    }
}

impl JsonDeleted {
    fn of(deleted: &DeletedFile) -> JsonDeleted {
        JsonDeleted {
            file: deleted.file.to_string(),
            by: JsonSeen::of(&deleted.by),
            is_path_taken: deleted.path == ItsPath::Taken,
            lines: JsonLines::of(&deleted.hunks),
            marks: JsonMarks::of(&deleted.marks),
        }
    }

    /// The deleted file, if its text can still be read. When it cannot, that is said.
    fn kept(self, texts: &KeptTexts) -> Result<(FilePath, Option<DeletedFile>), String> {
        let file = path_of(&self.file)?;
        let (by, marks) = (self.by.kept()?, self.marks.kept()?);
        let hunks = hunks_of(self.lines.hunks)?;
        let path = if self.is_path_taken {
            ItsPath::Taken
        } else {
            ItsPath::Free
        };
        let text = texts.read(&self.lines.text).inspect_err(|reason| {
            report(&deleted_text_not_read_text(&file, reason));
        });
        let deleted = text.ok().map(|text| DeletedFile {
            file: file.clone(),
            by,
            hunks: FileHunks::kept(text, hunks),
            marks,
            path,
        });
        Ok((file, deleted))
    }
}

impl JsonLines {
    fn of(hunks: &FileHunks) -> JsonLines {
        JsonLines {
            text: version_of(hunks),
            hunks: hunks.held().iter().map(JsonHunk::of).collect(),
        }
    }
}

impl JsonHunk {
    fn of(hunk: &HeldHunk) -> JsonHunk {
        JsonHunk {
            number: hunk.number.0,
            first_line: hunk.first_line,
            new_lines: hunk.new_lines,
            old: hunk.old.to_vec(),
            by: hunk.by.iter().map(JsonSeen::of).collect(),
        }
    }

    fn kept(self) -> Result<HeldHunk, String> {
        Ok(HeldHunk {
            number: HunkNumber(self.number),
            first_line: self.first_line,
            new_lines: self.new_lines,
            old: self.old.into(),
            by: agents_of(self.by)?,
        })
    }
}

impl JsonMarks {
    fn of(marks: &FileMarks) -> JsonMarks {
        JsonMarks {
            made: marks.made.as_ref().map(JsonSeen::of),
            renamed: marks.renamed.as_ref().map(|renamed| JsonRenamed {
                from: renamed.from.to_string(),
                by: renamed.by.iter().map(JsonSeen::of).collect(),
            }),
        }
    }

    fn kept(self) -> Result<FileMarks, String> {
        let renamed = self.renamed.map(|renamed| {
            Ok::<_, String>(Renamed {
                from: path_of(&renamed.from)?,
                by: agents_of(renamed.by)?,
            })
        });
        Ok(FileMarks {
            made: self.made.map(JsonSeen::kept).transpose()?,
            renamed: renamed.transpose()?,
        })
    }
}

impl JsonAgent {
    fn of(agent: &AgentNow) -> JsonAgent {
        let since = agent.first_change.duration_since(SystemTime::UNIX_EPOCH);
        let milliseconds = since.unwrap_or_default().as_millis();
        JsonAgent {
            agent: JsonSeen::of(&agent.agent),
            client: agent.client.clone(),
            first_change: u64::try_from(milliseconds).unwrap_or(u64::MAX),
        }
    }

    fn kept(self) -> Result<AgentNow, String> {
        let since = Duration::from_millis(self.first_change);
        Ok(AgentNow {
            agent: self.agent.kept()?,
            client: self.client,
            first_change: SystemTime::UNIX_EPOCH
                .checked_add(since)
                .ok_or("an agent's first change is at no time")?,
        })
    }
}

impl JsonSeen {
    fn of(agent: &AgentSeen) -> JsonSeen {
        JsonSeen {
            run: agent.run,
            session: agent.session.get(),
        }
    }

    fn kept(self) -> Result<AgentSeen, String> {
        let session = SessionNumber::of(self.session).ok_or("there is no session 0")?;
        Ok(AgentSeen {
            run: self.run,
            session,
        })
    }
}

fn path_of(path: &str) -> Result<FilePath, String> {
    FilePath::new(path).map_err(|_| format!("`{path}` is not a path in the repository"))
}

fn hunks_of(hunks: Vec<JsonHunk>) -> Result<Vec<HeldHunk>, String> {
    hunks.into_iter().map(JsonHunk::kept).collect()
}

fn agents_of(agents: Vec<JsonSeen>) -> Result<BTreeSet<AgentSeen>, String> {
    agents.into_iter().map(JsonSeen::kept).collect()
}
