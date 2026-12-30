//! Deleting the definition at the cursor: which one it is, the question, and the answer.

use sorcerer_ide::protocol::messages::{
    Answer, Reply, Request, WireBlockChange, WireDefinition, WireRefusal,
};

use crate::actions::action::{Action, End};
use crate::actions::row::Ran;
use crate::actions::run::cannot_run_text;
use crate::out_of_date::why_out_of_date;
use crate::question::{AfterAYes, Question};
use crate::review_step::ReviewStep;
use crate::view::View;
use crate::view::given_indents::DoneWith;

/// How often the core is asked for the definition while it is still reading the file.
const MOST_LOOKS: usize = 3;

const STILL_BEING_READ: &str = "the file is still being read";
const DOES_NOT_PARSE: &str = "the file does not parse, so no definition is found";
const NO_DEFINITION: &str = "no definition here";
const SHARES_A_LINE: &str = "the definition shares a line with other code, so it cannot be deleted";

/// Shown when the core answers with something else than a definition, which it never does.
const NO_ANSWER_ABOUT_A_DEFINITION: &str = "the core did not say what definition is here";

const DEFINITION_CHANGED: &str = "the definition changed, nothing was deleted";

/// Shown where the core cannot follow the definition through what was done to the file.
const FILE_CHANGED: &str = "the file changed, nothing was deleted";

/// Shown when the core answers with something else than what it deleted, which it never does.
const NO_ANSWER_TO_DELETING: &str = "the core did not say whether the definition was deleted";

impl View {
    /// The question, while it is open. Nothing but an answer to it runs then.
    pub(crate) fn question(&self) -> Option<&Question> {
        self.keys.question()
    }

    /// Opens `question`. Every question opens here: what was pressed before nobody had read it is no answer to it and is
    /// let go, a click too. With `x x y` pressed at once in the panel, the second `x` may ask whether to delete a file, and
    /// the `y` is then for nothing.
    pub(super) fn open_the_question(&mut self, question: Question) {
        self.exchange.let_go_of_all_in_line();
        self.keys.set_question(Some(question));
    }

    /// Closes the question, if it is open.
    pub(crate) fn close_the_question(&mut self) {
        self.keys.set_question(None);
    }

    // --- Which definition it is ---

    /// Asks the core which definition is at the first head, for the question whether to delete it. A count is for
    /// nothing here and is given up. An indent that nobody typed after goes out first, as before a block does: the
    /// change it is of is over once something is deleted.
    pub(crate) fn ask_whether_to_delete(&mut self) -> Ran {
        if self.take_out_the_indents(DoneWith::All) {
            return Ran::PausesAndRunsAgain;
        }
        self.drop_what_waits();
        match self.request_for_the_definition() {
            Ok(request) => {
                self.exchange.ask_for_the_definition(request, 1);
                Ran::Pauses
            }
            Err(why) => {
                self.give_notice(why);
                Ran::GivesUp
            }
        }
    }

    /// The request for the definition at the first head in the text as it is now, or why there is none to ask for.
    fn request_for_the_definition(&self) -> Result<Request, String> {
        let head = self.first_head();
        let its_block = head.and_then(|head| {
            self.blocks()
                .iter()
                .find(|block| block.number == head.block)
        });
        let (Some(head), Some(block)) = (head, its_block) else {
            return Err(cannot_run_text(&Action::DeleteDefinition));
        };
        if let Some(why) = why_out_of_date(block) {
            return Err(why.refusal_text(&block.file));
        }
        Ok(Request::DefinitionAt {
            document: self.document.copy().name().to_string(),
            block: block.number,
            version: block.version.clone(),
            last_change: block.last_change,
            finding: block.finding,
            byte: head.byte,
        })
    }

    /// Takes the answer to look number `look`: opens the question, looks again, or says why there is none. A refusal
    /// may be of a text that is not there any more, as after an undo that made two blocks one. So the document is
    /// read before the next look.
    pub(super) fn take_the_definition(&mut self, look: usize, reply: &Reply) {
        match reply {
            Reply::Ok(Answer::Definition {
                found: Some(definition),
            }) => self.ask_about(definition),
            Reply::Ok(Answer::Definition { found: None }) => self.ask_nothing_saying(NO_DEFINITION),
            Reply::Ok(_) => self.ask_nothing_saying(NO_ANSWER_ABOUT_A_DEFINITION),
            Reply::Refused(refusal) => match refusal.reason.as_str() {
                "not_read_yet" if look < MOST_LOOKS => self.look_again(look + 1),
                "not_read_yet" => self.ask_nothing_saying(STILL_BEING_READ),
                "not_parsing" => self.ask_nothing_saying(DOES_NOT_PARSE),
                _ if look < MOST_LOOKS => {
                    self.exchange.read_again();
                    self.look_again(look + 1);
                }
                _ => self.ask_nothing_saying(&refusal.text),
            },
        }
    }

