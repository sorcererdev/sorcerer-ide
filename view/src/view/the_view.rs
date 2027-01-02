//! What the view holds, what it shows of it, and the input it takes: what is in line, and what a key
//! says.

use std::borrow::Cow;
use std::collections::{BTreeMap, VecDeque};

use sorcerer_ide::protocol::messages::{Message, Request, WireBlock};

use crate::actions::action::{Action, PaneAction};
use crate::actions::row::{Beginning, Row};
use crate::actions::run::{
    RowIs, can_run, could_run, could_run_with_a_core, is_of_use, run_in_order,
};
use crate::buffers::Neighbor;
use crate::changes::{Changes, Record};
use crate::clock::clock_text;
use crate::color::colors::Colors;
use crate::composition::{Composition, PressWould};
use crate::core_wait::Waits;
use crate::cursor_told::CursorTold;
use crate::effect::Effect;
use crate::exchange::{Exchange, InLine};
use crate::frame::{Choices, Cursor, Frame, KeyHint};
use crate::input::Input;
use crate::key_target::KeyTarget;
use crate::keys::key::KeyPress;
use crate::keys::key_list::{KeyListState, bindings_after};
use crate::keys::key_state::KeyState;
use crate::keys::lookup::{
    Found, KeysWait, PendingKeys, Press, active_layers, default_action, look_up, with_character,
};
use crate::keys::mapping::Mapping;
use crate::keys::settings_in_force::InForce;
use crate::local_time::LocalTime;
use crate::older_core::told_for_a_person;
use crate::opening::{Awaited, Opening, ToShow};
use crate::pointed::Pointed;
use crate::prompt::Prompt;
use crate::register::Register;
use crate::searching::Search;
use crate::selections::position::Position;
use crate::selections::selection::{Covered, Selection};
use crate::selections::selection_set::SelectionSet;
use crate::selections::text::DocumentText;
use crate::shown_document::ShownDocument;
use crate::star::{STAR, Star};
use crate::start_page::StartKey;
use crate::tasks::Tasks;
use crate::theme_list::Themes;
use crate::tree::Tree;
use crate::view::given_indents::DoneWith;
use crate::view::not_told_yet::NotToldYet;
use crate::view::reviewing::Rejects;
use crate::view::starting::start_keys;

/// Shown when nobody can say whether what was typed last has arrived.
const LOOK_AT_WHAT_WAS_TYPED: &str = "Look at the last thing you typed";

/// The blanks between two things that the status row says.
const APART: &str = "  ";

/// The view of one document: the document as the window shows it, the status row, the selections,
/// the exchange that opens it, and the mapping its keys are looked up in.
///
/// Opening on `main` with `src/platform/adapters/fixed_clock.rs` to show, it waits for the
/// document its link watches. With no block of that file in it, it asks for the file's own node,
/// then adds that node at the top, and reads the document again: four replies, one request in flight at a
/// time. It is settled then, its copy holds the block of 38 lines and its status reads
/// `main  1 block`.
pub struct View {
    pub(super) document: ShownDocument,
    pub(super) selections: SelectionSet,
    /// What was looked for last, and where the person came from while they type another text.
    pub(super) search: Search,
    pub(super) opening: Opening,
    /// What each new connection is to show: the file the window was opened with, or the notes.
    pub(super) to_show: ToShow,
    /// What the window is to do with its panes, and what goes on where the keys are then. A key has said so, and it is done
    /// after this input.
    pub(super) left_to_the_other: Option<(PaneAction, Vec<Action>)>,
    /// Whether the person has left these notes for the code. A save that nobody waits for is not told of then.
    pub(super) is_left: bool,
    /// The file of each block when the last connection closed, by the block's number: a core that was
    /// started again may give the numbers anew. `None` until a connection has closed after its document came.
    pub(super) files_before: Option<BTreeMap<u64, String>>,
    /// What is asked of the core once the document is open, and what waits for the answer.
    pub(super) exchange: Exchange,
    /// What the core knows of where the cursor is.
    pub(super) cursor_told: CursorTold,
    /// The change that is open, which the next edit may join.
    pub(super) changes: Changes,
    pub(super) status: String,
    /// Shown in place of the status until the next key.
    pub(super) notice: Option<String>,
    /// The notice that was shown when the connection closed. It is shown again once the document has come,
    /// if no key was pressed.
    pub(super) notice_before_the_close: Option<String>,
    /// What an agent did last to the list of blocks. It is shown in place of the status until the next key, and never
    /// in place of a notice.
    pub(super) done_by_an_agent: Option<String>,
    /// Said behind the notice or the status.
    pub(super) last_typed: LastTyped,
    pub(super) colors: Box<dyn Colors>,
    /// The mapping, the contexts, what waits, the keys so far and the prompt.
    pub(super) keys: KeyState,
    /// What the keys or the row that are taken now were typed for.
    pub(super) key_target: KeyTarget,
    /// What was last copied here, to know its text by when the clipboard has the same.
    pub(super) register: Option<Register>,
    /// What the window has not yet been told to do, the oldest first.
    pub(super) effects: VecDeque<Effect>,
    key_list: KeyListState,
    /// The lines of the list while it is open, as the last input left them. They are worked out once
    /// for each input and not for each frame: on a very long document that takes long.
    listed_keys: Option<Vec<KeyHint>>,
    /// What is shown of the list of the document's lines while it is open. It is kept for the same reason.
    listed_lines: Option<Choices>,
    /// The lines of the start page's keys. They follow from the mapping, and from whether the other pane is beside this one.
    pub(super) start_keys: Vec<StartKey>,
    /// Whether the core has said which blocks there are, those of the notes too where it is their view. It has not before they
    /// came, nor where it refused them: then no block is shown, and there can be some.
    pub(super) knows_its_blocks: bool,
    /// What the core has said yes to in the notes, and what no list says yet.
    pub(super) not_told_yet: NotToldYet,
    /// How often the stars have moved on.
    pub(super) star_step: u32,
    /// What time it is, in seconds since the start of 1970, as the window told it last. `None` until it has.
    pub(super) now: Option<u64>,
    /// What is waited for of the core, and which of it has lasted long.
    pub(super) waits: Waits,
    /// What the pointer or the wheel did, while the actions bound to it run.
    pub(super) pointed: Option<Pointed>,
    /// Whether the last click was on the text. A drag from the words that an agent writes selects nothing, as no cursor went
    /// there.
    was_pressed_on_the_text: bool,
    /// The composition that is open: text drawn at the cursor and not yet typed.
    pub(super) composition: Option<Composition>,
    /// The rejects made here, for the status row to name one that is taken back.
    pub(super) rejects: Rejects,
    pub(super) local_time: LocalTime,
    /// The color themes that the window has. None until it has told.
    pub(super) themes: Themes,
    /// The tasks of agents, as the core told of them on this connection.
    pub(super) tasks: Tasks,
    /// The tree of the files, which is kept while it is closed.
    pub(super) tree: Tree,
    /// How often the panel of the versions of a definition was opened. Each opening has its number, by which it knows its own
    /// answers.
    pub(super) openings_of_the_history: u64,
    /// The columns that the window has room for, those of the tree among them. `None` until the window has told.
    pub(super) columns: Option<usize>,
}

