//! An action as a value: a name and its arguments, with a text form that reads back.
//!
//! The text form is the name, then its arguments, separated by spaces, in snake case:
//! `move next_word_start`, `select inside (`, `collapse start`, `count_digit 3`,
//! `set prompt open`, `register +`, `insert_text x`. The words of every argument live in the
//! tables below, and both reading and writing use those tables, so the two cannot drift apart.

use sorcerer_ide::protocol::messages::{WireDirection, WireToMake, WireWhat};

use crate::buffers::Buffer;

/// Where a motion goes. `move left` and `extend line_end` take one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Target {
    Left,
    Right,
    /// As `Left`, but at a line's start it is where the head is.
    LeftOrStay,
    /// As `Right`, but on an empty line it is where the head is.
    RightOrStay,
    /// After the character the head is on, to type there. An empty line has none, and the head stays.
    PastTheCharacter,
    Up,
    Down,
    NextWordStart,
    /// The start of the next word, but no further than the end of the line the last word is on.
    NextWordStartOrLineEnd,
    /// As `NextWordStartOrLineEnd`. An operator takes the whole lines where it goes over more than one
    /// and would leave no more than blanks on them.
    NextWordStartOrLinesLeftBlank,
    PreviousWordStart,
    /// The start of the word before. An operator takes whole lines where it comes from the start
    /// of a line and only blanks are before that word.
    PreviousWordStartOrWholeLines,
    /// As `PreviousWordStartOrWholeLines`, but an operator also takes the whole lines where it goes over
    /// more than one and would leave no more than blanks on them.
    PreviousWordStartOrLinesLeftBlank,
    NextWordEnd,
    /// As `NextWordEnd`, but at the document's end it is where the head is.
    NextWordEndOrStay,
    /// As `NextWordEnd`. An operator takes the whole lines where it goes over more than one and would
    /// leave no more than blanks on them.
    NextWordEndOrLinesLeftBlank,
    /// The last character of the run the head is in, of a word, of other marks, or of the blanks on its
    /// line. With a count it is the end of the last of so many words. On an empty line the head stays.
    EndOfTheRun,
    /// As `EndOfTheRun` from a word or a mark. From a blank or an empty line as `NextWordStartOrLineEnd`,
    /// but where the document ends the head stays. In `one   two`, from the `o` it is the `e`, and an
    /// operator takes that too; from the first blank it is the `t`, and an operator takes the blanks.
    EndOfTheRunOrNextWordStart,
    LineStart,
    FirstNonBlank,
    /// As `FirstNonBlank`, but on a line of blanks it is after them, to type there.
    FirstNonBlankOrLineEnd,
    LineEnd,
    /// As `LineEnd`. An operator takes the whole lines where it goes over more than one and would leave
    /// no more than blanks on them.
    LineEndOrLinesLeftBlank,
    FirstLine,
    Line,
    /// The last of as many characters as the count says, the head's own the first: with 3, two to
    /// the right. With no count the head stays.
    LastCharacterOfTheCount,
    /// The last of as many lines as the count says, the head's own the first: with 3, two down.
    /// With no count the head stays.
    LastLineOfTheCount,
    /// On the next such character on the line. `None` until a character is given.
    ToCharacter(Option<char>),
    /// Just before the next such character on the line. `None` until a character is given.
    BeforeCharacter(Option<char>),
    HalfWindowDown,
    HalfWindowUp,
    /// The next match of what was looked for last, and behind the last one the first.
    NextMatch,
    /// The match before, and before the first one the last.
    PreviousMatch,
    /// The first line of the next place that agents changed and no person has reviewed, in any block. There is none
    /// behind the last.
    NextToReview,
    /// The first line of the place before.
    PreviousToReview,
}

/// A pair of marks around text, named by its opening mark (`(`, `[`, `{`) or, for quotes, `"`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Pair {
    Round,
    Square,
    Curly,
    Quote,
}

/// A piece of text around the head. `select inside_word` and `select around (` take one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Object {
    Line,
    InsideWord,
    /// The word as an operator takes it. An empty line gives no text, and with a count that ends on one
    /// it is whole lines when only blanks are before the first word.
    InsideWordOrWholeLines,
    /// As `InsideWordOrWholeLines`, but also the whole lines where it goes over more than one and would
    /// leave no more than blanks on them.
    InsideWordOrLinesLeftBlank,
    AroundWord,
    /// As `AroundWord`, but the whole lines where it goes over more than one and would leave no more
    /// than blanks on them.
    AroundWordOrLinesLeftBlank,
    Inside(Pair),
    /// What is inside the pair, less a line end that is its last character: in `(a` with `)` on the
    /// line below it is `a`. Whole lines keep theirs.
    InsideBeforeLineEnd(Pair),
    Around(Pair),
    /// As `Around`, but the whole lines where it goes over more than one and would leave no more than
    /// blanks on them.
    AroundOrLinesLeftBlank(Pair),
}

