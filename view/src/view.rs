//! The view: a value that takes input and says what to send to the core. It has no thread and does
//! no I/O; the link carries what it asks.

use std::collections::VecDeque;

use sorcerer_ide::protocol::messages::{
    Answer, Message, Push, Reply, Request, WireBlock, WireBlockChange, WireMade, WireRefusal,
};

use crate::actions::action::{Action, End, Object, OperatorName, Target};
use crate::actions::edits::{Landing, PlannedEdits};
use crate::actions::operators::{Taken, TakenFromAll, copied, effect_of_copying};
use crate::actions::row::{Ran, Row};
use crate::actions::run::{can_run, could_run, only_gives_up_an_operator, run_in_order};
use crate::colour::colours::Colours;
use crate::context::Context;
use crate::copy::{Applied, Left};
use crate::effect::Effect;
use crate::exchange::{AfterRefusal, Asked, Exchange, InLine};
use crate::frame::{Cursor, Frame, KeyLine};
use crate::input::Input;
use crate::keys::key_list::{KEY_LIST_ROWS, KeyListState, keys_after};
use crate::keys::key_state::KeyState;
use crate::keys::lookup::{Found, KeysSoFar, Pressed, active_layers, look_up, with_character};
use crate::keys::mapping::{Mapping, Moves};
use crate::keys::settings_in_force::InForce;
use crate::opening::{Awaited, Opening};
use crate::pointed::Pointed;
use crate::prompt::Prompt;
use crate::register::Register;
use crate::selections::position::Position;
use crate::selections::selection::{Covered, Selection};
use crate::selections::selection_set::SelectionSet;
use crate::selections::text::DocumentText;
use crate::shown_document::ShownDocument;
use crate::waiting::Waiting;

/// Shown when the core answers an edit with something else than an edit, which it never does.
const NO_ANSWER_TO_TYPING: &str = "the core did not say whether the text was changed";

/// The view of one document: the document as the window shows it, the status row, the selections,
/// the exchange that opens it, and the mapping its keys are looked up in.
///
/// Opening on `main` with `src/platform/adapters/fixed_clock.rs` to show, it waits for the
/// document its link watches. With no block of that file in it, it asks for the file's own node,
/// then adds that node at the top: three replies, one request in flight at a time. It is settled
/// then, its copy holds the block of 38 lines and its status reads `main  1 block`.
pub struct View {
    document: ShownDocument,
    selections: SelectionSet,
    opening: Opening,
    /// What is asked of the core once the document is open, and what waits for the answer.
    exchange: Exchange,
    status: String,
    /// Shown in place of the status until the next key.
    notice: Option<String>,
    colours: Box<dyn Colours>,
    /// The mapping, the contexts, what waits, the keys so far and the prompt.
    keys: KeyState,
    /// What was last copied.
    register: Option<Register>,
    /// What the window has not yet been told to do, the oldest first.
    effects: VecDeque<Effect>,
    key_list: KeyListState,
    /// The lines of the list while it is open, as the last input left them. They are worked out once
    /// for each input and not for each frame: on a very long document that takes long.
    listed_keys: Option<Vec<KeyLine>>,
    /// What the pointer or the wheel did, while the actions bound to it run.
    pointed: Option<Pointed>,
}

/// What the keys so far ask for.
enum AskedFor {
    Actions(Vec<Action>),
    /// The next key decides: a longer sequence starts like these.
    TheNextKey,
    /// The sequence came to nothing where characters are typed: the `insert_text` of what it typed
    /// before its last key, and then that key by itself.
    ToTypeAndGoOn(Action, Pressed),
}

impl View {
    /// A view that has asked for nothing yet: it waits for the document its link watches. `show`
    /// is a file to add at the top when the document has no block of it. `mapping` says what each
    /// key does.
    pub fn opening(show: Option<String>, colours: Box<dyn Colours>, mapping: Mapping) -> View {
        View {
            document: ShownDocument::default(),
            selections: SelectionSet::default(),
            opening: Opening::Awaiting(Awaited::Document { show }),
            exchange: Exchange::default(),
            status: String::new(),
            notice: None,
            colours,
            keys: KeyState::at_the_start(mapping),
            register: None,
            effects: VecDeque::new(),
            key_list: KeyListState::default(),
            listed_keys: None,
            pointed: None,
        }
    }