/// What the keys so far ask for.
enum KeyOutcome {
    Run(Vec<Action>),
    /// The next key decides: a longer sequence starts like these.
    WaitForNextKey,
    /// The sequence came to nothing where characters are typed: the `insert_text` of what it typed
    /// before its last key, and then that key by itself.
    TypeThenHandle(Action, Press),
}

/// Whether a person is to look at what they typed last.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum LastTyped {
    /// The core has said what became of it, or is still to say so.
    HasAnAnswer,
    /// The connection closed before the core had said so, or before it was asked at all.
    IsInDoubt,
}

/// What the status row says, and the byte of it where the star of the tasks at work stands.
struct StatusText {
    text: String,
    star: Option<usize>,
    /// Whether it has a clock that counts.
    counts: bool,
}

impl View {
    /// A view that has asked for nothing yet: it waits for the document its link watches. `show`
    /// is a file to add at the top when the document has no block of it, and to go to when it has.
    /// `mapping` says what each key does.
    pub fn opening(show: Option<String>, colors: Box<dyn Colors>, mapping: Mapping) -> View {
        let to_show = show.map_or(ToShow::Nothing, ToShow::TheFile);
        View::that_is_to_show(to_show, colors, mapping)
    }

    /// The view of the person's notes, which waits for the document of the notes that its link watches. Then it has the
    /// core make the file where it is missing, and shows the whole of it.
    pub fn opening_the_notes(colors: Box<dyn Colors>, mapping: Mapping) -> View {
        View::that_is_to_show(ToShow::TheNotes, colors, mapping)
    }

    fn that_is_to_show(to_show: ToShow, colors: Box<dyn Colors>, mapping: Mapping) -> View {
        View {
            document: ShownDocument::default(),
            selections: SelectionSet::default(),
            search: Search::default(),
            opening: Opening::Awaiting(Awaited::Document {
                to_show: to_show.clone(),
            }),
            files_before: None,
            exchange: Exchange::default(),
            cursor_told: CursorTold::default(),
            changes: Changes::default(),
            status: String::new(),
            notice: None,
            notice_before_the_close: None,
            done_by_an_agent: None,
            last_typed: LastTyped::HasAnAnswer,
            colors,
            start_keys: start_keys(&mapping, to_show.buffer(), Neighbor::None),
            knows_its_blocks: false,
            not_told_yet: NotToldYet::default(),
            star_step: 0,
            now: None,
            waits: Waits::default(),
            keys: KeyState::at_the_start(mapping).in_the_buffer(to_show.buffer()),
            to_show,
            left_to_the_other: None,
            is_left: false,
            key_target: KeyTarget::Current,
            register: None,
            effects: VecDeque::new(),
            key_list: KeyListState::default(),
            listed_keys: None,
            listed_lines: None,
            pointed: None,
            was_pressed_on_the_text: true,
            composition: None,
            rejects: Vec::new(),
            local_time: LocalTime::default(),
            themes: Themes::default(),
            tasks: Tasks::default(),
            tree: Tree::default(),
            openings_of_the_history: 0,
            columns: None,
        }
    }

    /// The view with `text` shown in the status row until the first key is pressed, whatever
    /// replies come: `keys.toml, line 3: no action named moov`. It goes behind one that is there.
    pub fn with_notice(self, text: String) -> View {
        let notice = match &self.notice {
            Some(before) => format!("{before}; {text}"),
            None => text,
        };
        View {
            notice: Some(notice),
            ..self
        }
    }