/// An end of a selection. `collapse start` makes each selection empty at its start.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum End {
    Start,
    End,
    Head,
    /// Where a cursor goes that leaves a selection of whole lines, which is on the first of them:
    /// the head when that is on a line above the anchor, and otherwise the start of the anchor's
    /// line.
    FirstLine,
}

/// What an operator does with the text it takes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OperatorName {
    /// Puts it on the clipboard.
    Copy,
    /// Puts it on the clipboard and takes it out. Whole lines go with their line ends.
    Delete,
    /// As `Delete`, but whole lines leave one line to type on, which has the indent of the first.
    Change,
    /// Moves whole lines by one level of indentation, or a selection by as many as the count says. It copies
    /// nothing.
    Shift(Sideways),
}

/// The way that lines are shifted.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Sideways {
    Right,
    Left,
}

/// A side of a line. `open_line above` makes a line above the cursor's.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Side {
    Below,
    Above,
}

/// Where text is pasted at a cursor: characters after or before the one it is on, and lines below or
/// above its line. Over a selection both put it in the same place, and `after` copies what it takes the place
/// of.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Place {
    After,
    Before,
}

/// What a key does about a panel: that of what agents changed, over the document, or the tree of the files, beside it.
/// or the versions of a definition, over it. `Review`, `Tree` and `History` open one while none is open. Each of the
/// others can run only while the panel is open that it is for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PanelAction {
    /// Opens the panel of what agents changed, over the whole window.
    Review,
    /// Opens the tree of the files at the left of the text, as it was when it closed.
    Tree,
    /// Opens the versions of the definition at the first cursor, over the whole window, where the core has kept some.
    History,
    /// Goes to another row, in any panel.
    Row(RowStep),
    /// Shows what is below the row with the cursor, or hides it, in any panel: the lines of a change, the rows below a
    /// header, what is in a folder or a file, or the whole text of a version.
    OpenRow,
    /// In the review, accepts the row as it was read: its lines are reviewed. On a header it is asked first, for all rows
    /// below.
    Accept,
    /// Puts back what was there before the agents changed it, in the same way. It is asked first where a file goes.
    Reject,
    /// Closes the review and goes to the row's first line, in a block that is added if no other shows it.
    GoToCode,
    /// Shows what is to review now, or has what is open in the tree read again, or the versions of the definition.
    ReadAgain,
    /// In the history, closes the panel and puts the text of the version at the cursor in the place of the definition's. On
    /// what is in the code now it only closes the panel, and says so.
    BringBack,
    /// Has the core stop the agent of the task at the cursor. What it changed stays. Elsewhere it does nothing.
    StopTask,
    /// In the tree, opens the folder or the file with the cursor. Where that is open it goes to the first row in it.
    GoIn,
    /// In the tree, closes the folder or the file with the cursor. Elsewhere it goes to the row that this one is in.
    GoOut,
    /// In the tree, has the document show the definition or the whole file with the cursor, below the block that the text's
    /// cursor is in, and puts that cursor there. A folder it opens or closes, and no more of its row of actions runs.
    TakeRow,
    /// In the tree, opens or closes the folder or the file with the cursor. A definition it has the document show, as
    /// `TakeRow` does, or takes its block out where the document has one of it alone.
    ToggleRow,
    /// In the tree, puts the cursor on the row that was clicked. Elsewhere, and where that row is gone, it cannot run.
    RowAtPointer,
    /// Closes the panel that is open.
    Close,
}

/// How the cursor of the panel goes on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RowStep {
    Down,
    Up,
    /// Moves the window by half of it, and the cursor only where it would be left behind.
    HalfWindowDown,
    HalfWindowUp,
    First,
    Last,
}

/// What a person does about the agents where they write: in the notes, and in the code that agents changed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AgentAction {
    /// Makes an empty block in the notes, for what a person writes next: below the block with the cursor and all that
    /// belongs to it. An empty block that nobody was asked about becomes it.
    Insert(WireToMake),
    /// Makes an empty note in notes that show no block. With a block there it cannot run, so its key is free for what it does
    /// in a text.
    FirstNote,
    /// Gives the block with the cursor to an agent, a question or a task of the notes. On one that is done it goes to its
    /// code.
    GiveBlock,
    /// Closes the block with the cursor to its header, or opens it again.
    Fold,
    /// Moves the block with the cursor one place this way, with the exchange that it is in.
    MoveBlock(WireDirection),
    /// Goes to the first change to review that the agent of the task with this number made.
    CodeOfTask(u64),
    /// Shows what an agent offers that worked on the block of the notes with this number, or on what the block is the answer to.
    /// Goes to the first place.
    ShowOffered(u64),
    /// Goes to a line of the code: where something was asked, or where the cursor was in the same code in the notes. The
    /// file may have changed since something was asked there.
    CodeAt {
        file: String,
        /// The first and the last line of the definition, or of what was asked about.
        lines: (usize, usize),
        /// The one of them that the cursor goes to.
        line: usize,
    },
    /// Accepts the changes of agents that are marked on the lines with the selections.
    KeepHere,
    /// Rejects them: the lines of before come back.
    TakeBackHere,
    /// Opens the prompt for a question to an agent, about what is selected or the definition around the first head. It is
    /// given as `GiveTask` gives a task, and its agent changes nothing.
    AskQuestion,
}

