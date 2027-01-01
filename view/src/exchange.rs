//! The exchange with the core once the document is open: what is to be sent, what is awaited, the row of
//! actions that waits for it, and what was pressed meanwhile.

use std::collections::VecDeque;

use sorcerer_ide::protocol::messages::{
    Reply, Request, WireBlockChange, WireByteInFile, WireNode, WirePlace, WireRefusal, WireToMake,
    WireWhat,
};

use crate::actions::action::Action;
use crate::actions::edits::{Landing, PlannedEdits};
use crate::actions::lists_in_flight::ListInFlight;
use crate::actions::row::Row;
use crate::arrange_step::ArrangeStep;
use crate::key_target::KeyTarget;
use crate::keys::lookup::Press;
use crate::opening::request_to_add;
use crate::pointed::Pointed;
use crate::question::DefinitionToDelete;
use crate::review_step::ReviewStep;
use crate::selections::position::Position;
use crate::selections::selection::Covered;
use crate::selections::through_the_list::ThroughTheList;
use crate::tree::{PathsDue, RowsAwaited};
use crate::view::giving_a_task::{AboutATask, AskedAboutATask};
use crate::whole_file_step::{LineKept, WholeFileStep};

/// What the answer awaited is to.
pub(crate) enum Asked {
    /// These edits.
    Typed(PlannedEdits),
    /// The edits that take indents out which nobody typed after.
    IndentsOut(PlannedEdits),
    /// One undo or one redo.
    Turned,
    /// The files of the document, to be saved.
    Saved,
    /// The whole document, to be read again.
    DocumentAgain,
    /// The core, to look at the disk.
    ToLook,
    /// The files of the repository, for the list to add from.
    Files,
    /// The nodes of `file` that may be added, for the same list.
    Nodes { file: String },
    /// The definitions or the files of the repository that have what was `typed`, for the list to find one in.
    Found { what: WireWhat, typed: String },
    /// A new file at the path `file`, to be added as a block then.
    Created { file: String },
    /// A block, to be added.
    Added { file: String },
    /// What is in the folders and files that are open in the tree.
    Inside,
    /// The versions of a definition, or the lines of one. The panel with the number `opening` wants them.
    History { opening: u64 },
    /// A block, to be taken out.
    Removed,
    /// An empty block, to be taken out. The cursor is at `landing` then.
    Left { landing: Position },
    /// An empty block of the notes, to be made.
    Made,
    /// A block, to be moved, or to have what is under it folded away or shown.
    Arranged,
    /// The definition at the cursor, for the question whether to delete it. It is look number `look`.
    Definition { look: usize },
    /// Something about the task whose instruction is in the prompt.
    AboutATask {
        asked: AskedAboutATask,
        /// The request that went out. The code of the task may have changed since.
        sent: Request,
    },
    /// A definition, to be deleted.
    Deleted,
    /// Something about what is to review.
    Review(ReviewStep),
    /// The whole file of a block, or the blocks that it took the place of.
    WholeFile(WholeFileStep),
    /// An old version of a definition, to be in the code again.
    BroughtBack,
}

/// What the action that paused a row wants of the core.
enum Wanted {
    /// These edits, made in `group`, or in a new one when it is `None`.
    Edits {
        planned: PlannedEdits,
        group: Option<u64>,
    },
    /// The same for the edits that take indents out which nobody typed after. No action asks for
    /// them: they come at the end of a row, or before an undo.
    IndentsOut {
        planned: PlannedEdits,
        group: Option<u64>,
    },
    Turns(Turns),
    Save,
    SaveNotes,
    /// The files of the repository.
    Files,
    /// The nodes of `file` that may be added.
    Nodes {
        file: String,
    },
    /// A new `file` with nothing in it, to be added then.
    Create {
        file: String,
    },
    /// `node` of `file` as a block at `place`, or the whole file with no node. With `at`, a block that shows that byte will
    /// do.
    Add {
        file: String,
        node: Option<WireNode>,
        at: Option<WireByteInFile>,
        place: WirePlace,
    },
    /// `node` of `file` in the notes, or the whole file with no node, with the cursor in the block `at` or in none. With
    /// `byte`, the cursor goes to that place in it.
    PutCode {
        at: Option<u64>,
        file: String,
        node: Option<WireNode>,
        byte: Option<WireByteInFile>,
    },
    /// The block of this number out of the document.
    Remove(u64),
    /// Every block out of the document.
    RemoveAll,
    /// An empty block of this number out of the document, with the cursor at `landing` then.
    Leave {
        block: u64,
        landing: Position,
    },
    /// An empty block of the notes for `what`, with the cursor in the block `at` or in none.
    MakeHere {
        at: Option<u64>,
        what: WireToMake,
    },
    /// A block moved, or what is under it folded away or shown.
    Arrange(ArrangeStep),
    /// The definition at the cursor, with `request`. It is look number `look`: the core may still be reading the
    /// file.
    Definition {
        request: Request,
        look: usize,
    },
    /// Something about the task whose instruction is in the prompt, with `request`.
    AboutATask {
        asked: AskedAboutATask,
        request: Request,
    },
    /// The definition that this question was about, which `y` has answered.
    Delete(DefinitionToDelete),
    /// Something about what is to review.
    Review(ReviewStep),
    /// The whole file of a block, or the blocks that it took the place of.
    WholeFile(WholeFileStep),
    /// An old version of a definition in the code again, with this request.
    BringBack(Request),
}

/// The way a change is turned: taken back, or made again.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Way {
    Undo,
    Redo,
}