    /// The view with the times in it as `local_time` has them. Without this they are UTC.
    pub fn with_local_time(self, local_time: LocalTime) -> View {
        View {
            local_time,
            document: self.document.with_local_time(local_time),
            ..self
        }
    }

    /// The name of the theme to paint in while the person has the list of themes open: the chosen one, to see what it is
    /// like. `None` at any other time, and the window then paints in its own. So however the list closes, nothing is to
    /// be put back.
    pub fn theme_to_try_on(&self) -> Option<&str> {
        self.prompt()?.chosen_theme()
    }

    /// Takes one input. A reply from the core changes the copy and the status, and moves the
    /// opening exchange on; a refusal ends the exchange, and its text is the status. A push changes
    /// the copy, and the selections stay on their text.
    ///
    /// An action that edits waits for the core's reply, and the rest of its row with it. A key, a click
    /// or a drag that comes meanwhile is taken after that row, and shows nothing until then. The place
    /// in the text that a click or a drag was at is followed through what changes before its turn. A paste
    /// waits for the window, which reads the clipboard, in the same way.
    ///
    /// The wheel over the text is taken at once, as it changes only what is shown. Over the tree, and over the panel that
    /// covers the text, it takes the cursor of those rows along, which says what the next key is for: so it has its turn like a
    /// key.
    ///
    /// When the core closes the connection, all that waits for it is given up, and nothing is sent again. A
    /// person can go on moving in the copy. With another connection the document is read as at the start,
    /// and what is pressed before it has come waits for it.
    pub fn take(&mut self, input: Input) {
        // Only a view that is alone has it still. There is no other buffer then.
        self.left_to_the_other = None;
        match input {
            // It was read before the connection closed, and what it answers was given up.
            Input::FromCore(_) if self.core_is_gone() => {}
            Input::FromCore(Message::Reply(reply)) if self.cursor_told.awaits_an_answer() => {
                self.cursor_told.take_the_answer(&reply);
            }
            Input::FromCore(Message::Reply(reply)) => self.take_reply(&told_for_a_person(reply)),
            Input::FromCore(Message::Push(push)) => self.take_push(&push),
            Input::Key(_) if self.composition.is_some() => {}
            Input::Key(press) => self.take_in_turn(InLine::Pressed(Press::of(&press))),
            // The panel covers the text that they would be in.
            Input::Click(_) | Input::Drag(_) if self.has_a_panel_over_the_text() => {
                self.take_in_turn(InLine::Action(Action::Cancel));
            }
            Input::Click(pointer) => {
                self.give_up_the_composition();
                let place = self.document.position_nearest_to(pointer);
                self.was_pressed_on_the_text = place.is_some();
                self.take_in_turn(InLine::Pointed(Pointed::Click(place)));
            }
            Input::Drag(pointer) => {
                self.give_up_the_composition();
                let place = self.document.position_nearest_to(pointer);
                let place = place.filter(|_| self.was_pressed_on_the_text);
                self.take_in_turn(InLine::Pointed(Pointed::Drag(place)));
            }
            Input::ClickBeside { row } => {
                self.give_up_the_composition();
                let row = self.row_of_the_tree_at(row);
                self.take_in_turn(InLine::Pointed(Pointed::ClickBeside(row)));
            }
            Input::Wheel { rows } if self.has_a_panel_over_the_text() => {
                self.take_in_turn(InLine::Pointed(Pointed::Wheel { rows }));
            }
            Input::WheelBeside { rows } => {
                self.take_in_turn(InLine::Pointed(Pointed::WheelBeside { rows }));
            }
            Input::Wheel { rows } => self.take_pointed(Pointed::Wheel { rows }),
            Input::Resize { rows } => self.document.resize_the_window(rows, self.first_head()),
            Input::Width { columns } => self.take_the_width(columns),
            Input::Clipboard(text) => self.take_the_clipboard(text),
            Input::KeysHaveWaited(wait) => self.keys.end_the_wait(wait),
            Input::Notice(text) => self.give_notice(text),
            Input::Themes(themes) => self.themes = themes,
            Input::AMomentPassed => self.read_what_waited_a_moment(),
            Input::BecameActive => self.have_the_disk_looked_at(),
            Input::StarsMoveOn => self.move_the_stars_on(),
            Input::TimeIs { seconds } => self.now = Some(seconds),
            Input::CoreWaitedFor(wait) => self.take_a_long_wait(wait),
            Input::LinkClosed => self.take_the_close_of_the_link(),
            Input::LinkOpened => self.open_again(),
            Input::Composing(text) => self.take_the_composing(text),
            Input::Composed(text) => self.take_the_composed(text),
            Input::Colored(colored) => self.document.take_colors(colored),
        }
        self.go_on_after_an_input();
    }

    /// Does what is to be done after each input and each action run by name: what the view refuses by
    /// itself is refused, and what is in line has its turn, until the line is empty, a row pauses again
    /// or the document is to be read.
    pub(super) fn go_on_after_an_input(&mut self) {
        loop {
            self.refuse_an_edit_of_a_text_out_of_date();
            self.ask_for_the_definition_where_the_cursor_is();
            self.ask_about_the_task_as_it_is_now();
            self.let_go_of_blocks_that_nobody_is_in();
            self.refresh_the_open_list();
            self.say_what_the_cursor_is_in();
            let Some((next, key_target)) = self.next_in_line() else {
                break;
            };
            self.take_from_the_line(next, key_target);
        }
        self.give_up_a_composition_with_no_place();
    }