/// What a person does about the two panes of the window: the code at the left and the notes at the right.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PaneAction {
    /// Gives the keys to the notes, and from the notes to the code. With one pane it shows that one in the place of the
    /// other.
    Other,
    /// Shows the second pane beside the one that has the keys, or takes it off the screen. The keys stay where they are.
    Both,
    /// Gives the keys to the pane of this buffer, while there are two.
    To(Buffer),
}

/// One thing the editor can be asked to do.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Action {
    Move(Target),
    Extend(Target),
    Select(Object),
    Collapse(End),
    Operator(OperatorName),
    Copy,
    /// Takes out what the selections cover, and never waits for a motion.
    Delete,
    /// Takes out what the selections cover, but of whole lines leaves one to type on. It never waits for
    /// a motion.
    Change,
    /// Shifts the lines of what is selected, or the cursor's, by as many levels as the count says. What is
    /// selected stays so.
    Shift(Sideways),
    /// Puts the text of the clipboard beside each cursor, or in place of what is selected.
    Paste(Place),
    /// Names the clipboard, `+` or `"`, for the next copy, delete, change or paste, which uses it anyway: there is
    /// no other. `None` until a character is given.
    Register(Option<char>),
    CountDigit(u8),
    /// Sets a context the mapping declared: `set prompt open`.
    Set {
        context: String,
        value: String,
    },
    Cancel,
    /// Takes out the character before the cursor, or the line end before it at a line's start. With only blanks
    /// before it on its line they go back to the last stop of the indentation.
    DeleteBack,
    /// Puts blanks before the cursor up to the next stop of the indentation, as typed text: up to column 8 from
    /// column 5 with a level of 4. In a block that is indented by tabs it is one tab.
    Indent,
    /// Ends the line at the cursor and goes on typing on a new one, indented as its place calls for. Between an
    /// opening bracket and its closing one that is a line of its own, and the closing one goes below it.
    BreakLine,
    /// Makes an empty line on this side of the cursor's, indented as its place calls for, and goes to it.
    OpenLine(Side),
    /// Takes the newest change back, or as many as the count says.
    Undo,
    /// Makes the change that was undone last again, or as many as the count says.
    Redo,
    /// Makes the last change again where the cursor is, with its count or the one that waits.
    Repeat,
    /// Writes every file of the document that has unsaved edits to the disk.
    Save,
    /// Writes what is unsaved of the notes to the disk, and no source file whose code they show. It is done as a person
    /// leaves the notes.
    SaveNotes,
    ShowKeys,
    /// Closes the list of keys that a person has opened. It cannot run while that is closed.
    HideKeys,
    AskAction,
    /// Opens the prompt for a text to look for, which is found as it is typed.
    Search,
    /// Opens the list of the document's lines, which the prompt's line narrows to those with every word of it.
    SearchLines,
    /// Takes away the marks of what was looked for. It cannot run while there are none.
    HideMatches,
    /// Text for the prompt while it is open, and otherwise for the document. `None` until a
    /// character is given.
    InsertText(Option<String>),
    /// Has the text of the clipboard typed: the row goes on with an `InsertText` of it.
    InsertClipboard,
    PromptAccept,
    PromptCancel,
    PromptDeleteBack,
    /// Opens the list to add from, with the files of the repository. Its line is the prompt's, so what a
    /// mapping binds for the prompt holds in it.
    AddToDocument,
    /// Opens the list of every definition or every file of the repository, which the prompt's line finds by a few letters.
    /// `PromptAccept` shows the chosen one in the document and goes to it.
    Find(WireWhat),
    /// Opens the prompt for the path of a new file, which begins with the folder of the first head's file. `PromptAccept`
    /// makes it, shows it in the document and goes to it. A file that is there already is only shown.
    NewFile,
    /// Takes the block with the first head out of the document. Its file stays as it is.
    RemoveFromDocument,
    /// Takes every block out of the document at once. One `Undo` brings them all back.
    RemoveAllFromDocument,
    /// Shows the whole file of the block with the first head in its place, and from a whole file goes back to the blocks
    /// that it took the place of. The cursor stays on its line of the file.
    WholeFile,
    /// Asks in the status row whether to delete the definition around the first head, out of its file. Until that is
    /// answered every key but one bound to `AnswerYes`, and a click, is a `Cancel`, which closes the question.
    DeleteDefinition,
    /// Opens the prompt for an instruction to an agent, about what is selected or the definition around the first head.
    /// `PromptAccept` has the core start an agent on it, and the prompt closes once it did.
    GiveTask,
    /// Shows a buffer, or gives it the keys. What is left of its row runs where the keys are then, and so do those that
    /// were pressed behind it. The notes are saved when they are left.
    Pane(PaneAction),
    /// Deletes what the question is about. It cannot run while none is open.
    AnswerYes,
    /// Chooses the next row of the list that can be chosen, or stays at the last.
    ChooseNext,
    /// Chooses the one before, or stays at the first.
    ChoosePrevious,
    PlaceCursor,
    DragSelection,
    ScrollWithWheel,
    /// Opens a panel, closes it, or does something in the one that is open.
    Panel(PanelAction),
    /// What is done about the agents in the text.
    Agent(AgentAction),
    /// Opens the list of the window's color themes. `PromptAccept` has the window paint in the chosen one.
    ChooseTheme,
    Quit,
}