/// Undos or redos to be asked for, one after another: with 3 `times`, each is asked for once the one
/// before is answered, and none after one that is refused. `times` is at least 1.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Turns {
    way: Way,
    times: usize,
}

/// Something that is taken in its turn, behind a row that waits and what came before it: what it does
/// depends on what they leave.
pub(crate) enum InLine {
    /// A key.
    Pressed(Press),
    /// A click or a drag, or the wheel over the panel. Over the text the wheel does not wait.
    Pointed(Pointed),
    /// An action asked for by name.
    Action(Action),
    /// The text of a composition that has ended. Whether it is typed is judged in its turn, as for a key.
    Composed(String),
    /// A composition was opened behind what is in line: once that has run, what a begun sequence of keys
    /// typed goes into the text, as it would have if the composition had opened at once. It types nothing
    /// of its own.
    CompositionBegun,
}

/// The exchange with the core. One request is in flight at a time: edits before a look at the disk, a look
/// before a reading, and a reading before an undo, a redo or a save. Nothing rests on the look being before
/// the reading: the document read may then have what the look found, which saves reading it again.
///
/// With `x` typed, its edit is to be sent and the row waits. Once it is sent its answer is awaited, and
/// a `y` pressed then is in line. The answer lets the row go on to its end, and then the `y` is taken.
#[derive(Default)]
pub(crate) struct Exchange {
    /// What is to be sent for the row that waits.
    wanted: Option<Wanted>,
    tries: Tries,
    look: Look,
    reading: Reading,
    awaited: Option<Asked>,
    /// The answer to that, where it has come and the list it was made after has not.
    ahead_of_the_list: Option<Reply>,
    /// The lists that were taken since the edits were planned that are wanted or awaited, or since the undo or the
    /// redo was asked for that is awaited. The oldest is first.
    lists: Vec<ListInFlight>,
    clipboard: Clipboard,
    /// What was selected when the clipboard was asked for, on its text as others change that. `None` for
    /// one of which nothing is left.
    to_paste_over: Vec<Option<Covered>>,
    /// Where the heads go once the document has been read again.
    landings: Vec<Landing>,
    /// The line of its file that the first head stays on when the document has been read again. The first of the landings
    /// is for where no block has it.
    line_kept: Option<LineKept>,
    /// The blocks that the person here had taken out last, or is having taken out. The core gives their numbers to no
    /// other block.
    taken_out: Vec<u64>,
    /// The block that the person here has left with no text, which the core may take out for that. It does not have to: one
    /// that was typed into from empty and undone stays. It is known until the document is read, which says it.
    left_blank: Option<u64>,
    paused: Option<Row>,
    /// The rows of the tree that the paused row waits for.
    rows_awaited: Option<RowsAwaited>,
    /// Whether the paused row waits for the versions that the panel of the history has asked for.
    versions_awaited: bool,
    /// The oldest first.
    in_line: VecDeque<(InLine, KeyTarget)>,
}

/// How often the edits asked for last are asked for.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Tries {
    #[default]
    First,
    /// Once more, after the core had closed the group they were to go in.
    Second,
}

/// Whether the document is to be read again, which is asked for once at a time. Only a change that
/// does not fit the copy, or a moment that has passed, begins a reading. The document that comes never
/// does, so none leads to the next.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Reading {
    #[default]
    NotNeeded,
    /// It is asked for once a moment has passed, so that many changes make one reading.
    InAMoment,
    /// It is asked for once nothing else is awaited.
    Needed,
}

/// Whether the core is to look at the disk, as something may have changed there that nobody told of.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Look {
    #[default]
    NotWanted,
    /// It is asked for once nothing else is awaited.
    Wanted,
}

/// What has become of asking the window for what the clipboard holds. This is apart from what is awaited
/// of the core, so that a document can be read again meanwhile, and no reply is taken for the clipboard.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
enum Clipboard {
    #[default]
    NotAskedFor,
    Awaited,
    /// The window has answered: `None` when there is no text.
    HasCome(Option<String>),
}

/// What becomes of a row whose edits were refused.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum AfterRefusal {
    /// The same edits are asked for once more, and the row goes on waiting.
    IsAskedAgain,
    /// The row is to be ended.
    Ends,
}

impl Exchange {
    // --- What is sent and awaited ---

    /// The next request about `document`, when no answer is awaited. Taking it means it is sent.
    pub(crate) fn next_request(&mut self, document: &str) -> Option<Request> {
        if self.awaited.is_some() {
            return None;
        }
        let (request, asked) = self.next_to_ask(document)?;
        self.awaited = Some(asked);
        Some(request)
    }

    /// The request for what the repository has of `typed`, when no answer is awaited. It is asked for behind all else, and
    /// nothing of it is kept here before that: what is typed until then is in it. Taking it means it is sent.
    pub(crate) fn next_search(&mut self, what: WireWhat, typed: String) -> Option<Request> {
        if self.awaited.is_some() {
            return None;
        }
        let asked_for = typed.clone();
        self.awaited = Some(Asked::Found {
            what,
            typed: asked_for,
        });
        Some(Request::Find { what, typed })
    }

    /// The request for what is in the folders and files that are `due`, when no answer is awaited. It goes behind all else as
    /// well, and what is due is taken only then. Taking it means it is sent.
    pub(crate) fn next_look_inside(
        &mut self,
        due: impl FnOnce() -> Option<PathsDue>,
    ) -> Option<Request> {
        if self.awaited.is_some() {
            return None;
        }
        let PathsDue { folders, files } = due()?;
        self.awaited = Some(Asked::Inside);
        Some(Request::Inside { folders, files })
    }

