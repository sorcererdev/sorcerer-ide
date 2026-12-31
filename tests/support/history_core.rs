//! The history over a workspace in memory, and what a person, agents and other programs do to its files.

use std::path::Path;
use std::sync::Arc;

use sorcerer_ide::agents::commands::name_client::{NameClientRequest, name_client};
use sorcerer_ide::agents::commands::open_session::{OpenSessionRequest, open_session};
use sorcerer_ide::agents::main::Agents;
use sorcerer_ide::agents::{Client, Grant};
use sorcerer_ide::documents::main::Documents;
use sorcerer_ide::history::commands::end_the_round::end_the_round;
use sorcerer_ide::history::commands::follow_changes::follow_changes;
use sorcerer_ide::history::commands::record_the_next::{Recorded, record_the_next};
use sorcerer_ide::history::main::{History, TestPerson, TestVersions};
use sorcerer_ide::history::{By, FileOfAChange, How, ReadyChange, WasThere};
use sorcerer_ide::kernel::hex_start::HexStart;
use sorcerer_ide::platform::ports::clock::Clock;
use sorcerer_ide::workspace::commands::create_file::{CreateFileRequest, create_file};
use sorcerer_ide::workspace::commands::delete_file::{DeleteFileRequest, delete_file};
use sorcerer_ide::workspace::commands::discard_edits::{DiscardEditsRequest, discard_edits};
use sorcerer_ide::workspace::commands::edit_text::{EditTextRequest, edit_text};
use sorcerer_ide::workspace::commands::rename_file::{RenameFileRequest, rename_file};
use sorcerer_ide::workspace::commands::save_file::{SaveFileRequest, save_file};
use sorcerer_ide::workspace::commands::take_back::{TakeBackRequest, TypedEdit, take_back};
use sorcerer_ide::workspace::commands::take_in_from_disk::{MoreWaits, take_in_from_disk};
use sorcerer_ide::workspace::main::{Announced, TestDisk, Workspace};
use sorcerer_ide::workspace::queries::file_text::file_text;
use sorcerer_ide::workspace::{Author, Event, FilePath, Refusal, TextEdit, TimeOfTheVersion};

use super::fixed_clock::held;
use super::lines_of_nodes::{NodesRequest, nodes};
use super::moved_clock::MovedClock;

pub const PERSON: Author = Author::Person;

/// What each does is followed at once, as the thread that joins the features does it.
pub struct HistoryCore {
    pub workspace: Arc<Workspace>,
    pub disk: TestDisk,
    pub announced: Announced,
    pub agents: Arc<Agents>,
    pub documents: Arc<Documents>,
    /// It stands at 1,000 seconds.
    pub clock: Arc<MovedClock>,
    pub history: Arc<History>,
    pub versions: TestVersions,
    pub person: TestPerson,
}

impl HistoryCore {
    /// With these files on the disk, each with its text, and none of them open.
    pub fn over(files: &[(&str, &str)]) -> HistoryCore {
        HistoryCore::with(files, History::in_memory)
    }

    /// The same with the real store, in the folder `histories` and for the repository at `root`, which is there for nothing
    /// else: the files are in memory. `versions` stays empty.
    pub fn over_a_record(files: &[(&str, &str)], histories: &Path, root: &Path) -> HistoryCore {
        HistoryCore::with(files, |workspace, agents, documents, clock| {
            let (history, person) =
                History::keeping_in(histories, root, workspace, agents, documents, clock);
            (history, TestVersions::default(), person)
        })
    }

    fn with(
        files: &[(&str, &str)],
        build: impl FnOnce(
            Arc<Workspace>,
            Arc<Agents>,
            Arc<Documents>,
            Arc<dyn Clock>,
        ) -> (History, TestVersions, TestPerson),
    ) -> HistoryCore {
        let (workspace, disk, announced) = Workspace::in_memory_announcing();
        for (path, text) in files {
            disk.write(path, text);
        }
        let workspace = Arc::new(workspace);
        let clock = Arc::new(MovedClock::at_seconds(1_000));
        let agents = Arc::new(Agents::in_memory(Arc::clone(&clock) as Arc<dyn Clock>));
        let documents = Arc::new(Documents::in_memory(Arc::clone(&workspace)));
        let (history, versions, person) = build(
            Arc::clone(&workspace),
            Arc::clone(&agents),
            Arc::clone(&documents),
            Arc::clone(&clock) as Arc<dyn Clock>,
        );
        HistoryCore {
            workspace,
            disk,
            announced,
            agents,
            documents,
            clock,
            history: Arc::new(history),
            versions,
            person,
        }
    }

    /// A new session of the program `claude-code`.
    pub fn agent(&self) -> Author {
        let may_call = Grant::default();
        let session = open_session(&self.agents, &OpenSessionRequest { may_call });
        let client = Client::cleaned("claude-code", "2.1");
        name_client(&self.agents, &NameClientRequest { session, client });
        Author::Session(session)
    }

    /// `author` makes `text` of the whole file, and gives the edit, to be taken back.
    pub fn writes(&self, author: Author, path: &str, text: &str) -> TypedEdit {
        let edit = self.tries_to_write(author, path, text).unwrap();
        self.follows();
        edit
    }

    pub fn undoes(&self, edit: TypedEdit) {
        let request = TakeBackRequest {
            edits: vec![edit],
            author: PERSON,
        };
        take_back(&self.workspace, &request).unwrap();
        self.follows();
    }

    pub fn makes(&self, author: Author, path: &str, text: &str) {
        self.tries_to_make(author, path, text).unwrap();
        self.follows();
    }