const MOVE: &str = "move";
const EXTEND: &str = "extend";
const SELECT: &str = "select";
const COLLAPSE: &str = "collapse";
const OPERATOR: &str = "operator";
const OPEN_LINE: &str = "open_line";
const PASTE: &str = "paste";
const REGISTER: &str = "register";
const COUNT_DIGIT: &str = "count_digit";
const SET: &str = "set";
const INSERT_TEXT: &str = "insert_text";
const ROW: &str = "row";
const CODE_OF_TASK: &str = "code_of_task";
const SHOW_OFFERED: &str = "show_offered";
const CODE_AT: &str = "code_at";
const MOVE_BLOCK: &str = "move_block";

/// The actions that take no argument, with their names.
static PLAIN: &[(&str, Action)] = &[
    ("copy", Action::Copy),
    ("delete", Action::Delete),
    ("change", Action::Change),
    ("shift_right", Action::Shift(Sideways::Right)),
    ("shift_left", Action::Shift(Sideways::Left)),
    ("cancel", Action::Cancel),
    ("delete_back", Action::DeleteBack),
    ("indent", Action::Indent),
    ("break_line", Action::BreakLine),
    ("undo", Action::Undo),
    ("redo", Action::Redo),
    ("repeat", Action::Repeat),
    ("save", Action::Save),
    ("save_notes", Action::SaveNotes),
    ("show_keys", Action::ShowKeys),
    ("hide_keys", Action::HideKeys),
    ("ask_action", Action::AskAction),
    ("search", Action::Search),
    ("search_lines", Action::SearchLines),
    ("hide_matches", Action::HideMatches),
    ("insert_clipboard", Action::InsertClipboard),
    ("prompt_accept", Action::PromptAccept),
    ("prompt_cancel", Action::PromptCancel),
    ("prompt_delete_back", Action::PromptDeleteBack),
    ("add_to_document", Action::AddToDocument),
    ("find_definition", Action::Find(WireWhat::Definitions)),
    ("find_file", Action::Find(WireWhat::Files)),
    ("find_text", Action::Find(WireWhat::Lines)),
    ("new_file", Action::NewFile),
    ("remove_from_document", Action::RemoveFromDocument),
    ("remove_all_from_document", Action::RemoveAllFromDocument),
    ("whole_file", Action::WholeFile),
    ("delete_definition", Action::DeleteDefinition),
    ("give_task", Action::GiveTask),
    ("ask_question", Action::Agent(AgentAction::AskQuestion)),
    ("other_buffer", Action::Pane(PaneAction::Other)),
    ("both_panes", Action::Pane(PaneAction::Both)),
    ("to_the_code", Action::Pane(PaneAction::To(Buffer::Code))),
    ("to_the_notes", Action::Pane(PaneAction::To(Buffer::Notes))),
    ("keep_here", Action::Agent(AgentAction::KeepHere)),
    ("take_back_here", Action::Agent(AgentAction::TakeBackHere)),
    ("first_note", Action::Agent(AgentAction::FirstNote)),
    (
        "insert_note",
        Action::Agent(AgentAction::Insert(WireToMake::AText)),
    ),
    (
        "insert_question",
        Action::Agent(AgentAction::Insert(WireToMake::AQuestion)),
    ),
    (
        "insert_task",
        Action::Agent(AgentAction::Insert(WireToMake::ATask)),
    ),
    ("give_block", Action::Agent(AgentAction::GiveBlock)),
    ("fold", Action::Agent(AgentAction::Fold)),
    ("answer_yes", Action::AnswerYes),
    ("choose_next", Action::ChooseNext),
    ("choose_previous", Action::ChoosePrevious),
    ("place_cursor", Action::PlaceCursor),
    ("drag_selection", Action::DragSelection),
    ("scroll_with_wheel", Action::ScrollWithWheel),
    ("review", Action::Panel(PanelAction::Review)),
    ("tree", Action::Panel(PanelAction::Tree)),
    ("history", Action::Panel(PanelAction::History)),
    ("open_row", Action::Panel(PanelAction::OpenRow)),
    ("accept", Action::Panel(PanelAction::Accept)),
    ("reject", Action::Panel(PanelAction::Reject)),
    ("go_to_code", Action::Panel(PanelAction::GoToCode)),
    ("read_again", Action::Panel(PanelAction::ReadAgain)),
    ("bring_back", Action::Panel(PanelAction::BringBack)),
    ("stop_task", Action::Panel(PanelAction::StopTask)),
    ("go_in", Action::Panel(PanelAction::GoIn)),
    ("go_out", Action::Panel(PanelAction::GoOut)),
    ("take_row", Action::Panel(PanelAction::TakeRow)),
    ("toggle_row", Action::Panel(PanelAction::ToggleRow)),
    ("row_at_pointer", Action::Panel(PanelAction::RowAtPointer)),
    ("close_panel", Action::Panel(PanelAction::Close)),
    ("choose_theme", Action::ChooseTheme),
    ("quit", Action::Quit),
];