    /// The `question` of the panel of versions with the number `opening`, when no answer is awaited. It goes behind all
    /// else, as the panel shows meanwhile that it reads. Taking it means it is sent.
    pub(crate) fn next_look_at_the_history(
        &mut self,
        opening: u64,
        question: Request,
    ) -> Option<Request> {
        if self.awaited.is_some() {
            return None;
        }
        self.awaited = Some(Asked::History { opening });
        Some(question)
    }

    /// Edits can be sent from a text that is out of step, as the core follows them to where they belong.
    /// The rest waits for a reading that is due: only a copy in step tells which changes of an undo are
    /// new to it. A reading that is refused stops none of them. Where the core still answers, the next
    /// change that does not fit the copy has the document read again.
    fn next_to_ask(&mut self, document: &str) -> Option<(Request, Asked)> {
        match self.wanted.take() {
            Some(Wanted::Edits { planned, group }) => Some((
                request_to_type(document, &planned, group),
                Asked::Typed(planned),
            )),
            Some(Wanted::IndentsOut { planned, group }) => Some((
                request_to_type(document, &planned, group),
                Asked::IndentsOut(planned),
            )),
            waits if self.look == Look::Wanted => {
                self.wanted = waits;
                self.look = Look::NotWanted;
                Some((Request::LookAtTheDisk, Asked::ToLook))
            }
            waits if self.reading == Reading::Needed => {
                self.wanted = waits;
                self.reading = Reading::NotNeeded;
                Some((request_to_read(document), Asked::DocumentAgain))
            }
            Some(Wanted::Turns(turns)) => {
                self.wanted = turns.after_one().map(Wanted::Turns);
                Some((request_to_turn(document, turns.way), Asked::Turned))
            }
            Some(Wanted::Save) => Some((request_to_save(document), Asked::Saved)),
            Some(Wanted::SaveNotes) => Some((Request::SaveNotes, Asked::Saved)),
            Some(Wanted::Files) => Some((Request::Files, Asked::Files)),
            Some(Wanted::Nodes { file }) => Some((
                request_for_the_nodes(document, &file),
                Asked::Nodes { file },
            )),
            Some(Wanted::Create { file }) => {
                Some((request_to_create(&file), Asked::Created { file }))
            }
            Some(Wanted::Add {
                file,
                node,
                at,
                place,
            }) => {
                let asked = Asked::Added { file: file.clone() };
                Some((request_to_add(document, file, node, at, place), asked))
            }
            Some(Wanted::PutCode {
                at,
                file,
                node,
                byte,
            }) => {
                let asked = Asked::Added { file: file.clone() };
                let request = Request::PutCodeHere {
                    at,
                    file,
                    node,
                    byte,
                };
                Some((request, asked))
            }
            Some(Wanted::Remove(block)) => {
                Some((request_to_remove(document, block), Asked::Removed))
            }
            Some(Wanted::RemoveAll) => Some((request_to_remove_all(document), Asked::Removed)),
            Some(Wanted::Leave { block, landing }) => {
                Some((request_to_remove(document, block), Asked::Left { landing }))
            }
            Some(Wanted::MakeHere { at, what }) => {
                Some((Request::MakeBlockHere { at, what }, Asked::Made))
            }
            Some(Wanted::Arrange(step)) => Some((step.request(document), Asked::Arranged)),
            Some(Wanted::Definition { request, look }) => {
                Some((request, Asked::Definition { look }))
            }
            Some(Wanted::AboutATask { asked, request }) => {
                let sent = request.clone();
                Some((request, Asked::AboutATask { asked, sent }))
            }
            Some(Wanted::Delete(definition)) => {
                Some((request_to_delete(document, definition), Asked::Deleted))
            }
            Some(Wanted::Review(step)) => Some((step.request(document), Asked::Review(step))),
            Some(Wanted::WholeFile(step)) => Some((step.request(document), Asked::WholeFile(step))),
            Some(Wanted::BringBack(request)) => Some((request, Asked::BroughtBack)),
            None => None,
        }
    }

    /// Whether nothing is to be sent and no answer is awaited.
    pub(crate) fn is_settled(&self) -> bool {
        self.awaited.is_none()
            && self.wanted.is_none()
            && self.rows_awaited.is_none()
            && !self.versions_awaited
            && self.look == Look::NotWanted
            && self.reading != Reading::Needed
    }

    /// Whether an answer is awaited, or has come and waits for a list.
    pub(crate) fn awaits_an_answer(&self) -> bool {
        self.awaited.is_some()
    }

    /// Whether that is what a panel of the versions has asked for, which can be closed by now.
    pub(crate) fn awaits_versions(&self) -> bool {
        matches!(self.awaited, Some(Asked::History { .. }))
    }

    /// An answer has come: what it is to. `None` when none was awaited.
    pub(crate) fn answered(&mut self) -> Option<Asked> {
        self.awaited.take()
    }

    /// Whether an edit, a deletion, an undo or a redo was asked for and no answer has come, so that nobody here can say
    /// whether it was made, or a key is in line, which would be lost now. The blanks of an indent that nobody
    /// typed after do not count, nor does a click, nor a key that waits for rows of the tree.
    pub(crate) fn has_typing_in_doubt(&self) -> bool {
        let is_awaited = match &self.awaited {
            Some(Asked::Typed(_) | Asked::Turned | Asked::Deleted) => true,
            Some(Asked::Review(step)) => step.has_something_in_doubt(),
            _ => self.awaits_a_task(),
        };
        let is_wanted = match &self.wanted {
            Some(Wanted::Edits { .. } | Wanted::Turns(_) | Wanted::Delete { .. }) => true,
            Some(Wanted::Review(step)) => step.has_something_in_doubt(),
            _ => false,
        };
        let is_for_the_tree = self.rows_awaited.is_some();
        let mut in_line = self.in_line.iter();
        is_awaited
            || is_wanted
            || self.is_bringing_back()
            || !is_for_the_tree
                && in_line
                    .any(|(next, _)| !matches!(next, InLine::Pointed(_) | InLine::CompositionBegun))
    }