    /// The view with `text` shown in the status row until the first key is pressed, whatever
    /// replies come: `keys.toml, line 3: no action named moov`.
    pub fn with_notice(self, text: String) -> View {
        View {
            notice: Some(text),
            ..self
        }
    }

    /// Takes one input. A reply from the core changes the copy and the status, and moves the
    /// opening exchange on; a refusal ends the exchange, and its text is the status. A push changes
    /// the copy, and the selections stay on their text.
    ///
    /// An action that edits waits for the core's reply, and the rest of its row with it. A key, a click
    /// or a drag that comes meanwhile is taken after that row, and shows nothing until then.
    pub fn take(&mut self, input: Input) {
        if self.exchange.has_a_line() && input.waits_its_turn() {
            self.exchange.put_in_line(InLine::Input(input));
        } else {
            self.take_now(input);
            self.take_what_is_in_line();
        }
    }

    /// Takes what is in line, until it is empty, a row pauses again or the document is to be read.
    fn take_what_is_in_line(&mut self) {
        while let Some(next) = self.exchange.next_in_line() {
            match next {
                InLine::Input(input) => self.take_now(input),
                InLine::Action(action) => self.run_now(action),
                InLine::LastKey(pressed) => {
                    self.take_pressed(pressed);
                    self.list_the_keys_anew();
                }
            }
        }
    }

    fn take_now(&mut self, input: Input) {
        match input {
            Input::FromCore(Message::Reply(reply)) => self.take_reply(&reply),
            Input::FromCore(Message::Push(push)) => self.take_push(&push),
            Input::Key(press) => self.take_pressed(Pressed::of(&press)),
            Input::Click(pointer) => self.take_pointed(Pointed::Click(pointer)),
            Input::Drag(pointer) => self.take_pointed(Pointed::Drag(pointer)),
            Input::Wheel { rows } => self.take_pointed(Pointed::Wheel { rows }),
            Input::Resize { rows } => self.document.resize_the_window(rows, self.first_head()),
            Input::AMomentPassed => self.read_what_waited_a_moment(),
        }
        self.list_the_keys_anew();
    }

    /// Runs one action as a key bound to it would: `move down` moves the cursor a line down. When
    /// it cannot run nothing changes, and the status row says so. A sequence of keys that has begun
    /// is dropped. While a row of actions waits for the core, `action` waits behind it.
    pub fn run(&mut self, action: Action) {
        if self.exchange.has_a_line() {
            self.exchange.put_in_line(InLine::Action(action));
        } else {
            self.run_now(action);
        }
    }

    fn run_now(&mut self, action: Action) {
        self.forget_what_was_pressed();
        self.run_the_row(Row::of(vec![action]));
        self.list_the_keys_anew();
    }

    /// Runs `action`, which a row asks for as it runs. The row pauses where `action` does.
    pub(crate) fn run_in_the_row(&mut self, action: Action) -> Ran {
        self.forget_what_was_pressed();
        match run_in_order(Row::of(vec![action]), self) {
            Some(_nothing_left) => Ran::Pauses,
            None => Ran::GoesOn,
        }
    }

    /// Forgets a sequence that has begun, and what the status row said until the next key.
    fn forget_what_was_pressed(&mut self) {
        self.notice = None;
        self.drop_the_keys_so_far();
    }

    /// The next request to send, when none is waiting for its reply. Taking it means it is sent:
    /// until its reply has been taken, this gives `None`.
    pub fn next_request(&mut self) -> Option<Request> {
        if self.has_opened() {
            self.exchange.next_request(self.document.copy().name())
        } else {
            self.opening.next_request()
        }
    }