const TO_CHARACTER: &str = "to_character";
const BEFORE_CHARACTER: &str = "before_character";

/// The targets that take no character.
const TARGETS: &[(&str, Target)] = &[
    ("left", Target::Left),
    ("right", Target::Right),
    ("left_or_stay", Target::LeftOrStay),
    ("right_or_stay", Target::RightOrStay),
    ("past_the_character", Target::PastTheCharacter),
    ("up", Target::Up),
    ("down", Target::Down),
    ("next_word_start", Target::NextWordStart),
    (
        "next_word_start_or_line_end",
        Target::NextWordStartOrLineEnd,
    ),
    (
        "next_word_start_or_lines_left_blank",
        Target::NextWordStartOrLinesLeftBlank,
    ),
    ("previous_word_start", Target::PreviousWordStart),
    (
        "previous_word_start_or_whole_lines",
        Target::PreviousWordStartOrWholeLines,
    ),
    (
        "previous_word_start_or_lines_left_blank",
        Target::PreviousWordStartOrLinesLeftBlank,
    ),
    ("next_word_end", Target::NextWordEnd),
    ("next_word_end_or_stay", Target::NextWordEndOrStay),
    (
        "next_word_end_or_lines_left_blank",
        Target::NextWordEndOrLinesLeftBlank,
    ),
    ("end_of_the_run", Target::EndOfTheRun),
    (
        "end_of_the_run_or_next_word_start",
        Target::EndOfTheRunOrNextWordStart,
    ),
    ("line_start", Target::LineStart),
    ("first_non_blank", Target::FirstNonBlank),
    (
        "first_non_blank_or_line_end",
        Target::FirstNonBlankOrLineEnd,
    ),
    ("line_end", Target::LineEnd),
    (
        "line_end_or_lines_left_blank",
        Target::LineEndOrLinesLeftBlank,
    ),
    ("first_line", Target::FirstLine),
    ("line", Target::Line),
    (
        "last_character_of_the_count",
        Target::LastCharacterOfTheCount,
    ),
    ("last_line_of_the_count", Target::LastLineOfTheCount),
    ("half_window_down", Target::HalfWindowDown),
    ("half_window_up", Target::HalfWindowUp),
    ("next_match", Target::NextMatch),
    ("previous_match", Target::PreviousMatch),
    ("next_to_review", Target::NextToReview),
    ("previous_to_review", Target::PreviousToReview),
];

/// The objects that take no pair.
const OBJECTS: &[(&str, Object)] = &[
    ("line", Object::Line),
    ("inside_word", Object::InsideWord),
    ("inside_word_or_whole_lines", Object::InsideWordOrWholeLines),
    (
        "inside_word_or_lines_left_blank",
        Object::InsideWordOrLinesLeftBlank,
    ),
    ("around_word", Object::AroundWord),
    (
        "around_word_or_lines_left_blank",
        Object::AroundWordOrLinesLeftBlank,
    ),
];

const INSIDE: &str = "inside";
const INSIDE_BEFORE_LINE_END: &str = "inside_before_line_end";
const AROUND: &str = "around";
const AROUND_OR_LINES_LEFT_BLANK: &str = "around_or_lines_left_blank";

/// Makes an object of its pair: `Object::Inside` is one.
type ObjectOfAPair = fn(Pair) -> Object;

/// The objects that take a pair, each by its word.
const OBJECTS_OF_A_PAIR: &[(&str, ObjectOfAPair)] = &[
    (INSIDE, Object::Inside),
    (INSIDE_BEFORE_LINE_END, Object::InsideBeforeLineEnd),
    (AROUND, Object::Around),
    (AROUND_OR_LINES_LEFT_BLANK, Object::AroundOrLinesLeftBlank),
];

/// The pairs, each by its opening mark.
const PAIRS: &[(&str, Pair)] = &[
    ("(", Pair::Round),
    ("[", Pair::Square),
    ("{", Pair::Curly),
    ("\"", Pair::Quote),
];

const ENDS: &[(&str, End)] = &[
    ("start", End::Start),
    ("end", End::End),
    ("head", End::Head),
    ("first_line", End::FirstLine),
];

const SIDES: &[(&str, Side)] = &[("below", Side::Below), ("above", Side::Above)];

const PLACES: &[(&str, Place)] = &[("after", Place::After), ("before", Place::Before)];