    /// The connection has closed, and all of this is over: what was wanted, awaited and in line. The row
    /// that waited is given, for its end to be taken.
    pub(crate) fn into_the_paused_row(self) -> Option<Row> {
        self.paused
    }

    // --- What a row asks for, which is to be paused then ---

    /// Has `planned` sent, to be made in `group`, or in a new one when that is `None`.
    pub(crate) fn ask_to_type(&mut self, planned: PlannedEdits, group: Option<u64>) {
        self.wanted = Some(Wanted::Edits { planned, group });
        self.tries = Tries::First;
        self.lists.clear();
    }

    /// Has as many changes as `times` says, at least 1, taken back or made again.
    pub(crate) fn ask_to_turn(&mut self, way: Way, times: usize) {
        self.wanted = Some(Wanted::Turns(Turns { way, times }));
        self.lists.clear();
    }

    /// Has the files of the document saved.
    pub(crate) fn ask_to_save(&mut self) {
        self.wanted = Some(Wanted::Save);
    }

    /// Has the notes saved, and no code that they show.
    pub(crate) fn ask_to_save_the_notes(&mut self) {
        self.wanted = Some(Wanted::SaveNotes);
    }

    /// Has the files of the repository given, for the list to add from.
    pub(crate) fn ask_for_the_files(&mut self) {
        self.wanted = Some(Wanted::Files);
    }

    /// Has the nodes of `file` given that may be added.
    pub(crate) fn ask_for_the_nodes(&mut self, file: String) {
        self.wanted = Some(Wanted::Nodes { file });
    }

    /// Has `file` made, with nothing in it, to be added as a block then.
    pub(crate) fn ask_to_create(&mut self, file: String) {
        self.wanted = Some(Wanted::Create { file });
    }

    /// Has `node` of `file` added as a block at `place`, unless the document shows it already, or shows the byte `at`.
    pub(crate) fn ask_to_add(
        &mut self,
        file: String,
        node: Option<WireNode>,
        at: Option<WireByteInFile>,
        place: WirePlace,
    ) {
        self.wanted = Some(Wanted::Add {
            file,
            node,
            at,
            place,
        });
    }

    /// Has `node` of `file` put into the notes, or the whole file with no node, with the cursor in the block `at` or in none.
    pub(crate) fn ask_to_put_code(
        &mut self,
        at: Option<u64>,
        file: String,
        node: Option<WireNode>,
        byte: Option<WireByteInFile>,
    ) {
        self.wanted = Some(Wanted::PutCode {
            at,
            file,
            node,
            byte,
        });
    }

    /// Whether a block is to be added, and the core has not said yet which number it has.
    pub(crate) fn is_adding_a_block(&self) -> bool {
        matches!(
            self.wanted,
            Some(
                Wanted::Add { .. }
                    | Wanted::PutCode { .. }
                    | Wanted::MakeHere { .. }
                    | Wanted::WholeFile(_)
                    | Wanted::Review(ReviewStep::Add { .. })
            )
        ) || matches!(
            self.awaited,
            Some(
                Asked::Added { .. }
                    | Asked::Made
                    | Asked::WholeFile(_)
                    | Asked::Review(ReviewStep::Add { .. })
            )
        )
    }

    /// Has block number `block` taken out of the document.
    pub(crate) fn ask_to_remove(&mut self, block: u64) {
        self.wanted = Some(Wanted::Remove(block));
        self.taken_out = vec![block];
    }

    /// Has every block taken out of the document. Those of `shown` are here now.
    pub(crate) fn ask_to_remove_all(&mut self, shown: Vec<u64>) {
        self.wanted = Some(Wanted::RemoveAll);
        self.taken_out = shown;
    }

    /// Has the empty `block` taken out of the document, with the cursor at `landing` then.
    pub(crate) fn ask_to_leave(&mut self, block: u64, landing: Position) {
        self.wanted = Some(Wanted::Leave { block, landing });
        self.taken_out = vec![block];
    }

    /// Has an empty block of the notes made for `what`, with the cursor in the block `at` or in none.
    pub(crate) fn ask_to_make_here(&mut self, at: Option<u64>, what: WireToMake) {
        self.wanted = Some(Wanted::MakeHere { at, what });
    }

    /// Has a block moved, or what is under it folded away or shown.
    pub(crate) fn ask_to_arrange(&mut self, step: ArrangeStep) {
        self.wanted = Some(Wanted::Arrange(step));
    }

    /// The core has refused to take it out.
    pub(crate) fn nothing_is_taken_out(&mut self) {
        self.taken_out.clear();
        self.left_blank = None;
    }

    /// An agent has left the document with the blocks of `order`. A block that the person had left blank and that is not
    /// among them went by the agent, and not for want of a text.
    pub(crate) fn an_agent_left(&mut self, order: &[u64]) {
        self.left_blank = self.left_blank.filter(|block| order.contains(block));
    }