    /// Whether the view has nothing to send and awaits no reply.
    pub fn settled(&self) -> bool {
        self.has_opened() && self.exchange.is_settled()
    }

    /// Whether [`Input::AMomentPassed`] is to be given in a moment: a block is behind its file, and
    /// the core may tell of nothing when it has caught up; or a person's change elsewhere has left it
    /// in doubt whether a block is saved. It is `false` while a request is to be sent or a reply is
    /// awaited.
    pub fn wants_a_moment(&self) -> bool {
        self.settled() && self.has_something_to_read_in_a_moment()
    }

    /// The copy: the document's blocks, top first.
    pub fn blocks(&self) -> &[WireBlock] {
        self.document.blocks()
    }

    /// The status row: the core's text for the last refusal, or else the document's name and its
    /// number of blocks, such as `main  2 blocks`. Empty until the document has come. An action
    /// that could not run is named in its place until the next key.
    pub fn status(&self) -> &str {
        self.notice.as_deref().unwrap_or(&self.status)
    }

    /// The selections: one, empty, at the first byte of the first block that shows its text, once the
    /// document has come. None before that, and none where no block shows its text.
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

    /// The next thing for the window to do, the oldest first. Taking it means it is done.
    pub fn next_effect(&mut self) -> Option<Effect> {
        self.effects.pop_front()
    }

    /// The keys of a sequence that has begun and waits for more, as a mapping spells them: `g`
    /// once `g` is pressed and `g g` is bound. Empty when none has begun.
    pub fn keys_so_far(&self) -> String {
        self.keys
            .keys_so_far()
            .map_or(String::new(), KeysSoFar::text)
    }

    /// What the window shows now: the rows from its top, as many as it has, the cursor, and the
    /// status. A window of 20 rows over 39 gives the header and lines 1 to 19; a window of no rows
    /// gives none. While the list of keys is open its rows are not the text's: with 12 of the
    /// 20 taken the frame has the header and lines 1 to 7.
    pub fn frame(&self) -> Frame {
        Frame {
            rows: self.document.rows_in_the_window(&self.covered()),
            cursor: self.cursor(),
            status: self.status().to_string(),
            keys: self.listed_keys.clone(),
            prompt: self.keys.prompt().map(|prompt| prompt.line().to_string()),
        }
    }

    /// Takes the answer to what was asked last, and goes on with the row that waited for it.
    fn take_reply(&mut self, reply: &Reply) {
        match (self.exchange.answered(), reply) {
            (Some(Asked::Typed(planned)), Reply::Ok(Answer::Typed { made, changes, .. })) => {
                self.take_what_was_typed(&planned, made, changes);
            }
            (Some(Asked::Typed(planned)), Reply::Refused(refusal)) => {
                self.take_a_refusal_to_type(planned, refusal);
            }
            (Some(Asked::Typed(_)), Reply::Ok(_)) => {
                self.exchange.end_the_row();
                self.say_that_nothing_was_typed(NO_ANSWER_TO_TYPING.to_string());
            }
            (Some(Asked::DocumentAgain) | None, _) => self.take_the_document(reply),
        }
        if let Some(row) = self.exchange.row_to_go_on_with() {
            self.run_the_row(row);
        }
    }

    /// The edits of `planned` are made, in the changes that `made` numbers. `changes` may have some of
    /// others too. The heads land, at once or after the document has been read, when the copy could not
    /// take a change.
    ///
    /// Nothing is read to learn whether a block is saved: typing never costs a reading.
    fn take_what_was_typed(
        &mut self,
        planned: &PlannedEdits,
        made: &[WireMade],
        changes: &[WireBlockChange],
    ) {
        let landings = planned.landings_after(made, changes);
        match self.apply(changes).left {
            Left::Nothing => self.land(&landings),
            Left::ToReadAgain => self.exchange.read_again_and_land(landings),
        }
    }

