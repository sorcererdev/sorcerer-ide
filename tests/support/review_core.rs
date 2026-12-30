//! The review over a workspace in memory, and what agents, a person and the disk do to its files, for the tests of what is
//! to review.

use std::ops::Range;
use std::path::Path;
use std::sync::Arc;

use sorcerer_ide::agents::commands::name_client::{NameClientRequest, name_client};
use sorcerer_ide::agents::commands::open_session::{OpenSessionRequest, open_session};
use sorcerer_ide::agents::main::Agents;
use sorcerer_ide::agents::{Client, Grant};
use sorcerer_ide::documents::commands::type_in_files::{TypeInFilesRequest, type_in_files};
use sorcerer_ide::documents::main::Documents;
use sorcerer_ide::documents::{DocumentName, commands::follow_changes as documents_follow};
use sorcerer_ide::kernel::hex_start::HexStart;
use sorcerer_ide::platform::ports::clock::Clock;
use sorcerer_ide::review::commands::accept::accept;
use sorcerer_ide::review::commands::follow_changes::follow_changes;
use sorcerer_ide::review::commands::keep_review::keep_review;
use sorcerer_ide::review::commands::reject::{RejectRequest, Rejected, reject};
use sorcerer_ide::review::commands::restore_review::restore_review;
use sorcerer_ide::review::main::{Review, TestStore};
use sorcerer_ide::review::queries::hunks_of_file::hunks_of_file;
use sorcerer_ide::review::queries::lines_to_review::{MarkedLines, lines_to_review};
use sorcerer_ide::review::queries::to_review::to_review;
use sorcerer_ide::review::{AgentSeen, Decided, Hunk, Row, RowIs, RowSeen, ToReview};
use sorcerer_ide::workspace::commands::create_file::{CreateFileRequest, create_file};
use sorcerer_ide::workspace::commands::delete_file::{DeleteFileRequest, delete_file};
use sorcerer_ide::workspace::commands::discard_edits::{DiscardEditsRequest, discard_edits};
use sorcerer_ide::workspace::commands::edit_text::{EditTextRequest, edit_text};
use sorcerer_ide::workspace::commands::rename_file::{RenameFileRequest, rename_file};
use sorcerer_ide::workspace::commands::take_in_from_disk::{MoreWaits, take_in_from_disk};
use sorcerer_ide::workspace::main::Workspace;
use sorcerer_ide::workspace::queries::file_text::file_text;
use sorcerer_ide::workspace::{Author, LastChanges, SessionNumber, TextEdit, TimeOfTheVersion};

use super::document_core::{Core, file};
use super::fixed_clock::held;
use super::moved_clock::MovedClock;

/// The two agents of the tests, sessions 1 and 2. They are connected at 1,000 seconds.
pub const FIRST: Author = Author::Session(SessionNumber::FIRST);

pub fn second() -> Author {
    Author::Session(SessionNumber::FIRST.next())
}

/// `author`, who is an agent, as the review names it.
pub fn seen(author: Author) -> AgentSeen {
    let Author::Session(session) = author else {
        panic!("{author} is no agent");
    };
    AgentSeen { run: 1, session }
}

pub struct ReviewCore {
    pub core: Core,
    pub review: Review,
    pub agents: Arc<Agents>,
    pub clock: Arc<MovedClock>,
}

impl ReviewCore {
    /// A core with one file, and two agents: session 1, which said that it is `claude-code 2.1`, and session 2.
    pub fn over(path: &str, text: &str) -> ReviewCore {
        ReviewCore::with(Core::over(path, text), |core, agents, clock| {
            let (workspace, documents) = (Arc::clone(&core.workspace), Arc::clone(&core.documents));
            Review::in_memory(workspace, agents, documents, clock)
        })
    }

    /// A core that has read `store` and serves a disk in memory that holds `files`. Its agents are as in `over`.
    pub fn started(store: &TestStore, files: &[(&str, &str)]) -> ReviewCore {
        let started = ReviewCore::not_started(store, files);
        restore_review(&started.review).unwrap();
        started
    }