    /// The document was read, which is asked for once a block is left blank. If the core took the block out for that, it is
    /// not there any more, and else it has a block that whoever takes it out later takes out.
    pub(crate) fn the_document_was_read(&mut self) {
        self.left_blank = None;
    }

    /// Whether block number `block` goes, or went, because the person here asked for it.
    pub(crate) fn has_taken_out(&self, block: u64) -> bool {
        self.taken_out.contains(&block) || self.left_blank == Some(block)
    }

    /// Has `request` sent, which asks for the definition at the cursor. It is look number `look`.
    pub(crate) fn ask_for_the_definition(&mut self, request: Request, look: usize) {
        self.wanted = Some(Wanted::Definition { request, look });
    }

    /// The number of the look that is to be sent, if one is.
    pub(crate) fn look_to_be_sent(&self) -> Option<usize> {
        match self.wanted {
            Some(Wanted::Definition { look, .. }) => Some(look),
            _ => None,
        }
    }

    /// Has `request` sent, which asks for `asked`. A question about something else that was not sent yet is asked no
    /// more.
    pub(crate) fn ask_about_a_task(&mut self, asked: AskedAboutATask, request: Request) {
        self.wanted = Some(Wanted::AboutATask { asked, request });
    }

    /// The question about a task that is to be sent, if one is.
    pub(crate) fn question_about_a_task(&self) -> Option<AskedAboutATask> {
        match self.wanted {
            Some(Wanted::AboutATask { asked, .. }) => Some(asked),
            _ => None,
        }
    }

    /// The question about a task that was to be sent is not.
    pub(crate) fn ask_nothing_about_a_task(&mut self) {
        if self.question_about_a_task().is_some() {
            self.wanted = None;
        }
    }

    fn awaits_a_task(&self) -> bool {
        matches!(&self.awaited, Some(Asked::AboutATask { asked, .. }) if asked.what == AboutATask::Give)
    }

    /// Whether something is still to be sent, but for a reading of the document.
    pub(crate) fn wants_something(&self) -> bool {
        self.wanted.is_some()
    }

    /// Has the definition deleted that `question` is about.
    pub(crate) fn ask_to_delete(&mut self, definition: DefinitionToDelete) {
        self.wanted = Some(Wanted::Delete(definition));
    }

    /// Has `step` of the review of what agents changed done.
    pub(crate) fn ask_about_the_review(&mut self, step: ReviewStep) {
        self.wanted = Some(Wanted::Review(step));
    }

    /// Has the whole file of a block shown, or the blocks that it took the place of.
    pub(crate) fn ask_for_the_whole_file(&mut self, step: WholeFileStep) {
        self.wanted = Some(Wanted::WholeFile(step));
    }

    /// Has `request` sent, which brings an old version of a definition back.
    pub(crate) fn ask_to_bring_back(&mut self, request: Request) {
        self.wanted = Some(Wanted::BringBack(request));
    }

    /// Whether that is to be sent, or its answer is awaited.
    pub(crate) fn is_bringing_back(&self) -> bool {
        matches!(self.wanted, Some(Wanted::BringBack(_)))
            || matches!(self.awaited, Some(Asked::BroughtBack))
    }

    /// The block that this was asked for in, until the core has answered.
    pub(crate) fn block_of_the_whole_file_step(&self) -> Option<u64> {
        match (&self.wanted, &self.awaited) {
            (Some(Wanted::WholeFile(step)), _) | (_, Some(Asked::WholeFile(step))) => {
                Some(step.block())
            }
            _ => None,
        }
    }

    /// Puts `step` in the place of the one that is wanted or awaited, which is for the same block: the line of the cursor
    /// has another number by now.
    pub(crate) fn note_the_whole_file_step_again(&mut self, step: WholeFileStep) {
        match (&mut self.wanted, &mut self.awaited) {
            (Some(Wanted::WholeFile(noted)), _) | (_, Some(Asked::WholeFile(noted))) => {
                *noted = step;
            }
            _ => {}
        }
    }

    /// Whether the answer to that is awaited. The document is read again after it, so what is told of meanwhile is
    /// passed over: the core tells of a block that goes at its own time, and the cursor is to go to one place.
    pub(crate) fn is_deleting(&self) -> bool {
        matches!(self.awaited, Some(Asked::Deleted))
    }

    /// The person here had all the text of block number `block` deleted, or that made again, so the block may go too.
    pub(crate) fn has_gone_with_its_text(&mut self, block: u64) {
        self.left_blank = Some(block);
    }

    /// The person here has done with `blocks`, which an agent had taken out before: they go too.
    pub(crate) fn has_no_more_of(&mut self, blocks: Vec<u64>) {
        self.taken_out = blocks;
    }

    /// Whether the answer to an undo or a redo is awaited. A list that is taken then, which may take a block out, is
    /// remembered then, as the cursor may be on its way into that very block, and goes on from there.
    pub(crate) fn is_turning(&self) -> bool {
        matches!(self.awaited, Some(Asked::Turned))
    }

    /// Has `planned` sent, which takes indents out that nobody typed after, to be made in `group`. When
    /// that is refused see `refused_to_take_indents_out`.
    pub(crate) fn ask_to_take_indents_out(&mut self, planned: PlannedEdits, group: Option<u64>) {
        self.wanted = Some(Wanted::IndentsOut { planned, group });
        self.tries = Tries::First;
    }

