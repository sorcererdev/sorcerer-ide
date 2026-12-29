//! What the view holds, what it shows of it, and the input it takes: what is in line, and what a key
//! says.

use std::borrow::Cow;
use std::collections::{BTreeMap, VecDeque};

use sorcerer_ide::protocol::messages::{Message, Request, WireBlock};

use crate::actions::action::Action;
use crate::actions::row::{Beginning, Row};
use crate::actions::run::{
    RowIs, can_run, could_run, could_run_with_a_core, is_of_use, run_in_order,
};
use crate::changes::{Changes, Record};
use crate::colour::colours::Colours;
use crate::composition::{Composition, PressWould};
use crate::effect::Effect;
use crate::exchange::{Exchange, InLine};
use crate::frame::{Choices, Cursor, Frame, KeyLine};
use crate::input::Input;
use crate::keys::key::KeyPress;
use crate::keys::key_list::{KEY_LIST_ROWS, KeyListState, keys_after};
use crate::keys::key_state::KeyState;
use crate::keys::lookup::{
    Found, KeysSoFar, Pressed, active_layers, default_action, look_up, with_character,
};
use crate::keys::mapping::Mapping;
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
use crate::typed_for::TypedFor;
use crate::view::given_indents::DoneWith;

/// Shown when nobody can say whether what was typed last has arrived.
const LOOK_AT_WHAT_WAS_TYPED: &str = "Look at the last thing you typed";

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
    pub(super) opening: Opening,
    /// The file the window was opened with, which each new connection is to show too.
    pub(super) show: Option<String>,
    /// The file of each block when the last connection closed, by the block's number: a core that was
    /// started again may give the numbers anew. Empty before that.
    pub(super) files_before: BTreeMap<u64, String>,
    /// What is asked of the core once the document is open, and what waits for the answer.
    pub(super) exchange: Exchange,
    /// The change that is open, which the next edit may join.
    pub(super) changes: Changes,
    pub(super) status: String,
    /// Shown in place of the status until the next key.
    pub(super) notice: Option<String>,
    /// The notice that was shown when the connection closed. It is shown again once the document has come,
    /// if no key was pressed.
    pub(super) notice_before_the_close: Option<String>,
    /// Said behind the notice or the status.
    pub(super) last_typed: LastTyped,
    pub(super) colours: Box<dyn Colours>,
    /// The mapping, the contexts, what waits, the keys so far and the prompt.
    pub(super) keys: KeyState,
    /// What the keys or the row that are taken now were typed for.
    pub(super) typed_for: TypedFor,
    /// What was last copied.
    pub(super) register: Option<Register>,
    /// What the window has not yet been told to do, the oldest first.
    pub(super) effects: VecDeque<Effect>,
    key_list: KeyListState,
    /// The lines of the list while it is open, as the last input left them. They are worked out once
    /// for each input and not for each frame: on a very long document that takes long.
    listed_keys: Option<Vec<KeyLine>>,
    /// What is shown of the list to add from while it is open, kept as `listed_keys` is: a repository may
    /// have many thousand files to narrow.
    listed_choices: Option<Choices>,
    /// What the pointer or the wheel did, while the actions bound to it run.
    pub(super) pointed: Option<Pointed>,
    /// The composition that is open: text drawn at the cursor and not yet typed.
    pub(super) composition: Option<Composition>,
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

/// Whether a person is to look at what they typed last.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum LastTyped {
    /// The core has said what became of it, or is still to say so.
    HasAnAnswer,
    /// The connection closed before the core had said so, or before it was asked at all.
    IsInDoubt,
}