    /// Takes `next` now, or puts it in line when there is one, or when the document is still on its way.
    ///
    /// A key or an action that is taken now takes the notice away. One from the line does not: with `a b`
    /// typed and the `a` refused, the `b` was pressed before anybody could read why. That what was typed is in
    /// doubt is said until the first key pressed in a document that has come, in line or not.
    pub(super) fn take_in_turn(&mut self, next: InLine) {
        let is_a_key = !matches!(next, InLine::Pointed(_));
        if is_a_key && self.has_opened() {
            self.last_typed = LastTyped::HasAnAnswer;
        }
        if self.is_opening() || self.exchange.has_a_line() {
            return self.exchange.put_in_line(next);
        }
        if is_a_key {
            self.notice = None;
            self.notice_before_the_close = None;
            self.done_by_an_agent = None;
        }
        self.take_now(next);
    }

    fn next_in_line(&mut self) -> Option<(InLine, KeyTarget)> {
        if self.is_opening() || self.left_to_the_other.is_some() {
            return None;
        }
        self.exchange.next_in_line()
    }

    /// Takes `next`, which was in line and typed for `key_target`. An operator or a count that only
    /// keys for a gone text have begun is given up behind the last of those: a `w` pressed now is for the text
    /// that is shown, and is no end of their `d`.
    fn take_from_the_line(&mut self, next: InLine, key_target: KeyTarget) {
        self.key_target = key_target;
        self.take_now(next);
        self.key_target = KeyTarget::Current;
        let was_the_last_for_what_is_gone =
            key_target == KeyTarget::Gone && !self.exchange.has_more_for_what_is_gone();
        if was_the_last_for_what_is_gone && self.block_taken_out_here().is_none() {
            self.drop_what_waits();
        }
    }

    fn take_now(&mut self, next: InLine) {
        if !matches!(next, InLine::Pointed(_)) {
            self.say_no_number_of_a_match();
        }
        match next {
            InLine::Pressed(pressed) => self.handle_press(pressed),
            InLine::Pointed(pointed) => self.take_pointed(pointed),
            InLine::Action(action) => self.run_now(action),
            InLine::Composed(text) => self.type_what_was_composed(text),
            InLine::CompositionBegun => self.type_what_the_pending_keys_typed(),
        }
    }

    /// Runs one action as a key bound to it would: `move down` moves the cursor a line down. When
    /// it cannot run nothing changes, and the status row says so. A sequence of keys that has begun
    /// ends: what it typed goes into the text or the prompt first, where characters do. While a row of
    /// actions waits for the core, `action` waits behind it.
    pub fn run(&mut self, action: Action) {
        self.take_in_turn(InLine::Action(action));
        self.go_on_after_an_input();
    }

    pub(super) fn run_now(&mut self, action: Action) {
        if let Some(insert) = self.insert_of_the_pending_keys() {
            return self.type_and_go_on(insert, self.key_target, InLine::Action(action));
        }
        self.drop_the_pending_keys();
        self.run_a_row_of(vec![action]);
    }

    /// The next request to send, when none is waiting for its reply. Taking it means it is sent:
    /// until its reply has been taken, this gives `None`. What the repository has of the prompt's line is asked for behind all
    /// else, and by the line as it is then. So is what is in the folders and files that are open in the tree.
    pub fn next_request(&mut self) -> Option<Request> {
        let request = self.request_to_send();
        if request.is_some() {
            self.waits.a_request_was_sent();
        }
        request
    }

    fn request_to_send(&mut self) -> Option<Request> {
        if !self.has_opened() {
            return self.opening.next_request();
        }
        let request = self.exchange.next_request(self.document.copy().name());
        request
            .or_else(|| self.next_search())
            .or_else(|| self.next_look_inside())
            .or_else(|| self.next_look_at_the_history())
    }

    /// The request that tells the core which block the cursor is in, where it does not know. Taking it means it is sent, and
    /// it goes before [`View::next_request`]: an edit is asked for once the core knows where the cursor is.
    ///
    /// No key waits for its answer, and [`View::settled`] does not count it. It is given only while no other answer is
    /// awaited. With the cursor going from block 1 to 2 while the core answers an edit, it is given behind that answer.
    pub fn next_word_of_the_cursor(&mut self) -> Option<Request> {
        if !self.has_opened() || self.exchange.awaits_an_answer() {
            return None;
        }
        let copy = self.document.copy();
        let head = self.first_head();
        let block = head.map(|head| head.block).filter(|block| copy.has(*block));
        self.cursor_told.next_word(copy.name(), block)
    }

    /// Whether the core has yet to answer a word of the cursor. Only who reads a link to its end asks this.
    pub fn awaits_the_note_of_the_cursor(&self) -> bool {
        self.cursor_told.awaits_an_answer()
    }

    /// Whether the view has nothing to send and awaits no reply. It may still wait for the window to read
    /// the clipboard. It is so too while the core is gone, as nothing is asked of it then.
    pub fn settled(&self) -> bool {
        let has_something_due =
            self.has_rows_due() || self.has_paths_due() || self.has_history_due();
        self.core_is_gone()
            || (self.has_opened() && self.exchange.is_settled() && !has_something_due)
    }