    /// `planned` was refused. Where that is because their group was closed, by an undo, by a key in another window or by
    /// an agent that took a block out, they are sent once more, in a group of their own. Any other refusal, and a
    /// second one, is to end the row.
    pub(crate) fn refused(&mut self, planned: PlannedEdits, refusal: &WireRefusal) -> AfterRefusal {
        if self.may_be_asked_once_more(refusal) {
            let group = None;
            self.wanted = Some(Wanted::Edits { planned, group });
            AfterRefusal::IsAskedAgain
        } else {
            AfterRefusal::Ends
        }
    }

    /// `planned`, which takes indents out, was refused. It is sent once more in the same case, and no row ends in any
    /// other: the blanks stay then.
    pub(crate) fn refused_to_take_indents_out(
        &mut self,
        planned: PlannedEdits,
        refusal: &WireRefusal,
    ) {
        if self.may_be_asked_once_more(refusal) {
            let group = None;
            self.wanted = Some(Wanted::IndentsOut { planned, group });
        }
    }

    /// Whether edits with this `refusal` are to be sent once more, which counts as their second time.
    fn may_be_asked_once_more(&mut self, refusal: &WireRefusal) -> bool {
        let may_be = refusal.reason == "group_closed" && self.tries == Tries::First;
        if may_be {
            self.tries = Tries::Second;
        }
        may_be
    }

    /// Whether an edit in block number `block` is to be sent.
    pub(crate) fn wants_to_edit(&self, block: u64) -> bool {
        match &self.wanted {
            Some(Wanted::Edits { planned, .. } | Wanted::IndentsOut { planned, .. }) => {
                planned.edits.iter().any(|edit| edit.block == block)
            }
            Some(
                Wanted::Turns(_)
                | Wanted::Save
                | Wanted::SaveNotes
                | Wanted::Files
                | Wanted::Nodes { .. }
                | Wanted::Create { .. }
                | Wanted::Add { .. }
                | Wanted::PutCode { .. }
                | Wanted::Remove(_)
                | Wanted::RemoveAll
                | Wanted::Leave { .. }
                | Wanted::MakeHere { .. }
                | Wanted::Arrange(_)
                | Wanted::Definition { .. }
                | Wanted::AboutATask { .. }
                | Wanted::Review(_)
                | Wanted::WholeFile(_)
                | Wanted::BringBack(_)
                | Wanted::Delete { .. },
            )
            | None => false,
        }
    }

    // --- The row that waits, and what is in line behind it ---

    /// Keeps `row`, which goes on once the exchange is settled.
    pub(crate) fn pause(&mut self, row: Row) {
        self.paused = Some(row);
    }

    pub(crate) fn has_a_paused_row(&self) -> bool {
        self.paused.is_some()
    }

    /// The core has made the edits that the row which waits asked for.
    pub(crate) fn the_paused_row_has_edited(&mut self) {
        if let Some(row) = &mut self.paused {
            row.has_edited();
        }
    }

    /// The row that waits takes the cursor to a block that it has added. Where a person types, what they type
    /// there is another change than what they typed before.
    pub(crate) fn the_paused_row_has_moved_a_head(&mut self) {
        if let Some(row) = &mut self.paused {
            row.has_moved_a_head();
        }
    }

    /// The row that waited, once there is nothing more for it to wait for.
    pub(crate) fn row_to_go_on_with(&mut self) -> Option<Row> {
        if self.is_settled() && self.clipboard != Clipboard::Awaited {
            self.paused.take()
        } else {
            None
        }
    }

    /// Ends the row that waits, and gives it: what is left of it does not run, and what it still wants
    /// of the core is not asked for.
    pub(crate) fn end_the_row(&mut self) -> Option<Row> {
        self.wanted = None;
        self.rows_awaited = None;
        self.versions_awaited = false;
        self.lists.clear();
        self.paused.take()
    }

    /// The edits that the row which waits asked for are not to be made. The row stays, to go on without them.
    pub(crate) fn give_up_the_edits(&mut self) {
        self.wanted = None;
        self.lists.clear();
    }

    /// Has the row that is to be paused wait until the core has said which `rows` the tree has there.
    pub(crate) fn wait_for_rows(&mut self, rows: RowsAwaited) {
        self.rows_awaited = Some(rows);
    }

    /// The rows of the tree that the paused row waits for, if it waits for any.
    pub(crate) fn rows_awaited(&self) -> Option<&RowsAwaited> {
        self.rows_awaited.as_ref()
    }

    /// The core has said all that there is to wait for, so the row goes on.
    pub(crate) fn no_rows_are_awaited(&mut self) {
        self.rows_awaited = None;
    }

    /// Has the row that is to be paused wait until the panel of the history has all that it has asked for.
    pub(crate) fn wait_for_the_versions(&mut self) {
        self.versions_awaited = true;
    }

    /// Whether the paused row waits for that panel.
    pub(crate) fn waits_for_the_versions(&self) -> bool {
        self.versions_awaited
    }

    /// The panel has all of it, so the row goes on.
    pub(crate) fn no_versions_are_awaited(&mut self) {
        self.versions_awaited = false;
    }

    /// Whether the paused row waits for rows of the panel that is open: those of the tree, or the versions.
    pub(crate) fn waits_for_a_panel(&self) -> bool {
        self.rows_awaited.is_some() || self.versions_awaited
    }

    /// Puts `next` behind all that is in line.
    pub(crate) fn put_in_line(&mut self, next: InLine) {
        self.in_line.push_back((next, KeyTarget::Current));
    }

    /// Puts `next` before all that is in line, as it was pressed before them.
    pub(crate) fn put_first_in_line(&mut self, next: InLine, key_target: KeyTarget) {
        self.in_line.push_front((next, key_target));
    }