    fn look_again(&mut self, look: usize) {
        match self.request_for_the_definition() {
            Ok(request) => self.exchange.ask_for_the_definition(request, look),
            Err(why) => self.ask_nothing_saying(&why),
        }
    }

    /// While the core is still to be asked for the definition, the cursor may move with its text, and the document
    /// may be read. It is asked for what is at the cursor then.
    pub(super) fn ask_for_the_definition_where_the_cursor_is(&mut self) {
        if let Some(look) = self.exchange.look_to_be_sent() {
            self.look_again(look);
        }
    }

    /// Asks whether to delete `definition`, if it can be.
    fn ask_about(&mut self, definition: &WireDefinition) {
        match Question::about(definition) {
            Some(question) => self.open_the_question(question),
            None => self.ask_nothing_saying(SHARES_A_LINE),
        }
    }

    /// There is nothing to ask, and the row that waits ends with `why`. The keys in line were pressed for the
    /// question.
    fn ask_nothing_saying(&mut self, why: &str) {
        self.exchange.let_go_of_the_keys_in_line();
        self.end_the_row_saying(why.to_string());
    }

    // --- The answer ---

    /// Closes the question, and has the core do what it is about. What is pressed from now on is for where the
    /// cursor is after that.
    pub(crate) fn do_what_was_asked_about(&mut self) -> Ran {
        let Some(question) = self.question().cloned() else {
            return Ran::GivesUp;
        };
        self.close_the_question();
        match question.after_a_yes {
            AfterAYes::Delete(definition) => {
                self.exchange.ask_to_delete(definition);
                Ran::Pauses
            }
            AfterAYes::Decide { decision, rows } => self.have_the_rows_decided(decision, rows),
            AfterAYes::ForgetTask(task) => {
                let step = ReviewStep::ForgetTask(task);
                self.exchange.ask_about_the_review(step);
                Ran::Pauses
            }
        }
    }

    pub(super) fn take_what_became_of_the_deletion(&mut self, reply: &Reply) {
        match reply {
            Reply::Ok(Answer::DefinitionDeleted { changes, .. }) => {
                self.go_on_without_the_definition(changes);
            }
            Reply::Ok(_) => self.go_on_with_the_definition(NO_ANSWER_TO_DELETING.to_string()),
            Reply::Refused(refusal) => self.go_on_with_the_definition(not_deleted_text(refusal)),
        }
    }

    /// The definition is deleted by the last of `changes`. The cursor is where its text was, and the document is read
    /// again, as blocks may have gone with it. If the cursor's own did, the cursor goes on from there to the nearest
    /// line, as where a person takes a block out (see `carry_the_places`).
    fn go_on_without_the_definition(&mut self, changes: &[WireBlockChange]) {
        self.exchange.the_paused_row_has_moved_a_head();
        self.take_changes(changes);
        self.collapse_selections(End::Head);
        self.keep_the_head_in_sight();
        self.go_on_from_a_blank_block();
        self.exchange.read_again();
    }

    /// What was done has left nothing but blanks in the block with the first head: the core then takes it out. The
    /// document is read before anything else is done, so that the cursor and what is typed next go to the same place
    /// however soon the core tells of it.
    pub(super) fn go_on_from_a_blank_block(&mut self) {
        let Some(head) = self.first_head() else {
            return;
        };
        let mut blocks = self.blocks().iter();
        let block = blocks.find(|block| block.number == head.block);
        if block.is_some_and(|block| block.text.trim().is_empty()) {
            self.exchange.has_gone_with_its_text(head.block);
            self.exchange.read_again();
        }
    }

    /// Nothing is deleted: says `why`. The document is read again, as what was told of meanwhile was passed over.
    /// The keys in line were typed for what was to come in the place of the definition. They do all that they do,
    /// but for their edits.
    fn go_on_with_the_definition(&mut self, why: String) {
        self.exchange.read_again();
        self.end_the_row_saying(why);
        self.let_go_of_what_was_typed_for_it();
    }
}

/// What the status row says of `refusal`: that the definition changed while the question was open, or what the core
/// says.
fn not_deleted_text(refusal: &WireRefusal) -> String {
    match refusal.reason.as_str() {
        "node_changed" | "node_gone" => DEFINITION_CHANGED.to_string(),
        "read_again" => FILE_CHANGED.to_string(),
        _ => refusal.text.clone(),
    }
}