const ROW_STEPS: &[(&str, RowStep)] = &[
    ("down", RowStep::Down),
    ("up", RowStep::Up),
    ("half_window_down", RowStep::HalfWindowDown),
    ("half_window_up", RowStep::HalfWindowUp),
    ("first", RowStep::First),
    ("last", RowStep::Last),
];

const DIRECTIONS: &[(&str, WireDirection)] =
    &[("up", WireDirection::Up), ("down", WireDirection::Down)];

/// The operators, each by its word, which is also the value of the context `waiting` while it waits.
const OPERATORS: &[(&str, OperatorName)] = &[
    ("copy", OperatorName::Copy),
    ("delete", OperatorName::Delete),
    ("change", OperatorName::Change),
    ("shift_right", OperatorName::Shift(Sideways::Right)),
    ("shift_left", OperatorName::Shift(Sideways::Left)),
];

impl OperatorName {
    /// The operator's word: `delete`.
    pub(crate) fn word(self) -> &'static str {
        word_of(OPERATORS, &self)
    }

    /// The words of all of them, `copy` first.
    pub(crate) fn words() -> impl Iterator<Item = &'static str> {
        OPERATORS.iter().map(|(word, _)| *word)
    }
}

impl Action {
    /// Reads an action from its text form.
    ///
    /// `of_text("move next_word_start")` is `Ok(Action::Move(Target::NextWordStart))`. A name
    /// that is none gives `Err("no action named moov")`; an argument that is none, a missing
    /// one or an extra one gives an `Err` that says which.
    pub fn of_text(text: &str) -> Result<Action, String> {
        let (name, rest) = text.split_once(' ').unwrap_or((text, ""));
        let words = words_of(rest);
        if let Some((_, action)) = PLAIN.iter().find(|(plain, _)| *plain == name) {
            return no_more_words(name, &words).map(|()| action.clone());
        }
        match name {
            MOVE => Target::of_rest(rest.trim_start_matches(' ')).map(Action::Move),
            EXTEND => Target::of_rest(rest.trim_start_matches(' ')).map(Action::Extend),
            SELECT => Object::of_words(&words).map(Action::Select),
            COLLAPSE => one_word(name, "an end", &words)
                .and_then(|word| value_of(ENDS, "end", word))
                .map(Action::Collapse),
            OPERATOR => one_word(name, "an operator", &words)
                .and_then(|word| value_of(OPERATORS, "operator", word))
                .map(Action::Operator),
            OPEN_LINE => one_word(name, "a side", &words)
                .and_then(|word| value_of(SIDES, "side", word))
                .map(Action::OpenLine),
            PASTE => one_word(name, "a place", &words)
                .and_then(|word| value_of(PLACES, "place", word))
                .map(Action::Paste),
            REGISTER => optional_character(name, rest).map(Action::Register),
            COUNT_DIGIT => one_word(name, "a digit", &words)
                .and_then(digit)
                .map(Action::CountDigit),
            ROW => one_word(name, "a step", &words)
                .and_then(|word| value_of(ROW_STEPS, "step", word))
                .map(|step| Action::Panel(PanelAction::Row(step))),
            CODE_OF_TASK => one_word(name, "a task", &words)
                .and_then(|word| number_for(name, word))
                .map(|task| Action::Agent(AgentAction::CodeOfTask(task))),
            SHOW_OFFERED => one_word(name, "a block", &words)
                .and_then(|word| number_for(name, word))
                .map(|block| Action::Agent(AgentAction::ShowOffered(block))),
            CODE_AT => code_at(rest),
            MOVE_BLOCK => one_word(name, "a direction", &words)
                .and_then(|word| value_of(DIRECTIONS, "direction", word))
                .map(|to| Action::Agent(AgentAction::MoveBlock(to))),
            SET => set_of_words(&words),
            INSERT_TEXT => Ok(Action::InsertText(
                (!rest.is_empty()).then(|| rest.to_string()),
            )),
            _ => Err(format!("no action named {name}")),
        }
    }

    /// The text form, which `of_text` reads back: `Action::CountDigit(3).text()` is
    /// `count_digit 3`.
    pub fn text(&self) -> String {
        match self {
            Action::Move(target) => format!("{MOVE}{}", target.text_after_space()),
            Action::Extend(target) => format!("{EXTEND}{}", target.text_after_space()),
            Action::Select(object) => format!("{SELECT} {}", object.text()),
            Action::Collapse(end) => format!("{COLLAPSE} {}", word_of(ENDS, end)),
            Action::Operator(name) => format!("{OPERATOR} {}", word_of(OPERATORS, name)),
            Action::OpenLine(side) => format!("{OPEN_LINE} {}", word_of(SIDES, side)),
            Action::Paste(place) => format!("{PASTE} {}", word_of(PLACES, place)),
            Action::Register(character) => {
                format!(
                    "{REGISTER}{}",
                    character.map_or(String::new(), |c| format!(" {c}"))
                )
            }
            Action::CountDigit(digit) => format!("{COUNT_DIGIT} {digit}"),
            Action::Panel(PanelAction::Row(step)) => format!("{ROW} {}", word_of(ROW_STEPS, step)),
            Action::Agent(AgentAction::CodeOfTask(task)) => format!("{CODE_OF_TASK} {task}"),
            Action::Agent(AgentAction::ShowOffered(block)) => format!("{SHOW_OFFERED} {block}"),
            Action::Agent(AgentAction::MoveBlock(to)) => {
                format!("{MOVE_BLOCK} {}", word_of(DIRECTIONS, to))
            }
            Action::Agent(AgentAction::CodeAt { file, lines, line }) => {
                format!("{CODE_AT} {line} of {}-{} {file}", lines.0, lines.1)
            }
            Action::Set { context, value } => format!("{SET} {context} {value}"),
            Action::InsertText(text) => {
                format!(
                    "{INSERT_TEXT}{}",
                    text.as_ref().map_or(String::new(), |t| format!(" {t}"))
                )
            }
            plain => word_of(PLAIN, plain).to_string(),
        }
    }