    fn take_a_refusal_to_type(&mut self, planned: PlannedEdits, refusal: &WireRefusal) {
        match self.exchange.refused(planned, refusal) {
            AfterRefusal::IsAskedAgain => {}
            AfterRefusal::Ends => self.say_that_nothing_was_typed(refusal.text.clone()),
        }
    }

    /// Says `why` the edits of a row, which has ended, were not made. Nothing is left waiting.
    fn say_that_nothing_was_typed(&mut self, why: String) {
        self.drop_what_waits();
        self.give_notice(why);
    }

    /// Takes a reply of the opening exchange, or the document that was read again. Heads that waited
    /// for the document land in it.
    fn take_the_document(&mut self, reply: &Reply) {
        let had_opened = self.has_opened();
        let says_the_summary = self.status == self.document.copy().summary_text();
        self.keeping_the_head_in_the_window(|view| {
            view.document.take_reply(reply, view.colours.as_ref());
            // Until the exchange is done a block may still go in above, and the cursor starts there.
            if !had_opened {
                view.selections = SelectionSet::default();
            }
            view.put_the_selections_in_the_text();
        });
        let opening = std::mem::replace(&mut self.opening, Opening::Done);
        self.opening = opening.after(reply, self.document.copy());
        // They are places in the text as it was at the reply that brought them. Where an agent changed
        // the text above one since, in what this document brings, the head is off by that length.
        let landings = self.exchange.landings_that_waited();
        match reply {
            Reply::Refused(refusal) => {
                self.status = refusal.text.clone();
                self.exchange.reading_refused();
            }
            // Reading again is nobody's action: what the status says of one stays.
            Reply::Ok(_) if had_opened && !says_the_summary => {}
            Reply::Ok(_) => self.status = self.document.copy().summary_text(),
        }
        if !landings.is_empty() && !matches!(reply, Reply::Refused(_)) {
            self.land(&landings);
        }
    }

    /// Takes what the core tells of itself. It leaves alone what waits, the keys so far, the notice
    /// and the status.
    fn take_push(&mut self, push: &Push) {
        match push {
            Push::BlockChanged { change, .. } => self.take_changes(std::slice::from_ref(change)),
            Push::FileSaved { file, version, .. } => {
                self.document
                    .take_save(file, version, self.colours.as_ref());
            }
        }
    }

    /// Takes the `changes` of others, as [`View::apply`] does. The document is read again when the
    /// copy is not in step after it, and when it cannot tell whether a changed block is saved.
    /// The second can wait a moment, so that a person who types in another window does not
    /// have it read for every key.
    fn take_changes(&mut self, changes: &[WireBlockChange]) {
        let applied = self.apply(changes);
        let copy = self.document.copy();
        if applied.left == Left::ToReadAgain {
            self.exchange.read_again();
        } else if applied
            .changes
            .iter()
            .any(|change| copy.is_in_doubt_after(change))
        {
            self.exchange.read_in_a_moment();
        }
    }

    /// Applies `changes` to the copy, but for those it has, and has the selections stay on their text.
    fn apply(&mut self, changes: &[WireBlockChange]) -> Applied {
        self.keeping_the_head_in_the_window(|view| {
            let applied = view.document.take_changes(changes, view.colours.as_ref());
            view.selections = view.selections.followed(&applied.changes, &view.text());
            view.put_the_selections_in_the_text();
            applied
        })
    }

    /// Has `change_the_text` do its work, and moves the window by as little as will have the first
    /// head in it, if it was in it before. A head that was not moves no window.
    fn keeping_the_head_in_the_window<T>(
        &mut self,
        change_the_text: impl FnOnce(&mut View) -> T,
    ) -> T {
        let is_in_it = |view: &View| {
            let head = view.first_head();
            head.is_some_and(|head| view.document.has_in_the_window(head))
        };
        let was_in_it = is_in_it(self);
        let done = change_the_text(self);
        if let Some(head) = self.first_head().filter(|_| was_in_it) {
            self.document.keep_in_the_window(head);
        }
        done
    }