    /// The same before it has read the store.
    pub fn not_started(store: &TestStore, files: &[(&str, &str)]) -> ReviewCore {
        let core = Core::over("README", "");
        for (path, text) in files {
            core.disk.write(path, text);
        }
        ReviewCore::with(core, |core, agents, clock| {
            let (workspace, documents) = (Arc::clone(&core.workspace), Arc::clone(&core.documents));
            Review::in_memory_with(workspace, agents, documents, clock, store)
        })
    }

    /// A core that serves the repository at `root` on the real disk, and has read its store. Its `core.disk` is of no
    /// use.
    pub fn serving(root: &Path) -> ReviewCore {
        let (workspace, announced) = Workspace::real(root.to_path_buf());
        let core = Core {
            workspace: Arc::new(workspace),
            announced,
            ..Core::over("README", "")
        };
        let documents = Arc::new(Documents::in_memory(Arc::clone(&core.workspace)));
        let serving = ReviewCore::with(Core { documents, ..core }, |core, agents, _| {
            let (workspace, documents) = (Arc::clone(&core.workspace), Arc::clone(&core.documents));
            Review::real(workspace, agents, documents, root)
        });
        restore_review(&serving.review).unwrap();
        serving
    }

    fn with(
        core: Core,
        review: impl FnOnce(&Core, Arc<Agents>, Arc<dyn Clock>) -> Review,
    ) -> ReviewCore {
        let clock = Arc::new(MovedClock::at_seconds(1_000));
        let agents = Arc::new(Agents::in_memory(Arc::clone(&clock) as Arc<_>));
        for _ in 0..2 {
            let may_call = Grant::default();
            open_session(&agents, &OpenSessionRequest { may_call });
        }
        let named = NameClientRequest {
            session: SessionNumber::FIRST,
            client: Client::cleaned("claude-code", "2.1"),
        };
        name_client(&agents, &named);
        let review = review(&core, Arc::clone(&agents), Arc::clone(&clock) as Arc<_>);
        ReviewCore {
            core,
            review,
            agents,
            clock,
        }
    }

    /// What the thread of the program does with the events, one after another: the documents follow each, then the review,
    /// and that is kept. It is kept once more at the end, as after a look at the disk.
    pub fn follow(&self) {
        for event in self.core.announced.take() {
            let event = std::slice::from_ref(&event);
            documents_follow::follow_changes(&self.core.documents, event);
            follow_changes(&self.review, event);
            keep_review(&self.review);
        }
        keep_review(&self.review);
    }

    /// `author` puts `text` in place of the bytes `range`, and it is not followed yet. A person's edit is a step of the
    /// history.
    pub fn types_unfollowed(&self, author: Author, path: &str, range: Range<usize>, text: &str) {
        let now = file_text(&self.core.workspace, &file(path)).unwrap();
        let edits = vec![TextEdit {
            file: file(path),
            version: HexStart::parse(&now.version.to_string()).unwrap(),
            time: TimeOfTheVersion::Latest,
            range,
            text: text.to_string(),
        }];
        if author == Author::Person {
            let request = TypeInFilesRequest {
                document: DocumentName::main(),
                edits,
                seen: LastChanges::new(),
                author,
            };
            type_in_files(&self.core.documents, &request).unwrap();
        } else {
            edit_text(&self.core.workspace, &EditTextRequest { edits, author }).unwrap();
        }
    }

    pub fn types(&self, author: Author, path: &str, range: Range<usize>, text: &str) {
        self.types_unfollowed(author, path, range, text);
        self.follow();
    }

    /// `author` puts `new` in place of the first `old` of the file.
    pub fn replaces(&self, author: Author, path: &str, old: &str, new: &str) {
        let start = self.text(path).find(old).unwrap();
        self.types(author, path, start..start + old.len(), new);
    }

    /// The disk has `text`, and the file is taken from it, as `author`'s change. It is worked out by a diff.
    pub fn takes_the_disks(&self, author: Author, path: &str, text: &str) {
        self.core.disk.write(path, text);
        let request = DiscardEditsRequest {
            file: file(path),
            author,
        };
        discard_edits(&self.core.workspace, &request).unwrap();
        self.follow();
    }