    /// Whether the action is still waiting for a character: `move to_character` is, and
    /// `move to_character t` is not.
    pub fn wants_a_character(&self) -> bool {
        matches!(
            self,
            Action::Move(Target::ToCharacter(None) | Target::BeforeCharacter(None))
                | Action::Extend(Target::ToCharacter(None) | Target::BeforeCharacter(None))
                | Action::Register(None)
                | Action::InsertText(None)
        )
    }

    /// The action with the character filled in: `move to_character` given `t` is
    /// `move to_character t`. An action that wants no character is returned as it was.
    pub fn given(self, character: char) -> Action {
        match self {
            Action::Move(target) => Action::Move(target.given(character)),
            Action::Extend(target) => Action::Extend(target.given(character)),
            Action::Register(None) => Action::Register(Some(character)),
            Action::InsertText(None) => Action::InsertText(Some(character.to_string())),
            Action::Register(Some(_))
            | Action::InsertText(Some(_))
            | Action::InsertClipboard
            | Action::Select(_)
            | Action::Collapse(_)
            | Action::Operator(_)
            | Action::Copy
            | Action::Delete
            | Action::Change
            | Action::Shift(_)
            | Action::Paste(_)
            | Action::CountDigit(_)
            | Action::Set { .. }
            | Action::Cancel
            | Action::DeleteBack
            | Action::Indent
            | Action::BreakLine
            | Action::OpenLine(_)
            | Action::Undo
            | Action::Redo
            | Action::Repeat
            | Action::Save
            | Action::SaveNotes
            | Action::ShowKeys
            | Action::HideKeys
            | Action::AskAction
            | Action::Search
            | Action::SearchLines
            | Action::HideMatches
            | Action::PromptAccept
            | Action::PromptCancel
            | Action::PromptDeleteBack
            | Action::AddToDocument
            | Action::Find(_)
            | Action::NewFile
            | Action::RemoveFromDocument
            | Action::RemoveAllFromDocument
            | Action::WholeFile
            | Action::DeleteDefinition
            | Action::GiveTask
            | Action::Pane(_)
            | Action::AnswerYes
            | Action::ChooseNext
            | Action::ChoosePrevious
            | Action::PlaceCursor
            | Action::DragSelection
            | Action::ScrollWithWheel
            | Action::Panel(_)
            | Action::Agent(_)
            | Action::ChooseTheme
            | Action::Quit => self,
        }
    }
}

impl Target {
    /// Reads what follows `move` or `extend`. A character may be a space, so the text after
    /// the target's name is not cut into words.
    fn of_rest(text: &str) -> Result<Target, String> {
        let (name, rest) = text.split_once(' ').unwrap_or((text, ""));
        match name {
            "" => Err("this action needs a target".to_string()),
            TO_CHARACTER => optional_character(name, rest).map(Target::ToCharacter),
            BEFORE_CHARACTER => optional_character(name, rest).map(Target::BeforeCharacter),
            _ => {
                let target = value_of(TARGETS, "target", name)?;
                no_more_words(name, &words_of(rest)).map(|()| target)
            }
        }
    }

    /// The target's words with a space before them: ` left`, or ` to_character t`.
    fn text_after_space(&self) -> String {
        match self {
            Target::ToCharacter(character) => character_text(TO_CHARACTER, *character),
            Target::BeforeCharacter(character) => character_text(BEFORE_CHARACTER, *character),
            plain => format!(" {}", word_of(TARGETS, plain)),
        }
    }

    /// Whether it is one of the matches of what was looked for last. No operator goes there.
    pub(crate) fn is_a_match(&self) -> bool {
        matches!(self, Target::NextMatch | Target::PreviousMatch)
    }

    /// Whether it is half a window away, and the window moves with it.
    pub(crate) fn is_a_half_window(&self) -> bool {
        matches!(self, Target::HalfWindowDown | Target::HalfWindowUp)
    }

    /// Whether an operator may take the text up to it. A match and a place to review may be in another block.
    pub(crate) fn is_for_an_operator(&self) -> bool {
        let is_a_place_to_review = matches!(self, Target::NextToReview | Target::PreviousToReview);
        !self.is_a_match() && !is_a_place_to_review
    }