    /// Brings every selection to a place that the text, which has changed, still has, and where the
    /// settings in force let its head rest.
    fn put_the_selections_in_the_text(&mut self) {
        self.selections = self.selections.kept_in(&self.text());
        self.rest_the_heads();
    }

    /// A moment has passed: a block that is behind may have its text by now, and whoever was changing
    /// a block whose mark is in doubt may have done.
    fn read_what_waited_a_moment(&mut self) {
        if self.has_something_to_read_in_a_moment() {
            self.exchange.read_again();
        }
    }

    /// Whether a block is behind its file, or a mark is in doubt.
    fn has_something_to_read_in_a_moment(&self) -> bool {
        self.exchange.is_to_read_in_a_moment() || self.document.copy().has_a_block_behind()
    }

    /// Whether the opening exchange is done.
    fn has_opened(&self) -> bool {
        matches!(self.opening, Opening::Done)
    }

    /// Adds `pressed` to the keys so far, and does what they ask for. When a longer sequence starts like
    /// them, they are kept and the next key decides. With `j k` bound where a person types, `j` waits,
    /// and an `a` after it types the `j` and is then looked up by itself.
    fn take_pressed(&mut self, pressed: Pressed) {
        self.notice = None;
        let begun = self.keys.take_the_keys_so_far();
        let keys = KeysSoFar::after(begun, pressed, self.keys.context());
        match self.asked_for_by(&keys) {
            AskedFor::Actions(actions) => self.run_the_row(Row::of(actions)),
            AskedFor::TheNextKey => self.keys.keep_the_keys(Some(keys)),
            AskedFor::ToTypeAndGoOn(insert, last) => self.type_and_go_on(insert, last),
        }
    }

    /// Runs `insert`, and then takes the key `last` as a first one: at once when the text went into the
    /// prompt, and after the core's reply when it went into the document.
    fn type_and_go_on(&mut self, insert: Action, last: Pressed) {
        self.run_the_row(Row::of(vec![insert]));
        if self.has_a_paused_row() {
            self.exchange.put_first_in_line(InLine::LastKey(last));
        } else {
            self.take_pressed(last);
        }
    }

    /// What `keys` ask for, each action with the character it wants.
    fn asked_for_by(&self, keys: &KeysSoFar) -> AskedFor {
        let layers = keys.layers(self.keys.mapping());
        match look_up(&layers, keys.sequence(), &|action| can_run(action, self)) {
            Found::Run(actions, character) => AskedFor::Actions(with_character(actions, character)),
            Found::WaitForMore => AskedFor::TheNextKey,
            Found::Nothing => self.asked_for_by_unbound(keys),
        }
    }

    /// What keys ask for that are not bound: the default action if it can run, or `cancel`. Where
    /// characters are typed into something, a sequence loses none of those before its last key.
    fn asked_for_by_unbound(&self, keys: &KeysSoFar) -> AskedFor {
        let typed_before = keys
            .typed_before_the_last()
            .filter(|_| self.keys.takes_characters());
        if let Some((text, last)) = typed_before {
            let insert = Action::InsertText(Some(text));
            if can_run(&insert, self) {
                return AskedFor::ToTypeAndGoOn(insert, last.clone());
            }
        }
        let default = self.keys.action_for_unbound(keys.sequence());
        if can_run(&default, self) {
            AskedFor::Actions(vec![default])
        } else {
            AskedFor::Actions(vec![Action::Cancel])
        }
    }

    /// Runs what a click, a drag or the wheel is bound to, which is a sequence of its own. A click
    /// or a drag that is bound also drops the keys so far. One that is not bound does nothing.
    fn take_pointed(&mut self, pointed: Pointed) {
        self.pointed = Some(pointed);
        if let Some(actions) = self.actions_for_the_pointer(pointed) {
            if pointed.pointer().is_some() {
                self.drop_the_keys_so_far();
            }
            self.run_the_row(Row::of(actions));
        }
        self.pointed = None;
    }