    /// The person saves the file.
    pub fn saves(&self, path: &str) {
        self.tries_to_save(path).unwrap();
        self.follows();
    }

    pub fn discards(&self, path: &str) {
        self.tries_to_discard(path).unwrap();
        self.follows();
    }

    pub fn renames(&self, author: Author, from: &str, to: &str) {
        self.tries_to_rename(author, from, to).unwrap();
        self.follows();
    }

    pub fn deletes(&self, author: Author, path: &str) {
        self.tries_to_delete(author, path).unwrap();
        self.follows();
    }

    /// Every held file is looked at on the disk, and the round goes on. Gives the events of that.
    pub fn looks(&self) -> Vec<Event> {
        self.disk.tell_something_changed();
        while take_in_from_disk(&self.workspace) == Ok(MoreWaits::Yes) {}
        self.follows()
    }

    pub fn looks_and_ends_the_round(&self) -> Vec<Event> {
        let events = self.looks();
        end_the_round(&self.history);
        events
    }

    /// The history follows what was announced, and what that was is given.
    pub fn follows(&self) -> Vec<Event> {
        let events = self.announced.take();
        follow_changes(&self.history, &events);
        events
    }

    /// Tries `times` changes, and gives what became of each.
    pub fn records(&self, times: usize) -> Vec<Recorded> {
        (0..times).map(|_| record_the_next(&self.history)).collect()
    }

    /// Has the whole line kept, and gives all that is kept, each change as `said` writes it.
    pub fn kept(&self) -> Vec<String> {
        self.has_the_line_kept();
        self.versions.kept().iter().map(said).collect()
    }

    pub fn has_the_line_kept(&self) {
        loop {
            match record_the_next(&self.history) {
                Recorded::NothingInLine => break,
                Recorded::Done => {}
                other => panic!("{other:?}"),
            }
        }
    }

    pub fn text(&self, path: &str) -> String {
        file_text(&self.workspace, &file(path)).unwrap().text
    }

    pub fn tries_to_write(
        &self,
        author: Author,
        path: &str,
        text: &str,
    ) -> Result<TypedEdit, Refusal> {
        let now = file_text(&self.workspace, &file(path))?;
        let edit = TextEdit {
            file: file(path),
            version: HexStart::parse(&now.version.to_string()).unwrap(),
            time: TimeOfTheVersion::Latest,
            range: 0..now.text.len(),
            text: text.to_string(),
        };
        let edits = vec![edit];
        let edited = edit_text(&self.workspace, &EditTextRequest { edits, author })?;
        Ok(TypedEdit {
            file: file(path),
            number: edited.files[0].number,
        })
    }

    pub fn tries_to_make(&self, author: Author, path: &str, text: &str) -> Result<(), Refusal> {
        let request = CreateFileRequest {
            file: file(path),
            text: text.to_string(),
            author,
        };
        create_file(&self.workspace, &request).map(drop)
    }

    pub fn tries_to_save(&self, path: &str) -> Result<(), Refusal> {
        let request = SaveFileRequest {
            file: Some(file(path)),
            author: PERSON,
        };
        save_file(&self.workspace, &request).map(drop)
    }

    pub fn tries_to_discard(&self, path: &str) -> Result<(), Refusal> {
        let request = DiscardEditsRequest {
            file: file(path),
            author: PERSON,
        };
        discard_edits(&self.workspace, &request).map(drop)
    }

    pub fn tries_to_rename(&self, author: Author, from: &str, to: &str) -> Result<(), Refusal> {
        let request = RenameFileRequest {
            file: file(from),
            to: file(to),
            author,
        };
        rename_file(&self.workspace, &request).map(drop)
    }

    pub fn tries_to_delete(&self, author: Author, path: &str) -> Result<(), Refusal> {
        let own_node = NodesRequest {
            file: file(path),
            kind: Some("file".to_string()),
            lines: None,
        };
        let own_node = nodes(&self.workspace, &own_node)?.remove(0);
        let request = DeleteFileRequest {
            file: file(path),
            node: held(own_node.id),
            author,
        };
        delete_file(&self.workspace, &request).map(drop)
    }
}

pub fn file(path: &str) -> FilePath {
    FilePath::new(path).unwrap()
}

/// `Ann saved: a.txt "one" -> "two"`, with every file of the change after the colon. A file that is not there is `none`,
/// and what nobody knows is `?`.
pub fn said(ready: &ReadyChange) -> String {
    let person = ready.person.as_ref().map(|person| person.name.as_str());
    let who = match (&ready.change.by, person) {
        (By::ThePerson, Some(person)) => person.to_string(),
        (By::Agent(agent), Some(person)) => format!("{} for {person}", agent.program),
        (By::Nobody, None) => "nobody".to_string(),
        (by, person) => panic!("{by:?} with the person {person:?}"),
    };
    let how = match ready.change.how {
        How::Saved => "saved",
        How::BuiltOn => "was built on",
        How::BroughtBack(_) => "brought back",
        How::ByAnAgent => "changed",
        How::OnTheDisk => "on the disk",
    };
    let files: Vec<String> = ready.change.files.iter().map(file_said).collect();
    format!("{who} {how}: {}", files.join(", "))
}

fn file_said(one: &FileOfAChange) -> String {
    let before = match &one.before {
        WasThere::Text(text) => format!("{:?}", text.to_string()),
        WasThere::NoFile => "none".to_string(),
        WasThere::NotKnown => "?".to_string(),
    };
    let after = one.after.as_ref();
    let after = after.map_or("none".to_string(), |text| format!("{:?}", text.to_string()));
    format!("{} {before} -> {after}", one.file)
}