    /// Whether [`Input::AMomentPassed`] is to be given in a moment, as a person's change elsewhere has
    /// left it in doubt whether a block is saved. It is `false` while a request is to be sent or a reply
    /// is awaited, but for a reply that has come and waits for a list of the blocks: that list may never
    /// come.
    pub fn wants_a_moment(&self) -> bool {
        self.exchange.waits_for_a_list()
            || (self.settled() && self.has_something_to_read_in_a_moment())
    }

    /// The copy: the document's blocks, top first.
    pub fn blocks(&self) -> &[WireBlock] {
        self.document.blocks()
    }

    /// The status row: the core's text for the last refusal, or else the document's name and its
    /// number of blocks, such as `main  2 blocks`. Empty until the document has come. An action
    /// that could not run is named in its place until the next key, and while the core is gone it says so.
    /// After a key that went to a match it is the number of that, `3 of 17`, if there is nothing else to say.
    /// While the tree is open it is the whole path of the row with the tree's cursor, unless a notice is to be read. While a
    /// question is open it is that, whatever else there is to say. Once an agent brought blocks or took some out it says
    /// so until the next key, but for a question or a notice: `task 1 brought 4 blocks`.
    ///
    /// Where the close of a connection left what was typed in doubt, that is said behind it:
    /// `main  1 block. Look at the last thing you typed`.
    pub fn status(&self) -> Cow<'_, str> {
        let first = self.question().map(|question| question.text.as_str());
        let to_be_read = first
            .or(self.notice.as_deref())
            .or(self.done_by_an_agent.as_deref());
        let said = match to_be_read {
            Some(text) => Cow::Borrowed(text),
            None => self
                .status_of_the_tree()
                .or_else(|| self.which_match_text())
                .map_or(Cow::Borrowed(self.status.as_str()), Cow::Owned),
        };
        match self.last_typed {
            LastTyped::HasAnAnswer => said,
            LastTyped::IsInDoubt => Cow::Owned(with_the_doubt(&said)),
        }
    }

    /// The selections: one, empty, at the first byte of the first block that shows its text, once the
    /// document has come, or of the first such block of the file that the window was started with. None before
    /// that, and none where no block shows its text.
    pub fn selections(&self) -> &[Selection] {
        self.selections.as_slice()
    }

    /// What each selection covers under the settings in force. With `selection = "with_its_ends"`, a
    /// selection from 1028 to 1031 of version A of `fixed_clock.rs` covers 1028 to 1032.
    pub fn covered(&self) -> Vec<Covered> {
        self.selections
            .covered(self.settings_in_force().selection, &self.text())
    }

    /// The value the context `name` has now, or `None` when there is no such context: `prompt` is
    /// `closed` in a view that has just opened.
    pub fn context(&self, name: &str) -> Option<&str> {
        self.keys.context().value(name)
    }

    /// The register: what was last copied, or `None` before the first copy.
    pub fn register(&self) -> Option<&Register> {
        self.register.as_ref()
    }

    /// What `repeat` would make again: the last change that closed, as it was recorded. `None` before the
    /// first. A change on a selection, an undo and a repeat leave it as it was.
    pub fn recorded_change(&self) -> Option<&Record> {
        self.changes.recorded()
    }

    /// The next thing for the window to do, the oldest first. Taking it means it is done. The colors that
    /// long blocks are owed come last, each block's once for each text that is there when this is asked.
    pub fn next_effect(&mut self) -> Option<Effect> {
        let done_by_an_action = self.effects.pop_front();
        done_by_an_action.or_else(|| self.document.next_colors_owed().map(Effect::ColorBlock))
    }

    /// The keys of a sequence that has begun and waits for more, as a mapping spells them: `g`
    /// once `g` is pressed and `g g` is bound. Empty when none has begun.
    pub fn pending_keys(&self) -> String {
        self.keys
            .pending_keys()
            .map_or(String::new(), PendingKeys::text)
    }

    /// The wait that [`Input::KeysHaveWaited`] is to end, or `None` when no menu is to come. It is another one
    /// after each key that leaves a sequence waiting for the next: after `g` there is one, and after `g g`
    /// there is none.
    pub fn wait_wanted(&self) -> Option<KeysWait> {
        self.keys.wait_wanted()
    }

    /// What `press` would do if it were taken now. Nothing changes: a sequence that has begun goes on. With
    /// `j k` bound where a person types and `j` pressed, `k` does more, and a `´` would only type.
    pub fn press_would(&self, press: &KeyPress) -> PressWould {
        if self.is_waiting() {
            return PressWould::WaitItsTurn;
        }
        self.would_after(self.keys.pending_keys().cloned(), Press::of(press))
    }

    /// What the window shows now: the rows from its top, as many as it has, the cursor, and the
    /// status. A window of 20 rows over 39 gives the header and lines 1 to 19; a window of no rows
    /// gives none. While a list is open, of keys or to add from, its rows are not the text's: with 12 of the
    /// 20 taken the frame has the header and lines 1 to 7. [`Frame::key_rows`] says how many the keys have. The panel is
    /// over the whole window: nothing of the document is shown while it is open, and no cursor. The tree is beside the rows,
    /// and there is no cursor in them either while it is open.
    pub fn frame(&self) -> Frame {
        match self.frame_of_the_panel() {
            Some(panel) => Frame {
                rows: Vec::new(),
                cursor: None,
                status: self.status().into_owned(),
                status_star: None,
                is_at_work: false,
                panel: Some(panel),
                ..self.frame_of_the_document()
            },
            None => self.frame_of_the_document(),
        }
    }

    fn frame_of_the_document(&self) -> Frame {
        let prompt = self.keys.prompt();
        let status = self.status_with_what_is_to_review();
        Frame {
            rows: self
                .document
                .rows_in_the_window(&self.covered(), self.first_head(), self.now),
            scrolled: self.document.scrolled(),
            cursor: self.cursor().filter(|_| !self.has_the_tree_open()),
            status: status.text,
            status_star: status.star,
            star_in_the_margin: self.waits_long_for_an_answer(),
            stars_are: Star::at_step(self.star_step),
            keys: self.listed_keys.clone(),
            key_rows: self.key_rows(),
            prompt: prompt.map(|prompt| prompt.line().to_string()),
            prompt_mark: prompt.map_or("", Prompt::mark),
            choices: self.choices(),
            composition: self.composition.clone(),
            typed_so_far: self.typed_so_far(),
            panel: None,
            side: self.frame_of_the_tree(),
            start_page: self.start_page(),
            has_the_keys: true,
            is_at_work: status.counts && prompt.is_none(),
        }
    }

    /// The status, and behind it how many places in the blocks shown are to review, and how many tasks agents are at work
    /// on and since when: `main  1 block  5 to review  ✦ 1 at work 0:04`, with two the time of the one that began first. Last
    /// is where the answer to a question is. A question to the person
    /// stands alone.
    fn status_with_what_is_to_review(&self) -> StatusText {
        let status = self.status().into_owned();
        if self.question().is_some() {
            return StatusText {
                text: status,
                star: None,
                counts: false,
            };
        }
        let places = self.text().places_to_review().len();
        let to_review = (places > 0).then(|| format!("{places} to review"));
        let before = side_by_side([Some(status), to_review]);
        let at_work = self.tasks.at_work();
        let times = self.tasks.at_work_since().zip(self.now);
        let clock = times.map(|(since, now)| format!(" {}", clock_text(since, now)));
        let clock = clock.filter(|_| at_work > 0);
        let working = (at_work > 0).then(|| {
            let counted = clock.as_deref().unwrap_or_default();
            format!("{STAR} {at_work} at work{counted}")
        });
        StatusText {
            star: working.as_ref().map(|_| before.len() + APART.len()),
            text: side_by_side([Some(before), working, self.tasks.where_the_answer_is()]),
            counts: clock.is_some(),
        }
    }

    /// Whether the opening exchange is done.
    pub(super) fn has_opened(&self) -> bool {
        matches!(self.opening, Opening::Done)
    }

    /// Whether the connection has closed and there is no other yet.
    pub(crate) fn core_is_gone(&self) -> bool {
        matches!(self.opening, Opening::Closed)
    }

    /// Whether the document is still on its way, the first or that of another connection.
    pub(crate) fn is_opening(&self) -> bool {
        !self.has_opened() && !self.core_is_gone()
    }

    /// Adds `pressed` to the keys so far, and does what they ask for. When a longer sequence starts like
    /// them, they are kept and the next key decides. With `j k` bound where a person types, `j` waits,
    /// and an `a` after it types the `j` and is then looked up by itself.
    fn handle_press(&mut self, pressed: Press) {
        let keys = self.keys_with(pressed);
        let key_target = keys.key_target();
        match self.outcome_of(&keys) {
            KeyOutcome::Run(actions) => self.run_a_row_for(key_target, actions),
            KeyOutcome::WaitForNextKey => self.keys.wait_for_the_next_key(keys),
            KeyOutcome::TypeThenHandle(insert, last) => {
                self.type_and_go_on(insert, key_target, InLine::Pressed(last));
            }
        }
    }

    /// The keys so far, which are forgotten, and `pressed` behind them.
    fn keys_with(&mut self, pressed: Press) -> PendingKeys {
        let begun = self.keys.take_the_pending_keys();
        let keys = PendingKeys::after(begun, pressed, self.keys.context());
        match self.key_target {
            KeyTarget::Current => keys,
            KeyTarget::Gone => keys.for_a_gone_target(),
        }
    }

    /// Runs `insert`, which types what a sequence would lose, and ends that sequence. Then it takes what
    /// ended it, `next`: at once when the text went into the prompt, and after the core's reply when
    /// it went into the document. The sequence was typed for `key_target`.
    fn type_and_go_on(&mut self, insert: Action, key_target: KeyTarget, next: InLine) {
        self.drop_the_pending_keys();
        self.run_a_row_for(key_target, vec![insert]);
        if self.has_a_paused_row() {
            self.exchange.put_first_in_line(next, self.key_target);
        } else {
            self.take_now(next);
        }
    }

    /// What `keys` ask for, each action with the character it wants.
    fn outcome_of(&self, keys: &PendingKeys) -> KeyOutcome {
        let layers = keys.layers(self.keys.mapping());
        let found = look_up(&layers, keys.sequence(), &|action| {
            could_run_with_a_core(action, self)
        });
        if self.question().is_some() {
            return KeyOutcome::Run(answer_to_the_question(&found));
        }
        match found {
            Found::Run(actions, character) => KeyOutcome::Run(with_character(actions, character)),
            Found::Prefix => KeyOutcome::WaitForNextKey,
            Found::Nothing => self.outcome_of_unbound(keys),
        }
    }

    /// What keys ask for that are not bound: the default action if it can run, or `cancel`. Where
    /// characters are typed into something, a sequence loses none of those before its last key.
    fn outcome_of_unbound(&self, keys: &PendingKeys) -> KeyOutcome {
        if let Some((text, last)) = keys.typed_before_the_last()
            && let Some(insert) = self.insert_of(text)
        {
            return KeyOutcome::TypeThenHandle(insert, last.clone());
        }
        let default = self.keys.action_for_unbound(keys.sequence());
        if can_run(&default, self) {
            KeyOutcome::Run(vec![default])
        } else {
            KeyOutcome::Run(vec![Action::Cancel])
        }
    }

    /// What `pressed` would do after the sequence `begun`. One that ends the sequence with nothing found is
    /// looked up by itself, as [`View::handle_press`] does.
    fn would_after(&self, begun: Option<PendingKeys>, pressed: Press) -> PressWould {
        let by_default = default_action(std::slice::from_ref(&pressed));
        let keys = PendingKeys::after(begun, pressed, self.keys.context());
        match self.outcome_of(&keys) {
            KeyOutcome::TypeThenHandle(_, last) => self.would_after(None, last),
            KeyOutcome::Run(actions)
                if matches!(by_default, Action::InsertText(_)) && actions == [by_default] =>
            {
                PressWould::OnlyType
            }
            KeyOutcome::Run(_) | KeyOutcome::WaitForNextKey => PressWould::DoMore,
        }
    }

    /// The `insert_text` of what the keys so far have typed, or `None` where there is nothing to lose:
    /// no sequence has begun, one of its keys typed no character, characters go nowhere, or what they were typed
    /// for is gone. What they typed into the prompt is in its line, whatever became of the text.
    pub(super) fn insert_of_the_pending_keys(&self) -> Option<Action> {
        let keys = self.keys.pending_keys()?;
        let are_for_the_text = self.prompt().is_none();
        if are_for_the_text && keys.key_target() == KeyTarget::Gone {
            return None;
        }
        self.insert_of(keys.typed()?)
    }

    fn insert_of(&self, text: String) -> Option<Action> {
        let insert = Action::InsertText(Some(text));
        (self.keys.accepts_text() && can_run(&insert, self)).then_some(insert)
    }

    /// Runs what a click, a drag or the wheel is bound to, which is a sequence of its own. A click
    /// or a drag that is bound also ends a sequence that has begun: what that typed goes into the text
    /// or the prompt first, where characters do. One that is not bound does nothing. While the question is open a
    /// click or a drag closes it, bound or not.
    fn take_pointed(&mut self, pointed: Pointed) {
        self.pointed = Some(pointed.clone());
        if self.question().is_some() && pointed.ends_a_sequence() {
            self.run_a_row_of(vec![Action::Cancel]);
        } else if let Some(actions) = self.actions_for_the_pointer(&pointed) {
            self.run_for_the_pointer(pointed, actions);
        }
        self.pointed = None;
    }

    fn run_for_the_pointer(&mut self, pointed: Pointed, actions: Vec<Action>) {
        if pointed.ends_a_sequence() {
            if let Some(insert) = self.insert_of_the_pending_keys() {
                return self.type_and_go_on(insert, self.key_target, InLine::Pointed(pointed));
            }
            self.drop_the_pending_keys();
        }
        self.run_a_row_of(actions);
    }

    /// Runs `actions` as a row of their own.
    pub(super) fn run_a_row_of(&mut self, actions: Vec<Action>) {
        self.run_a_row_for(self.key_target, actions);
    }

    fn run_a_row_for(&mut self, key_target: KeyTarget, actions: Vec<Action>) {
        let beginning = Beginning {
            typed: self.settings_in_force().typed,
            has_a_selection: !self.selections.are_all_empty(),
        };
        self.run_the_row(Row::of(actions, beginning).with_key_target(key_target));
    }

    /// Runs `row`, and keeps what is left of it when it pauses.
    pub(super) fn run_the_row(&mut self, mut row: Row) {
        let before = std::mem::replace(&mut self.key_target, row.key_target());
        let row_is = run_in_order(&mut row, self);
        self.key_target = before;
        match row_is {
            RowIs::Paused => self.exchange.pause(row),
            RowIs::AtItsEnd => {
                self.rest_the_heads();
                self.take_the_end_of(row);
            }
        }
    }

    /// `row` has ended, and nothing more of it runs: the change it was part of may close with it.
    ///
    /// Before that, an indent the change gave goes out again where nobody has typed after it: all of them
    /// when the change is to close, and otherwise those on lines that the heads have left. The row then
    /// waits for the answer, with no action left, and ends here once more.
    pub(super) fn take_the_end_of(&mut self, mut row: Row) {
        // The change is that of the row which waits: this one, the wheel's, only ran beside it.
        if self.has_a_paused_row() {
            return;
        }
        self.exchange.forget_the_clipboard();
        self.leave_typing_after_a_repeat(&row);
        let done = row.done(self.settings_in_force().typed);
        let done_with = if done.closes_the_change() {
            DoneWith::All
        } else {
            DoneWith::ThoseNoHeadIsOn
        };
        if self.take_out_the_indents(done_with) {
            row.take_all();
            self.exchange.pause(row);
        } else {
            let changes = std::mem::take(&mut self.changes);
            self.changes = changes.after_a_row(&done, row.into_what_ran());
        }
    }

    fn actions_for_the_pointer(&self, pointed: &Pointed) -> Option<Vec<Action>> {
        let layers = active_layers(self.keys.mapping(), self.keys.context());
        match look_up(&layers, &[pointed.pressed()], &|action| {
            could_run_with_a_core(action, self)
        }) {
            Found::Run(actions, _) => Some(actions.to_vec()),
            Found::Prefix | Found::Nothing => None,
        }
    }

    /// The list of keys as things are: every key that could be pressed, or after a sequence has
    /// begun those that go on with it.
    fn key_hints(&self) -> Vec<KeyHint> {
        let (begun, layers) = match self.keys.pending_keys() {
            None => (
                &[][..],
                active_layers(self.keys.mapping(), self.keys.context()),
            ),
            Some(keys) => (keys.sequence(), keys.layers(self.keys.mapping())),
        };
        bindings_after(
            begun,
            &layers,
            &|action| could_run(action, self),
            &|actions| is_of_use(actions, self),
        )
    }

    pub(crate) fn toggle_the_key_list(&mut self) {
        self.key_list = self.key_list.toggled();
    }

    pub(crate) fn close_the_key_list(&mut self) {
        self.key_list = KeyListState::Closed;
    }

    /// Whether a person has the list of keys open. The menu does not count.
    pub(crate) fn has_the_key_list_open(&self) -> bool {
        self.key_list == KeyListState::Open
    }

    /// The lines of the list of keys: while a person has it open, and as the menu, once the keys that have begun
    /// have waited. A list that the prompt's line narrows takes its place.
    fn lines_of_the_key_list(&self) -> Option<Vec<KeyHint>> {
        let is_shown = self.key_list == KeyListState::Open || self.the_menu_is_open();
        let mut prompt = self.prompt().into_iter();
        let has_another = prompt.any(|prompt| {
            prompt.has_a_list() || prompt.is_for_a_task() || prompt.is_for_a_new_file()
        });
        (is_shown && !has_another).then(|| self.key_hints())
    }

    /// Whether the keys that have begun have waited, so that what goes on with them is shown.
    fn the_menu_is_open(&self) -> bool {
        let keys = self.keys.pending_keys();
        keys.is_some_and(PendingKeys::have_waited)
    }

    /// Works out the open list as an input or an action has left things, and makes room for it: that of keys, or one
    /// that the prompt's line narrows. Every frame until the next input shows this list.
    pub(super) fn refresh_the_open_list(&mut self) {
        self.listed_keys = self.lines_of_the_key_list();
        self.listed_lines = self.choices_of_lines();
        self.make_room_for_the_open_list();
    }

    /// Gives the open list, whichever it is, the rows it now needs, as far as it may have them,
    /// and the text the rest. Anything an input changes can make the list longer or shorter, so this comes after
    /// each one. A cursor that was among the rows shown stays among them, if any are left.
    fn make_room_for_the_open_list(&mut self) {
        let choices = self.choices().map_or(0, |choices| choices.rows.len());
        let (height, keys) = (self.document.window_height(), self.key_rows());
        self.document
            .give_up_rows(keys.max(choices), self.first_head());
        self.fit_the_panel(height, keys);
    }

    /// The rows that the list of keys takes: as many as it has lines, up to what [`KeyListState::most_rows`]
    /// allows it.
    fn key_rows(&self) -> usize {
        let lines = self.listed_keys.as_ref().map_or(0, Vec::len);
        lines.min(self.key_list.most_rows(self.document.window_height()))
    }

    /// What is shown of the list that the prompt's line narrows, while there is one.
    fn choices(&self) -> Option<Choices> {
        self.listed_lines
            .clone()
            .or_else(|| self.prompt()?.choices())
            .or_else(|| self.choices_of_what_is_found())
            .or_else(|| self.choices_of_a_task())
            .or_else(|| self.choices_of_a_new_file())
    }

    /// Where the first head is, which the window keeps in view when it has fewer rows for the text.
    pub(super) fn first_head(&self) -> Option<Position> {
        self.selections.first().map(Selection::head)
    }

    /// The cursor of the first selection, when its row is among those shown.
    fn cursor(&self) -> Option<Cursor> {
        let head = self.selections.first()?.head();
        let shape = self.shape_over_this_text(self.settings_in_force().cursor);
        self.document.cursor_at(head, shape)
    }

    /// The document's text as lines, for the selections to move in.
    pub(crate) fn text(&self) -> DocumentText<'_> {
        self.document.text()
    }

    /// The settings that the active layers give now.
    pub(crate) fn settings_in_force(&self) -> InForce {
        self.keys.settings_in_force()
    }
}

/// Those of `texts` that there are, as the status row has them beside each other: `main  1 block`.
fn side_by_side<const COUNT: usize>(texts: [Option<String>; COUNT]) -> String {
    texts.into_iter().flatten().collect::<Vec<_>>().join(APART)
}

/// `main  1 block. Look at the last thing you typed`. A text of the core ends with a full stop already.
fn with_the_doubt(said: &str) -> String {
    let sentence = said.trim_end_matches('.');
    format!("{sentence}. {LOOK_AT_WHAT_WAS_TYPED}")
}

/// What a key does that has `found` this while the question is open: what is bound with `answer_yes` first, and
/// else `cancel` alone. No row that a mapping has for every context goes on behind the question, and no longer
/// sequence begins.
fn answer_to_the_question(found: &Found) -> Vec<Action> {
    match found {
        Found::Run(actions, _) if actions.first() == Some(&Action::AnswerYes) => actions.to_vec(),
        _ => vec![Action::Cancel],
    }
}