    /// Runs `row`, and keeps what is left of it when it pauses.
    fn run_the_row(&mut self, row: Row) {
        if let Some(left) = run_in_order(row, self) {
            self.exchange.pause(left);
        }
    }

    fn actions_for_the_pointer(&self, pointed: Pointed) -> Option<Vec<Action>> {
        let layers = active_layers(self.keys.mapping(), self.keys.context());
        match look_up(&layers, &[pointed.pressed()], &|action| {
            can_run(action, self)
        }) {
            Found::Run(actions, _) => Some(actions.to_vec()),
            Found::WaitForMore | Found::Nothing => None,
        }
    }

    /// The list of keys as things are: every key that could be pressed, or after a sequence has
    /// begun those that go on with it.
    fn key_lines(&self) -> Vec<KeyLine> {
        let (begun, layers) = match self.keys.keys_so_far() {
            None => (
                &[][..],
                active_layers(self.keys.mapping(), self.keys.context()),
            ),
            Some(keys) => (keys.sequence(), keys.layers(self.keys.mapping())),
        };
        keys_after(
            begun,
            &layers,
            &|action| could_run(action, self),
            &|actions| !only_gives_up_an_operator(actions, self),
        )
    }

    pub(crate) fn toggle_the_key_list(&mut self) {
        self.key_list = self.key_list.toggled();
    }

    /// The lines of the list of keys while it is open.
    fn lines_of_the_key_list(&self) -> Option<Vec<KeyLine>> {
        match self.key_list {
            KeyListState::Closed => None,
            KeyListState::Open => Some(self.key_lines()),
        }
    }

    /// Works out the list of keys as an input or an action has left things, and makes room for
    /// it. Every frame until the next input shows this list.
    fn list_the_keys_anew(&mut self) {
        self.listed_keys = self.lines_of_the_key_list();
        self.make_room_for_the_key_list();
    }

    /// Gives the list of keys the rows it now needs, at most [`KEY_LIST_ROWS`], and the text the
    /// rest. Anything an input changes can make the list longer or shorter, so this comes after
    /// each one. A cursor that was among the rows shown stays among them, if any are left.
    fn make_room_for_the_key_list(&mut self) {
        let listed = self.listed_keys.as_ref().map_or(0, Vec::len);
        self.document
            .give_up_rows(listed.min(KEY_LIST_ROWS), self.first_head());
    }

    /// The prompt, while it is open.
    pub(crate) fn prompt(&self) -> Option<&Prompt> {
        self.keys.prompt()
    }

    /// Opens the prompt, changes its line, or closes it, and has the context say so.
    pub(crate) fn set_prompt(&mut self, prompt: Option<Prompt>) {
        self.keys.set_prompt(prompt);
    }

    /// The action the prompt's line asks for, as [`Prompt::action`] says.
    pub(crate) fn action_in_the_prompt(&self) -> Result<Option<Action>, String> {
        self.keys
            .prompt()
            .map_or(Ok(None), |prompt| prompt.action(self.keys.mapping()))
    }

    /// Leaves `effect` for the window, after those it has not taken yet.
    pub(crate) fn ask_the_window(&mut self, effect: Effect) {
        self.effects.push_back(effect);
    }

    /// The place in the text nearest to the pointer, while an action bound to a click or a drag
    /// runs. `None` otherwise, and where no text is shown.
    pub(crate) fn position_at_the_pointer(&self) -> Option<Position> {
        self.document.position_nearest_to(self.pointed?.pointer()?)
    }

    /// The rows the wheel turned, while an action bound to it runs.
    pub(crate) fn rows_turned(&self) -> Option<i32> {
        self.pointed?.rows_turned()
    }

    /// Leaves one selection, empty, at the pointer.
    pub(crate) fn place_the_cursor(&mut self) {
        if let Some(position) = self.position_at_the_pointer() {
            self.selections = SelectionSet::empty_at(position);
        }
    }

    /// Moves every head to the pointer and keeps the anchors.
    pub(crate) fn drag_the_selections(&mut self) {
        if let Some(position) = self.position_at_the_pointer() {
            self.selections = self.selections.extended_to(position);
        }
    }