    /// The first in line, once no row is paused and the exchange is settled. With a reading due the
    /// text is out of step, and an edit planned in it could be refused.
    pub(crate) fn next_in_line(&mut self) -> Option<(InLine, KeyTarget)> {
        if self.has_a_paused_row() || !self.is_settled() {
            None
        } else {
            self.in_line.pop_front()
        }
    }

    /// Whether the first in line was typed for a text that is gone.
    pub(crate) fn has_more_for_what_is_gone(&self) -> bool {
        let first = self.in_line.front();
        first.is_some_and(|(_, key_target)| *key_target == KeyTarget::Gone)
    }

    /// Whether what comes now goes in line: a row waits, or something is in line before it.
    pub(crate) fn has_a_line(&self) -> bool {
        self.has_a_paused_row() || !self.in_line.is_empty()
    }

    /// The window is asked for what the clipboard holds. The row that is to be paused waits for that, and
    /// nothing is awaited of the core. `to_paste_over` is what is selected, none of it empty.
    pub(crate) fn await_the_clipboard(&mut self, to_paste_over: Vec<Covered>) {
        self.clipboard = Clipboard::Awaited;
        self.to_paste_over = to_paste_over.into_iter().map(Some).collect();
    }

    /// The window has said what the clipboard holds, `None` for no text. Without a row that waits for
    /// it, it is not kept.
    pub(crate) fn clipboard_has_come(&mut self, text: Option<String>) {
        if self.clipboard == Clipboard::Awaited {
            self.clipboard = Clipboard::HasCome(text);
        }
    }

    /// What the clipboard held, for the row that waited for it. `None` when the window has not said, and
    /// from then on: another paste is to ask again.
    pub(crate) fn use_the_clipboard(&mut self) -> Option<Option<String>> {
        self.to_paste_over.clear();
        match std::mem::take(&mut self.clipboard) {
            Clipboard::HasCome(text) => Some(text),
            Clipboard::NotAskedFor | Clipboard::Awaited => None,
        }
    }

    /// The row that asked for the clipboard has ended: what comes, or has come, is for nobody.
    pub(crate) fn forget_the_clipboard(&mut self) {
        self.clipboard = Clipboard::NotAskedFor;
        self.to_paste_over.clear();
    }

    /// Others have made `changes` while the clipboard is awaited.
    pub(crate) fn follow_what_to_paste_over(&mut self, changes: &[WireBlockChange]) {
        for covered in &mut self.to_paste_over {
            *covered = covered.and_then(|covered| covered.left_after(changes));
        }
    }

    /// Whether the clipboard was to be pasted over a text of which nothing is left.
    pub(crate) fn has_lost_what_to_paste_over(&self) -> bool {
        self.to_paste_over.contains(&None)
    }

    /// Has the place of each click and drag in line go where `moved` says: the text has changed.
    pub(crate) fn move_the_places_in_line(&mut self, moved: impl Fn(Position) -> Option<Position>) {
        for (next, _) in &mut self.in_line {
            if let InLine::Pointed(pointed) = next {
                *pointed = pointed.clone().with_its_place(&moved);
            }
        }
    }

    /// Has every place kept here go where `through` has it, now that the blocks are others: the clicks and
    /// drags in line, what the clipboard is to be pasted over, and the landings that wait for a document.
    pub(crate) fn carry_the_places(&mut self, through: &ThroughTheList) {
        self.move_the_places_in_line(|at| through.place(at));
        for covered in &mut self.to_paste_over {
            *covered = covered.and_then(|covered| covered.carried(through));
        }
        let landings = std::mem::take(&mut self.landings).into_iter();
        self.landings = landings
            .filter_map(|landing| landing.carried(through))
            .collect();
    }

    /// The list has nothing to give, or the block that was to be added is not there to type in, and
    /// what was typed in line behind it was for its line or for that block. All of it is let go, as a letter of
    /// one is a command where the prompt has closed. A click has a place of its own, and stays.
    pub(crate) fn let_go_of_the_keys_in_line(&mut self) {
        self.in_line
            .retain(|(next, _)| matches!(next, InLine::Pointed(_)));
    }

    /// A question opens that nobody had read when what is in line was pressed. All of it is let go, a click too, as
    /// that would close the question.
    pub(crate) fn let_go_of_all_in_line(&mut self) {
        self.in_line.clear();
    }

    /// The line goes on in the other buffer: gives what is in it, which is then in line here no more. A click or a drag
    /// was at a place in the text here, and what was typed for a text that is gone has none at all: those are let go.
    pub(crate) fn take_the_keys_in_line(&mut self) -> Vec<InLine> {
        let goes_along = |(next, key_target): &(InLine, KeyTarget)| {
            let has_its_own_place = matches!(next, InLine::Pointed(_) | InLine::CompositionBegun);
            *key_target == KeyTarget::Current && !has_its_own_place
        };
        let in_line = std::mem::take(&mut self.in_line).into_iter();
        in_line.filter(goes_along).map(|(next, _)| next).collect()
    }

    /// The text of the first cursor is shown no more. The row that waits was typed for it, and so was all that is
    /// in line. A click has a place of its own.
    pub(crate) fn what_waits_was_typed_for_what_is_gone(&mut self) {
        let row = self.paused.take();
        self.paused = row.map(|row| row.with_key_target(KeyTarget::Gone));
        for (next, key_target) in &mut self.in_line {
            if !matches!(next, InLine::Pointed(_)) {
                *key_target = KeyTarget::Gone;
            }
        }
    }

    // --- Lists that are taken while an answer is awaited ---