    pub fn undo(&self) {
        self.core.undo();
        self.follow();
    }

    pub fn redo(&self) {
        self.core.redo();
        self.follow();
    }

    pub fn text(&self, path: &str) -> String {
        self.core.text(path)
    }

    pub fn hunks(&self, path: &str) -> Vec<Hunk> {
        hunks_of_file(&self.review, &file(path))
    }

    pub fn marked(&self, path: &str) -> MarkedLines {
        lines_to_review(&self.review, &file(path))
    }

    /// The first line, the new lines and the old lines of each hunk, each text in one.
    pub fn in_short(&self, path: &str) -> Vec<(usize, String, String)> {
        let hunks = self.hunks(path).into_iter();
        hunks
            .map(|hunk| (hunk.first_line, hunk.new.concat(), hunk.old.concat()))
            .collect()
    }

    pub fn to_review(&self) -> ToReview {
        to_review(&self.review)
    }

    /// Every row of what is to review, whoever's it is.
    pub fn rows(&self) -> Vec<Row> {
        let groups = self.to_review().groups.into_iter();
        groups.flat_map(|group| group.rows).collect()
    }

    /// The row of the definition `name`, or of the rest of the file for `""`.
    pub fn row(&self, name: &str) -> Row {
        let is_it = |row: &Row| match &row.what {
            RowIs::Definition { name: its, .. } => its == name,
            RowIs::RestOfFile => name.is_empty(),
            RowIs::NewFile | RowIs::DeletedFile | RowIs::Renamed { .. } => false,
        };
        let rows = self.rows();
        let found = rows.iter().find(|row| is_it(row));
        found
            .unwrap_or_else(|| panic!("no row {name} in {rows:?}"))
            .clone()
    }

    pub fn makes(&self, author: Author, path: &str, text: &str) {
        let request = CreateFileRequest {
            file: file(path),
            text: text.to_string(),
            author,
        };
        create_file(&self.core.workspace, &request).unwrap();
        self.follow();
    }

    pub fn deletes(&self, author: Author, path: &str) {
        let request = DeleteFileRequest {
            file: file(path),
            node: held(self.core.node(path, "file").id),
            author,
        };
        delete_file(&self.core.workspace, &request).unwrap();
        self.follow();
    }

    pub fn renames(&self, author: Author, from: &str, to: &str) {
        let request = RenameFileRequest {
            file: file(from),
            to: file(to),
            author,
        };
        rename_file(&self.core.workspace, &request).unwrap();
        self.follow();
    }

    /// Something changed on the disk, and the core looks at every file that it holds.
    pub fn looks_at_the_disk(&self) {
        self.core.disk.tell_something_changed();
        while take_in_from_disk(&self.core.workspace).unwrap() == MoreWaits::Yes {}
        self.follow();
    }

    /// The text of the file, or `None` when it is not there.
    pub fn try_text(&self, path: &str) -> Option<String> {
        let now = file_text(&self.core.workspace, &file(path));
        now.ok().map(|now| now.text)
    }

    /// The person accepts `rows` as they read them.
    pub fn accept(&self, rows: &[RowSeen]) -> Decided {
        accept(&self.review, rows)
    }

    /// The person rejects `rows` as they read them, and it is followed.
    pub fn reject(&self, rows: &[RowSeen]) -> Rejected {
        let request = RejectRequest {
            document: DocumentName::main(),
            rows: rows.to_vec(),
        };
        let rejected = reject(&self.review, &request).unwrap();
        self.follow();
        rejected
    }
}

/// `text` with the old lines of each of `hunks` in place of its new ones: the reviewed text.
pub fn turned_back(text: &str, hunks: &[Hunk]) -> String {
    let lines: Vec<&str> = text.split_inclusive('\n').collect();
    let start = (0, String::new());
    let (below, reviewed) = hunks.iter().fold(start, |(line, mut reviewed), hunk| {
        let first = hunk.first_line - 1;
        reviewed.extend(lines[line..first].iter().copied());
        reviewed.extend(hunk.old.iter().map(String::as_str));
        (first + hunk.new.len(), reviewed)
    });
    reviewed + &lines[below..].concat()
}