    /// Moves the window by the rows the wheel turned, and no head.
    pub(crate) fn scroll_with_the_wheel(&mut self) {
        self.document
            .move_the_window(self.rows_turned().unwrap_or(0));
    }

    /// The value of every context, for an action to ask what can be set.
    pub(crate) fn whole_context(&self) -> &Context {
        self.keys.context()
    }

    /// Sets the mapping's context `name` to `value`. `can_run` has asked whether it can be set;
    /// where it cannot, the context stays as it was.
    pub(crate) fn set_context(&mut self, name: &str, value: &str) {
        self.keys.set_context(name, value);
    }

    /// Forgets a sequence that has begun, so the next key starts a new one.
    pub(crate) fn drop_the_keys_so_far(&mut self) {
        self.keys.keep_the_keys(None);
    }

    /// Shows `text` in the status row until the next key is pressed or the next action is run by
    /// name.
    pub(crate) fn give_notice(&mut self, text: String) {
        self.notice = Some(text);
    }

    /// Moves the head of every selection to `target`; the anchor follows it, unless the settings in
    /// force say that a move keeps it.
    pub(crate) fn move_selections(&mut self, target: &Target) {
        self.send_the_heads_to(target, self.settings_in_force().moves);
    }

    /// Moves the head of every selection to `target` and keeps the anchor.
    pub(crate) fn extend_selections(&mut self, target: &Target) {
        self.send_the_heads_to(target, Moves::KeepsTheAnchor);
    }

    /// Makes every selection the `object` at its head, as the settings in force let a selection
    /// cover it.
    pub(crate) fn select_objects(&mut self, object: &Object) {
        let count = self.use_the_count();
        let covers = self.settings_in_force().selection;
        self.selections = self
            .selections
            .selecting(object, count, covers, &self.text());
    }

    /// Whether some selection has an `object` at its head that it can cover: one that is not
    /// empty. While an operator waits an empty one will do: the operator takes nothing from it, and
    /// the cursor goes into it.
    pub(crate) fn has_an_object_to_select(&self, object: &Object) -> bool {
        let (count, text) = (self.keys.waiting().count(), self.text());
        if self.keys.waiting().operator().is_some() {
            return self.selections.have_an_object(object, count, &text);
        }
        let covers = self.settings_in_force().selection;
        self.selections
            .have_an_object_to_cover(object, count, covers, &text)
    }

    /// Moves every head to `target`, and the window with it for a half-window target.
    fn send_the_heads_to(&mut self, target: &Target, moves: Moves) {
        let count = self.use_the_count();
        let settings = InForce {
            moves,
            ..self.settings_in_force()
        };
        let ground = self.document.ground_for(target, count);
        self.selections = self.selections.moved(target, &ground, &settings);
        self.document.move_the_window_with(target, count);
    }

    /// The count that waits, which waits no more.
    fn use_the_count(&mut self) -> Option<usize> {
        let count = self.keys.waiting().count();
        self.wait_for(self.keys.waiting().without_the_count());
        count
    }

    /// What waits for a later action.
    pub(crate) fn waiting(&self) -> &Waiting {
        self.keys.waiting()
    }

    /// Makes `waiting` what waits, and has the contexts say so.
    pub(crate) fn wait_for(&mut self, waiting: Waiting) {
        self.keys.wait_for(waiting);
    }

    /// Forgets the count, the register and the operator that wait.
    pub(crate) fn drop_what_waits(&mut self) {
        self.wait_for(Waiting::default());
    }

    /// Has `operator` act on the selections, which stay as they are. When all are empty it waits
    /// for a motion instead.
    pub(crate) fn operate(&mut self, operator: OperatorName) {
        if self.selections.are_all_empty() {
            self.wait_for(self.keys.waiting().with_operator(operator));
        } else {
            self.act(operator, &self.covered());
        }
    }