    /// A list was taken while edits, an undo or a redo had no answer. They land through it.
    pub(crate) fn remember_the_list(&mut self, list: ListInFlight) {
        self.lists.push(list);
    }

    /// Whether edits are wanted or awaited, which a list that is taken now is to be remembered for.
    pub(crate) fn has_edits_with_no_answer(&self) -> bool {
        matches!(self.wanted, Some(Wanted::Edits { .. }))
            || matches!(self.awaited, Some(Asked::Typed(_)))
    }

    /// The lists that were taken since what has its answer now was asked for: edits, an undo or a redo.
    pub(crate) fn lists_since_it_was_asked(&mut self) -> Vec<ListInFlight> {
        std::mem::take(&mut self.lists)
    }

    /// `reply` has changes that the core made after a list it has not told of yet. It is kept, and its answer
    /// is awaited still, until that has come.
    pub(crate) fn keep_until_the_list(&mut self, reply: Reply) {
        self.ahead_of_the_list = Some(reply);
    }

    /// Whether a reply is kept so.
    pub(crate) fn waits_for_a_list(&self) -> bool {
        self.ahead_of_the_list.is_some()
    }

    /// The reply that was kept, to be judged once more. It is kept no longer.
    pub(crate) fn reply_kept_until_the_list(&mut self) -> Option<Reply> {
        self.ahead_of_the_list.take()
    }

    // --- Reading the document again ---

    /// Something has shown that the copy is not in step. A document on its way will do: what was told
    /// before it came is in it.
    pub(crate) fn read_again(&mut self) {
        if !self.awaits_the_document() {
            self.reading = Reading::Needed;
        }
    }

    /// Whether the document is to be read again, and was not asked for yet.
    pub(crate) fn is_to_read_again(&self) -> bool {
        self.reading == Reading::Needed
    }

    /// Something in the copy is in doubt, and can wait a moment. A reading that comes sooner will do.
    pub(crate) fn read_in_a_moment(&mut self) {
        if !self.awaits_the_document() && self.reading == Reading::NotNeeded {
            self.reading = Reading::InAMoment;
        }
    }

    pub(crate) fn is_to_read_in_a_moment(&self) -> bool {
        self.reading == Reading::InAMoment
    }

    fn awaits_the_document(&self) -> bool {
        matches!(self.awaited, Some(Asked::DocumentAgain))
    }

    /// Has the document read again, and keeps `landings`, which are places in the text it will have.
    pub(crate) fn read_again_and_land(&mut self, landings: Vec<Landing>) {
        self.landings = landings;
        self.line_kept = None;
        self.read_again();
    }

    /// Has the document read again, and the first head stay on the line `kept` then. Where no block has that line, it
    /// goes to `otherwise`.
    pub(crate) fn read_again_and_keep_the_line(&mut self, kept: LineKept, otherwise: Position) {
        self.read_again_and_land(vec![Landing::at(otherwise)]);
        self.line_kept = Some(kept);
    }

    /// The line that the first head stays on, which waits no more. Mostly there is none.
    pub(crate) fn line_that_waited(&mut self) -> Option<LineKept> {
        self.line_kept.take()
    }

    /// The landings that waited for the document, which wait no more. Mostly there are none.
    pub(crate) fn landings_that_waited(&mut self) -> Vec<Landing> {
        std::mem::take(&mut self.landings)
    }

    /// Where the first cursor goes once the document has been read, or `None` where it stays where it is.
    pub(crate) fn first_landing(&self) -> Option<Position> {
        self.landings.first().map(|landing| landing.at)
    }

    // --- Having the core look at the disk ---

    /// Has the core look at the disk. Asked for twice before it is sent, it is sent once.
    pub(crate) fn have_the_core_look(&mut self) {
        self.look = Look::Wanted;
    }
}

impl Turns {
    /// Those left once one is asked for.
    fn after_one(self) -> Option<Turns> {
        (self.times > 1).then_some(Turns {
            times: self.times - 1,
            ..self
        })
    }
}

/// The request to make the edits of `planned` in `group`. With `None` they begin an undo of their own.
fn request_to_type(document: &str, planned: &PlannedEdits, group: Option<u64>) -> Request {
    Request::TypeInBlocks {
        document: document.to_string(),
        edits: planned.edits.clone(),
        group,
    }
}

fn request_to_turn(document: &str, way: Way) -> Request {
    let document = document.to_string();
    match way {
        Way::Undo => Request::Undo { document },
        Way::Redo => Request::Redo { document },
    }
}

fn request_to_save(document: &str) -> Request {
    Request::SaveDocument {
        document: document.to_string(),
    }
}

fn request_for_the_nodes(document: &str, file: &str) -> Request {
    Request::NodesToAdd {
        document: document.to_string(),
        file: file.to_string(),
    }
}

/// The new file is empty: what is typed in its block is its text.
fn request_to_create(file: &str) -> Request {
    Request::CreateFile {
        file: file.to_string(),
        text: String::new(),
    }
}

fn request_to_remove(document: &str, block: u64) -> Request {
    Request::RemoveBlock {
        document: document.to_string(),
        block,
    }
}

fn request_to_remove_all(document: &str) -> Request {
    Request::RemoveAllBlocks {
        document: document.to_string(),
    }
}

fn request_to_delete(document: &str, definition: DefinitionToDelete) -> Request {
    Request::DeleteDefinition {
        document: document.to_string(),
        file: definition.file,
        node: definition.node,
        lines_hash: definition.lines_hash,
    }
}

pub(crate) fn request_to_read(document: &str) -> Request {
    Request::DocumentText {
        document: document.to_string(),
    }
}