impl View {
    /// A view that has asked for nothing yet: it waits for the document its link watches. `show`
    /// is a file to add at the top when the document has no block of it. `mapping` says what each
    /// key does.
    pub fn opening(show: Option<String>, colours: Box<dyn Colours>, mapping: Mapping) -> View {
        View {
            document: ShownDocument::default(),
            selections: SelectionSet::default(),
            show: show.clone(),
            opening: Opening::Awaiting(Awaited::Document { show }),
            files_before: BTreeMap::new(),
            exchange: Exchange::default(),
            changes: Changes::default(),
            status: String::new(),
            notice: None,
            notice_before_the_close: None,
            last_typed: LastTyped::HasAnAnswer,
            colours,
            keys: KeyState::at_the_start(mapping),
            typed_for: TypedFor::WhatIsShown,
            register: None,
            effects: VecDeque::new(),
            key_list: KeyListState::default(),
            listed_keys: None,
            listed_choices: None,
            pointed: None,
            composition: None,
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
    /// or a drag that comes meanwhile is taken after that row, and shows nothing until then. The place
    /// in the text that a click or a drag was at is followed through what changes before its turn. A paste
    /// from the clipboard waits for the window in the same way.
    ///
    /// When the core closes the connection, all that waits for it is given up, and nothing is sent again. A
    /// person can go on moving in the copy. With another connection the document is read as at the start,
    /// and what is pressed before it has come waits for it.
    pub fn take(&mut self, input: Input) {
        match input {
            // It was read before the connection closed, and what it answers was given up.
            Input::FromCore(_) if self.core_is_gone() => {}
            Input::FromCore(Message::Reply(reply)) => self.take_reply(&reply),
            Input::FromCore(Message::Push(push)) => self.take_push(&push),
            Input::Key(_) if self.composition.is_some() => {}
            Input::Key(press) => self.take_in_turn(InLine::Pressed(Pressed::of(&press))),
            Input::Click(pointer) => {
                self.give_up_the_composition();
                let place = self.document.position_nearest_to(pointer);
                self.take_in_turn(InLine::Pointed(Pointed::Click(place)));
            }
            Input::Drag(pointer) => {
                self.give_up_the_composition();
                let place = self.document.position_nearest_to(pointer);
                self.take_in_turn(InLine::Pointed(Pointed::Drag(place)));
            }
            Input::Wheel { rows } => self.take_pointed(Pointed::Wheel { rows }),
            Input::Resize { rows } => self.document.resize_the_window(rows, self.first_head()),
            Input::Clipboard(text) => self.take_the_clipboard(text),
            Input::AMomentPassed => self.read_what_waited_a_moment(),
            Input::BecameActive => self.have_the_core_look_if_it_is_there(),
            Input::LinkClosed => self.take_the_close_of_the_link(),
            Input::LinkOpened => self.open_again(),
            Input::Composing(text) => self.take_the_composing(text),
            Input::Composed(text) => self.take_the_composed(text),
            Input::Coloured(coloured) => self.document.take_colours(coloured),
        }
        self.go_on_after_an_input();
    }

    /// Does what is to be done after each input and each action run by name: what the view refuses by
    /// itself is refused, and what is in line has its turn, until the line is empty, a row pauses again
    /// or the document is to be read.
    fn go_on_after_an_input(&mut self) {
        loop {
            self.refuse_an_edit_of_a_text_out_of_date();
            self.list_anew();
            let Some((next, typed_for)) = self.next_in_line() else {
                break;
            };
            self.take_from_the_line(next, typed_for);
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
        }
        self.take_now(next);
    }

    fn next_in_line(&mut self) -> Option<(InLine, TypedFor)> {
        if self.is_opening() {
            return None;
        }
        self.exchange.next_in_line()
    }

    /// Takes `next`, which was in line and typed for `typed_for`. An operator, a count or a register that only
    /// keys for a gone text have begun is given up behind the last of those: a `w` pressed now is for the text
    /// that is shown, and is no end of their `d`.
    fn take_from_the_line(&mut self, next: InLine, typed_for: TypedFor) {
        self.typed_for = typed_for;
        self.take_now(next);
        self.typed_for = TypedFor::WhatIsShown;
        if typed_for == TypedFor::WhatIsGone && !self.exchange.has_more_for_what_is_gone() {
            self.drop_what_waits();
        }
    }

    fn take_now(&mut self, next: InLine) {
        match next {
            InLine::Pressed(pressed) => self.take_pressed(pressed),
            InLine::Pointed(pointed) => self.take_pointed(pointed),
            InLine::Action(action) => self.run_now(action),
            InLine::Composed(text) => self.type_what_was_composed(text),
            InLine::CompositionBegun => self.type_what_the_keys_so_far_typed(),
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
        if let Some(insert) = self.insert_of_the_keys_so_far() {
            return self.type_and_go_on(insert, self.typed_for, InLine::Action(action));
        }
        self.drop_the_keys_so_far();
        self.run_a_row_of(vec![action]);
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

    /// Whether the view has nothing to send and awaits no reply. It may still wait for the window to read
    /// the clipboard. It is so too while the core is gone, as nothing is asked of it then.
    pub fn settled(&self) -> bool {
        !self.is_opening() && self.exchange.is_settled()
    }

    /// Whether [`Input::AMomentPassed`] is to be given in a moment: a block is behind its file, and
    /// the core may tell of nothing when it has caught up; or a person's change elsewhere has left it
    /// in doubt whether a block is saved. It is `false` while a request is to be sent or a reply is
    /// awaited, but for a reply that has come and waits for a list: that list may never come.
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
    ///
    /// Where the close of a connection left what was typed in doubt, that is said behind it:
    /// `main  1 block. Look at the last thing you typed`.
    pub fn status(&self) -> Cow<'_, str> {
        let said = self.notice.as_deref().unwrap_or(&self.status);
        match self.last_typed {
            LastTyped::HasAnAnswer => Cow::Borrowed(said),
            LastTyped::IsInDoubt => Cow::Owned(with_the_doubt(said)),
        }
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

    /// What `repeat` would make again: the last change that closed, as it was recorded. `None` before the
    /// first. A change on a selection, an undo and a repeat leave it as it was.
    pub fn recorded_change(&self) -> Option<&Record> {
        self.changes.recorded()
    }

    /// The next thing for the window to do, the oldest first. Taking it means it is done. The colours that
    /// long blocks are owed come last, each block's once for each text that is there when this is asked.
    pub fn next_effect(&mut self) -> Option<Effect> {
        let done_by_an_action = self.effects.pop_front();
        done_by_an_action.or_else(|| self.document.next_colours_owed().map(Effect::ColourBlock))
    }

    /// The keys of a sequence that has begun and waits for more, as a mapping spells them: `g`
    /// once `g` is pressed and `g g` is bound. Empty when none has begun.
    pub fn keys_so_far(&self) -> String {
        self.keys
            .keys_so_far()
            .map_or(String::new(), KeysSoFar::text)
    }

    /// What `press` would do if it were taken now. Nothing changes: a sequence that has begun goes on. With
    /// `j k` bound where a person types and `j` pressed, `k` does more, and a `´` would only type.
    pub fn press_would(&self, press: &KeyPress) -> PressWould {
        if self.is_waiting() {
            return PressWould::WaitItsTurn;
        }
        self.would_after(self.keys.keys_so_far().cloned(), Pressed::of(press))
    }

    /// What the window shows now: the rows from its top, as many as it has, the cursor, and the
    /// status. A window of 20 rows over 39 gives the header and lines 1 to 19; a window of no rows
    /// gives none. While a list is open, of keys or to add from, its rows are not the text's: with 12 of the
    /// 20 taken the frame has the header and lines 1 to 7.
    pub fn frame(&self) -> Frame {
        Frame {
            rows: self.document.rows_in_the_window(&self.covered()),
            cursor: self.cursor(),
            status: self.status().to_string(),
            keys: self.listed_keys.clone(),
            prompt: self.keys.prompt().map(|prompt| prompt.line().to_string()),
            choices: self.listed_choices.clone(),
            composition: self.composition.clone(),
            typed_so_far: self.typed_so_far(),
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
    fn take_pressed(&mut self, pressed: Pressed) {
        let keys = self.keys_with(pressed);
        let typed_for = keys.typed_for();
        match self.asked_for_by(&keys) {
            AskedFor::Actions(actions) => self.run_a_row_typed_for(typed_for, actions),
            AskedFor::TheNextKey => self.keys.keep_the_keys(Some(keys)),
            AskedFor::ToTypeAndGoOn(insert, last) => {
                self.type_and_go_on(insert, typed_for, InLine::Pressed(last));
            }
        }
    }

    /// The keys so far, which are forgotten, and `pressed` behind them.
    fn keys_with(&mut self, pressed: Pressed) -> KeysSoFar {
        let begun = self.keys.take_the_keys_so_far();
        let keys = KeysSoFar::after(begun, pressed, self.keys.context());
        match self.typed_for {
            TypedFor::WhatIsShown => keys,
            TypedFor::WhatIsGone => keys.for_what_is_gone(),
        }
    }

    /// Runs `insert`, which types what a sequence would lose, and ends that sequence. Then it takes what
    /// ended it, `next`: at once when the text went into the prompt, and after the core's reply when
    /// it went into the document. The sequence was typed for `typed_for`.
    fn type_and_go_on(&mut self, insert: Action, typed_for: TypedFor, next: InLine) {
        self.drop_the_keys_so_far();
        self.run_a_row_typed_for(typed_for, vec![insert]);
        if self.has_a_paused_row() {
            self.exchange.put_first_in_line(next, self.typed_for);
        } else {
            self.take_now(next);
        }
    }

    /// What `keys` ask for, each action with the character it wants.
    fn asked_for_by(&self, keys: &KeysSoFar) -> AskedFor {
        let layers = keys.layers(self.keys.mapping());
        match look_up(&layers, keys.sequence(), &|action| {
            could_run_with_a_core(action, self)
        }) {
            Found::Run(actions, character) => AskedFor::Actions(with_character(actions, character)),
            Found::WaitForMore => AskedFor::TheNextKey,
            Found::Nothing => self.asked_for_by_unbound(keys),
        }
    }

    /// What keys ask for that are not bound: the default action if it can run, or `cancel`. Where
    /// characters are typed into something, a sequence loses none of those before its last key.
    fn asked_for_by_unbound(&self, keys: &KeysSoFar) -> AskedFor {
        if let Some((text, last)) = keys.typed_before_the_last()
            && let Some(insert) = self.insert_of(text)
        {
            return AskedFor::ToTypeAndGoOn(insert, last.clone());
        }
        let default = self.keys.action_for_unbound(keys.sequence());
        if can_run(&default, self) {
            AskedFor::Actions(vec![default])
        } else {
            AskedFor::Actions(vec![Action::Cancel])
        }
    }

    /// What `pressed` would do after the sequence `begun`. One that ends the sequence with nothing found is
    /// looked up by itself, as [`View::take_pressed`] does.
    fn would_after(&self, begun: Option<KeysSoFar>, pressed: Pressed) -> PressWould {
        let by_default = default_action(std::slice::from_ref(&pressed));
        let keys = KeysSoFar::after(begun, pressed, self.keys.context());
        match self.asked_for_by(&keys) {
            AskedFor::ToTypeAndGoOn(_, last) => self.would_after(None, last),
            AskedFor::Actions(actions)
                if matches!(by_default, Action::InsertText(_)) && actions == [by_default] =>
            {
                PressWould::OnlyType
            }
            AskedFor::Actions(_) | AskedFor::TheNextKey => PressWould::DoMore,
        }
    }

    /// The `insert_text` of what the keys so far have typed, or `None` where there is nothing to lose:
    /// no sequence has begun, one of its keys typed no character, characters go nowhere, or what they were typed
    /// for is gone.
    pub(super) fn insert_of_the_keys_so_far(&self) -> Option<Action> {
        let keys = self.keys.keys_so_far()?;
        match keys.typed_for() {
            TypedFor::WhatIsShown => self.insert_of(keys.typed()?),
            TypedFor::WhatIsGone => None,
        }
    }

    fn insert_of(&self, text: String) -> Option<Action> {
        let insert = Action::InsertText(Some(text));
        (self.keys.takes_characters() && can_run(&insert, self)).then_some(insert)
    }

    /// Runs what a click, a drag or the wheel is bound to, which is a sequence of its own. A click
    /// or a drag that is bound also ends a sequence that has begun: what that typed goes into the text
    /// or the prompt first, where characters do. One that is not bound does nothing.
    fn take_pointed(&mut self, pointed: Pointed) {
        self.pointed = Some(pointed);
        if let Some(actions) = self.actions_for_the_pointer(pointed) {
            self.run_for_the_pointer(pointed, actions);
        }
        self.pointed = None;
    }

    fn run_for_the_pointer(&mut self, pointed: Pointed, actions: Vec<Action>) {
        if pointed.ends_a_sequence() {
            if let Some(insert) = self.insert_of_the_keys_so_far() {
                return self.type_and_go_on(insert, self.typed_for, InLine::Pointed(pointed));
            }
            self.drop_the_keys_so_far();
        }
        self.run_a_row_of(actions);
    }

    /// Runs `actions` as a row of their own.
    pub(super) fn run_a_row_of(&mut self, actions: Vec<Action>) {
        self.run_a_row_typed_for(self.typed_for, actions);
    }

    fn run_a_row_typed_for(&mut self, typed_for: TypedFor, actions: Vec<Action>) {
        let beginning = Beginning {
            typed: self.settings_in_force().typed,
            has_a_selection: !self.selections.are_all_empty(),
        };
        self.run_the_row(Row::of(actions, beginning).of_keys_typed_for(typed_for));
    }

    /// Runs `row`, and keeps what is left of it when it pauses.
    pub(super) fn run_the_row(&mut self, mut row: Row) {
        let before = std::mem::replace(&mut self.typed_for, row.typed_for());
        let row_is = run_in_order(&mut row, self);
        self.typed_for = before;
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

    fn actions_for_the_pointer(&self, pointed: Pointed) -> Option<Vec<Action>> {
        let layers = active_layers(self.keys.mapping(), self.keys.context());
        match look_up(&layers, &[pointed.pressed()], &|action| {
            could_run_with_a_core(action, self)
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
            &|actions| is_of_use(actions, self),
        )
    }

    pub(crate) fn toggle_the_key_list(&mut self) {
        self.key_list = self.key_list.toggled();
    }

    /// The lines of the list of keys while it is open. The list to add from takes its place.
    fn lines_of_the_key_list(&self) -> Option<Vec<KeyLine>> {
        match self.key_list {
            KeyListState::Open if !self.is_choosing() => Some(self.key_lines()),
            KeyListState::Open | KeyListState::Closed => None,
        }
    }

    /// Works out the open list as an input or an action has left things, and makes room for
    /// it: that of keys, or that to add from. Every frame until the next input shows this list.
    fn list_anew(&mut self) {
        self.listed_choices = self.prompt().and_then(Prompt::choices);
        self.listed_keys = self.lines_of_the_key_list();
        self.make_room_for_the_open_list();
    }

    /// Gives the open list the rows it now needs, at most [`KEY_LIST_ROWS`] for that of keys, and the text the
    /// rest. Anything an input changes can make the list longer or shorter, so this comes after
    /// each one. A cursor that was among the rows shown stays among them, if any are left.
    fn make_room_for_the_open_list(&mut self) {
        let keys = self.listed_keys.as_ref().map_or(0, Vec::len);
        let choices = self
            .listed_choices
            .as_ref()
            .map_or(0, |choices| choices.rows.len());
        self.document
            .give_up_rows(keys.min(KEY_LIST_ROWS).max(choices), self.first_head());
    }

    /// Where the first head is, which the window keeps in view when it has fewer rows for the text.
    pub(super) fn first_head(&self) -> Option<Position> {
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

/// `main  1 block. Look at the last thing you typed`. A text of the core ends with a full stop already.
fn with_the_doubt(said: &str) -> String {
    let sentence = said.trim_end_matches('.');
    format!("{sentence}. {LOOK_AT_WHAT_WAS_TYPED}")
}