    /// Has the waiting `operator` act on what lies between each head and `target`.
    pub(crate) fn operate_up_to(&mut self, operator: OperatorName, target: &Target) {
        let ground = self
            .document
            .ground_for(target, self.keys.waiting().count());
        let taken = TakenFromAll::by(&self.selections, |selection| {
            Taken::up_to(target, selection, &ground)
        });
        self.act_on_what_is_taken(operator, taken);
    }

    /// Has the waiting `operator` act on the `object` at each head.
    pub(crate) fn operate_over(&mut self, operator: OperatorName, object: &Object) {
        let (count, text) = (self.keys.waiting().count(), self.text());
        let taken = TakenFromAll::by(&self.selections, |selection| {
            Taken::over(object, selection, count, &text)
        });
        self.act_on_what_is_taken(operator, taken);
    }

    /// Has `operator` act on what is `taken`, which leaves each selection empty where the cursor
    /// then is. A selection it takes nothing from stays.
    fn act_on_what_is_taken(&mut self, operator: OperatorName, taken: TakenFromAll) {
        self.act(operator, &taken.covered);
        self.selections = taken.selections;
    }

    fn act(&mut self, operator: OperatorName, covered: &[Covered]) {
        match operator {
            OperatorName::Copy => self.copy_text(covered),
        }
    }

    /// Puts what the selections cover in the register.
    pub(crate) fn copy_the_selections(&mut self) {
        self.copy_text(&self.covered());
    }

    /// Puts the text of `covered` in the register, and on the clipboard when the register that
    /// waits is that one. Nothing waits then. Where there is no text the register stays as it was.
    fn copy_text(&mut self, covered: &[Covered]) {
        if let Some(copied) = copied(covered, &self.text()) {
            self.effects
                .extend(effect_of_copying(self.keys.waiting().register(), &copied));
            self.register = Some(copied);
        }
        self.drop_what_waits();
    }

    /// Makes every selection empty, at the end of it that `end` names.
    pub(crate) fn collapse_selections(&mut self, end: End) {
        self.selections = self.selections.collapsed(end, &self.text());
    }

    /// Pulls every head back to where the settings in force let it rest.
    pub(crate) fn rest_the_heads(&mut self) {
        self.selections = self
            .selections
            .rested(&self.settings_in_force(), &self.text());
    }

    /// Moves the window by as little as will show the first head. On a block's first line the
    /// header above it is shown too, when there is room.
    pub(crate) fn show_the_head(&mut self) {
        if let Some(selection) = self.selections.first() {
            self.document.show(selection.head());
        }
    }

    // --- Typing ---

    /// Has `planned` sent to the core, for which the row that asks for it waits, or does nothing when
    /// it has no edit. A count and a register that wait are given up.
    pub(crate) fn have_made(&mut self, planned: PlannedEdits) -> Ran {
        self.drop_what_waits();
        if planned.edits.is_empty() {
            return Ran::GoesOn;
        }
        self.exchange.ask_to_type(planned);
        Ran::Pauses
    }

    /// Whether a row of actions waits for the core.
    pub(crate) fn has_a_paused_row(&self) -> bool {
        self.exchange.has_a_paused_row()
    }

    /// Leaves a selection at each of `landings`, places in the text as it is now, and shows the first.
    fn land(&mut self, landings: &[Landing]) {
        let text = self.text();
        let landed: SelectionSet = landings
            .iter()
            .map(|landing| landing.selection_in(&text))
            .collect();
        self.selections = landed;
        self.put_the_selections_in_the_text();
        self.selections = self.selections.without_repeats();
        self.show_the_head();
    }

    /// Where the first head is, which the window keeps in view when it has fewer rows for the text.
    fn first_head(&self) -> Option<Position> {
        self.selections.first().map(Selection::head)
    }

    /// The cursor of the first selection, when its row is among those shown.
    fn cursor(&self) -> Option<Cursor> {
        let head = self.selections.first()?.head();
        self.document
            .cursor_at(head, self.settings_in_force().cursor)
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