    fn given(self, character: char) -> Target {
        match self {
            Target::ToCharacter(None) => Target::ToCharacter(Some(character)),
            Target::BeforeCharacter(None) => Target::BeforeCharacter(Some(character)),
            other => other,
        }
    }
}

impl Object {
    fn of_words(words: &[&str]) -> Result<Object, String> {
        let Some((first, rest)) = words.split_first() else {
            return Err("select needs an object".to_string());
        };
        match OBJECTS_OF_A_PAIR.iter().find(|(word, _)| word == first) {
            Some((_, of_pair)) => one_word(first, "a pair", rest)
                .and_then(|word| value_of(PAIRS, "pair", word))
                .map(of_pair),
            None => {
                let object = value_of(OBJECTS, "object", first)?;
                no_more_words(first, rest).map(|()| object)
            }
        }
    }

    fn text(&self) -> String {
        let with_pair = |word: &str, pair: &Pair| format!("{word} {}", word_of(PAIRS, pair));
        match self {
            Object::Inside(pair) => with_pair(INSIDE, pair),
            Object::InsideBeforeLineEnd(pair) => with_pair(INSIDE_BEFORE_LINE_END, pair),
            Object::Around(pair) => with_pair(AROUND, pair),
            Object::AroundOrLinesLeftBlank(pair) => with_pair(AROUND_OR_LINES_LEFT_BLANK, pair),
            plain => word_of(OBJECTS, plain).to_string(),
        }
    }
}

/// The word a value goes by in a table. Every value of the table's type is in it.
fn word_of<T: PartialEq>(table: &'static [(&'static str, T)], value: &T) -> &'static str {
    table
        .iter()
        .find(|(_, candidate)| candidate == value)
        .map(|(word, _)| *word)
        .expect("every value of the table's type has a row in it")
}

/// The value a word stands for in a table, or an error that names the word.
fn value_of<T: Clone>(table: &[(&str, T)], kind: &str, word: &str) -> Result<T, String> {
    table
        .iter()
        .find(|(candidate, _)| *candidate == word)
        .map(|(_, value)| value.clone())
        .ok_or_else(|| format!("no {kind} named {word}"))
}

fn no_more_words(name: &str, words: &[&str]) -> Result<(), String> {
    match words.first() {
        None => Ok(()),
        Some(extra) => Err(format!("{name} takes nothing more, but got {extra}")),
    }
}

fn one_word<'a>(name: &str, wanted: &str, words: &[&'a str]) -> Result<&'a str, String> {
    match words {
        [] => Err(format!("{name} needs {wanted}")),
        [word] => Ok(word),
        [_, extra, ..] => Err(format!("{name} takes nothing more, but got {extra}")),
    }
}

/// Nothing, or one character that may be a space, as in `register +` or `move to_character t`.
fn optional_character(name: &str, text: &str) -> Result<Option<char>, String> {
    let mut characters = text.chars();
    match (characters.next(), characters.next()) {
        (None, _) => Ok(None),
        (Some(character), None) => Ok(Some(character)),
        _ => Err(format!("{name} takes one character, but got {text}")),
    }
}

fn words_of(text: &str) -> Vec<&str> {
    text.split(' ').filter(|word| !word.is_empty()).collect()
}

fn character_text(name: &str, character: Option<char>) -> String {
    character.map_or(format!(" {name}"), |c| format!(" {name} {c}"))
}

fn digit(word: &str) -> Result<u8, String> {
    match word.parse::<u8>() {
        Ok(digit) if digit <= 9 => Ok(digit),
        _ => Err(format!(
            "count_digit takes one digit from 0 to 9, but got {word}"
        )),
    }
}

fn number_for(action: &str, word: &str) -> Result<u64, String> {
    word.parse::<u64>()
        .map_err(|_| format!("{action} takes a number, but got {word}"))
}

/// Reads `36 of 35-37 src/a.rs`. The path is all that is behind the lines, as it may have a blank in it.
fn code_at(rest: &str) -> Result<Action, String> {
    let read = || {
        let (line, rest) = rest.split_once(" of ")?;
        let (lines, file) = rest.split_once(' ')?;
        let (first, last) = lines.split_once('-')?;
        let action = AgentAction::CodeAt {
            file: file.to_string(),
            lines: (first.parse().ok()?, last.parse().ok()?),
            line: line.parse().ok()?,
        };
        (!file.is_empty()).then_some(Action::Agent(action))
    };
    read().ok_or_else(|| {
        format!(
            "code_at takes a line, lines and a file, such as 36 of 35-37 src/a.rs, but got {rest}"
        )
    })
}

fn set_of_words(words: &[&str]) -> Result<Action, String> {
    match words {
        [context, value] => Ok(Action::Set {
            context: context.to_string(),
            value: value.to_string(),
        }),
        _ => Err("set needs a context and a value".to_string()),
    }
}
