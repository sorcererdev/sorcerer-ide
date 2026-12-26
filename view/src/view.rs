//! The view: a value that takes input and says what to send to the core. It has no thread and does
//! no I/O; the link carries what it asks.

use std::collections::VecDeque;

use sorcerer_ide::protocol::messages::{Reply, Request, WireBlock};

use crate::actions::action::{Action, End, Object, OperatorName, Target};
use crate::actions::operators::{Taken, TakenFromAll, copied, effect_of_copying};
use crate::actions::run::{can_run, could_run, run_in_order};
use crate::colour::colours::Colours;
use crate::context::Context;
use crate::copy::DocumentCopy;
use crate::effect::Effect;
use crate::frame::{Cursor, Frame, KeyLine};
use crate::input::Input;
use crate::keys::key_list::{KeyListState, key_list, keys_after};
use crate::keys::lookup::{
    Found, KeysSoFar, Pressed, active_layers, default_action, look_up, with_character,
};
use crate::keys::mapping::{Mapping, Moves};
use crate::keys::settings_in_force::{InForce, settings_in_force};
use crate::layout::DocumentLayout;
use crate::opening::{Awaited, Opening};
use crate::pointed::Pointed;
use crate::prompt::Prompt;
use crate::register::Register;
use crate::scroll::Scroll;
use crate::selections::position::Position;
use crate::selections::selection::{Covered, Selection};
use crate::selections::selection_set::SelectionSet;
use crate::selections::targets::{Ground, rows_the_window_moves};
use crate::selections::text::{DocumentText, Place};
use crate::waiting::Waiting;

/// The view of one document: its copy of the blocks, the rows laid out from them, the status row,
/// the selections, the exchange that opens it, and the mapping its keys are looked up in.
///
/// Opening on `main` with `src/platform/adapters/fixed_clock.rs` to show, it waits for the
/// document its link watches. With no block of that file in it, it asks for the file's own node,
/// then adds that node at the top: three replies, one request in flight at a time. It is settled
/// then, its copy holds the block of 38 lines and its status reads `main  1 block`.
pub struct View {
    copy: DocumentCopy,
    layout: DocumentLayout,
    scroll: Scroll,
    selections: SelectionSet,
    opening: Opening,
    status: String,
    /// Shown in place of the status until the next key.
    notice: Option<String>,
    colours: Box<dyn Colours>,
    mapping: Mapping,
    /// Changed with `waiting`, by `wait_for`.
    context: Context,
    /// The sequence that has begun and waits for more keys, if any.
    keys_so_far: Option<KeysSoFar>,
    waiting: Waiting,
    /// What was last copied.
    register: Option<Register>,
    /// What the window has not yet been told to do, the oldest first.
    effects: VecDeque<Effect>,
    /// The line being typed, while the prompt is open. Changed with `context`, by `set_prompt`.
    prompt: Option<Prompt>,
    key_list: KeyListState,
    /// What the pointer or the wheel did, while the actions bound to it run.
    pointed: Option<Pointed>,
}

impl View {
    /// A view that has asked for nothing yet: it waits for the document its link watches. `show`
    /// is a file to add at the top when the document has no block of it. `mapping` says what each
    /// key does.
    pub fn opening(show: Option<String>, colours: Box<dyn Colours>, mapping: Mapping) -> View {
        View {
            copy: DocumentCopy::default(),
            layout: DocumentLayout::default(),
            scroll: Scroll::default(),
            selections: SelectionSet::default(),
            opening: Opening::Awaiting(Awaited::Document { show }),
            status: String::new(),
            notice: None,
            colours,
            context: Context::at_the_start(&mapping),
            mapping,
            keys_so_far: None,
            waiting: Waiting::default(),
            register: None,
            effects: VecDeque::new(),
            prompt: None,
            key_list: KeyListState::default(),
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
    /// opening exchange on; a refusal ends the exchange, and its text is the status.
    pub fn take(&mut self, input: Input) {
        match input {
            Input::FromCore(reply) => self.take_reply(&reply),
            Input::Key(press) => self.take_pressed(Pressed::of(&press)),
            Input::Click(pointer) => self.take_pointed(Pointed::Click(pointer)),
            Input::Drag(pointer) => self.take_pointed(Pointed::Drag(pointer)),
            Input::Wheel { rows } => self.take_pointed(Pointed::Wheel { rows }),
            Input::Resize { rows } => {
                self.scroll = self.scroll.resized(rows, self.layout.total_rows());
            }
        }
    }

    /// Runs one action as a key bound to it would: `move down` moves the cursor a line down. When
    /// it cannot run nothing changes, and the status row says so. A sequence of keys that has begun
    /// is dropped.
    pub fn run(&mut self, action: Action) {
        self.notice = None;
        self.drop_the_keys_so_far();
        run_in_order(&[action], self);
    }

    /// The next request to send, when none is waiting for its reply. Taking it means it is sent:
    /// until its reply has been taken, this gives `None`.
    pub fn next_request(&mut self) -> Option<Request> {
        match std::mem::replace(&mut self.opening, Opening::Done) {
            Opening::ToSend { request, then } => {
                self.opening = Opening::Awaiting(then);
                Some(request)
            }
            waiting_or_done => {
                self.opening = waiting_or_done;
                None
            }
        }
    }

    /// Whether the view has nothing to send and awaits no reply.
    pub fn settled(&self) -> bool {
        matches!(self.opening, Opening::Done)
    }

    /// The copy: the document's blocks, top first.
    pub fn blocks(&self) -> &[WireBlock] {
        self.copy.blocks()
    }

    /// The status row: the core's text for the last refusal, or else the document's name and its
    /// number of blocks, such as `main  2 blocks`. Empty until the document has come. An action
    /// that could not run is named in its place until the next key.
    pub fn status(&self) -> &str {
        self.notice.as_deref().unwrap_or(&self.status)
    }

    /// The selections: one, empty, at the first byte of the first block that has text once the
    /// document has come. None before that, and none in a document with no text.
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
        self.context.value(name)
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
        self.keys_so_far
            .as_ref()
            .map_or(String::new(), KeysSoFar::text)
    }

    /// What the window shows now: the rows from its top, as many as it has, the cursor, and the
    /// status. A window of 20 rows over 39 gives the header and lines 1 to 19; a window of no rows
    /// gives none.
    pub fn frame(&self) -> Frame {
        Frame {
            rows: self.layout.rows(
                self.copy.blocks(),
                self.scroll.top(),
                self.scroll.height(),
                &self.covered(),
            ),
            cursor: self.cursor(),
            status: self.status().to_string(),
            keys: match self.key_list {
                KeyListState::Closed => None,
                KeyListState::Open => Some(self.key_lines()),
            },
            prompt: self.prompt.as_ref().map(|prompt| prompt.line().to_string()),
        }
    }

    fn take_reply(&mut self, reply: &Reply) {
        let was_settled = self.settled();
        let previous = std::mem::take(&mut self.copy);
        self.copy = previous.clone().after(reply);
        self.layout = DocumentLayout::after(
            previous.blocks(),
            std::mem::take(&mut self.layout),
            self.copy.blocks(),
            self.colours.as_ref(),
        );
        self.scroll = self.scroll.within(self.layout.total_rows());
        // Until the exchange is done a block may still go in above, and the cursor starts there.
        if !was_settled {
            self.selections = SelectionSet::default();
        }
        self.selections = self.selections.kept_in(&self.text());
        self.rest_the_heads();
        let opening = std::mem::replace(&mut self.opening, Opening::Done);
        self.opening = opening.after(reply, &self.copy);
        self.status = match reply {
            Reply::Refused(refusal) => refusal.text.clone(),
            Reply::Ok(_) => self.copy.summary_text(),
        };
    }

    /// Adds `pressed` to the keys so far, and runs what they are bound to. When a longer sequence
    /// starts like them, they are kept and the next key decides. Otherwise they are dropped.
    fn take_pressed(&mut self, pressed: Pressed) {
        self.notice = None;
        let keys = KeysSoFar::after(self.keys_so_far.take(), pressed, &self.context);
        match self.actions_for(&keys) {
            Some(actions) => run_in_order(&actions, self),
            None => self.keys_so_far = Some(keys),
        }
    }

    /// The actions `keys` ask for, each with the character it wants, or `None` when the next key
    /// decides. Keys that are not bound ask for the default action if it can run, or for nothing.
    fn actions_for(&self, keys: &KeysSoFar) -> Option<Vec<Action>> {
        let layers = keys.layers(&self.mapping);
        match look_up(&layers, keys.sequence(), &|action| can_run(action, self)) {
            Found::Run(actions, character) => Some(with_character(actions, character)),
            Found::WaitForMore => None,
            Found::Nothing => Some(self.actions_for_unbound(keys)),
        }
    }

    fn actions_for_unbound(&self, keys: &KeysSoFar) -> Vec<Action> {
        let default = default_action(keys.sequence());
        if can_run(&default, self) {
            vec![default]
        } else {
            vec![Action::Cancel]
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
            run_in_order(&actions, self);
        }
        self.pointed = None;
    }

    fn actions_for_the_pointer(&self, pointed: Pointed) -> Option<Vec<Action>> {
        let layers = active_layers(&self.mapping, &self.context);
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
        let could_run = |action: &Action| could_run(action, self);
        match &self.keys_so_far {
            None => key_list(&active_layers(&self.mapping, &self.context), &could_run),
            Some(keys) => keys_after(keys.sequence(), &keys.layers(&self.mapping), &could_run),
        }
    }

    pub(crate) fn toggle_the_key_list(&mut self) {
        self.key_list = self.key_list.toggled();
    }

    /// The prompt, while it is open.
    pub(crate) fn prompt(&self) -> Option<&Prompt> {
        self.prompt.as_ref()
    }

    /// Opens the prompt, changes its line, or closes it, and has the context say so.
    pub(crate) fn set_prompt(&mut self, prompt: Option<Prompt>) {
        self.context = self.context.with_the_prompt(prompt.as_ref());
        self.prompt = prompt;
    }

    /// The action the prompt's line asks for, as [`Prompt::action`] says.
    pub(crate) fn action_in_the_prompt(&self) -> Result<Option<Action>, String> {
        self.prompt
            .as_ref()
            .map_or(Ok(None), |prompt| prompt.action(&self.mapping))
    }

    /// Leaves `effect` for the window, after those it has not taken yet.
    pub(crate) fn ask_the_window(&mut self, effect: Effect) {
        self.effects.push_back(effect);
    }

    /// The place in the text nearest to the pointer, while an action bound to a click or a drag
    /// runs. `None` otherwise, and in a document with no text.
    pub(crate) fn position_at_the_pointer(&self) -> Option<Position> {
        let pointer = self.pointed?.pointer()?;
        self.text().nearest_to_place(Place {
            row: self.scroll.top().saturating_add(pointer.row),
            column: pointer.column,
        })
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
        let rows = self.rows_turned().unwrap_or(0);
        self.scroll = self.scroll.scrolled(rows, self.layout.total_rows());
    }

    /// The value of every context, for an action to ask what can be set.
    pub(crate) fn whole_context(&self) -> &Context {
        &self.context
    }

    /// Sets the mapping's context `name` to `value`. `can_run` has asked whether it can be set;
    /// where it cannot, the context stays as it was.
    pub(crate) fn set_context(&mut self, name: &str, value: &str) {
        if let Some(context) = self.context.with(name, value) {
            self.context = context;
        }
    }

    /// Forgets a sequence that has begun, so the next key starts a new one.
    pub(crate) fn drop_the_keys_so_far(&mut self) {
        self.keys_so_far = None;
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
    /// empty.
    pub(crate) fn has_an_object_to_select(&self, object: &Object) -> bool {
        let covers = self.settings_in_force().selection;
        self.selections
            .have_an_object(object, self.waiting.count(), covers, &self.text())
    }

    /// Moves every head to `target`, and the window with it for a half-window target.
    fn send_the_heads_to(&mut self, target: &Target, moves: Moves) {
        let count = self.use_the_count();
        self.scroll = self.scroll_for(target, count);
        let settings = InForce {
            moves,
            ..self.settings_in_force()
        };
        self.selections = self
            .selections
            .moved(target, &self.ground_for(target, count), &settings);
        self.scroll = self.scroll.scrolled(
            rows_the_window_moves(target, self.scroll.half_height()),
            self.layout.total_rows(),
        );
    }

    /// What a motion to `target` goes over, with `count` typed before it.
    fn ground_for(&self, target: &Target, count: Option<usize>) -> Ground<'_> {
        Ground {
            text: self.text(),
            count,
            half_window: self.scroll_for(target, count).half_height(),
        }
    }

    /// The window as `target` finds it: a count before a half window sets how many rows that is.
    fn scroll_for(&self, target: &Target, count: Option<usize>) -> Scroll {
        match (target, count) {
            (Target::HalfWindowDown | Target::HalfWindowUp, Some(rows)) => {
                self.scroll.with_half_height(rows)
            }
            _ => self.scroll,
        }
    }

    /// The count that waits, which waits no more.
    fn use_the_count(&mut self) -> Option<usize> {
        let count = self.waiting.count();
        self.wait_for(self.waiting.without_the_count());
        count
    }

    /// What waits for a later action.
    pub(crate) fn waiting(&self) -> &Waiting {
        &self.waiting
    }

    /// Makes `waiting` what waits, and has the contexts say so.
    pub(crate) fn wait_for(&mut self, waiting: Waiting) {
        self.context = self.context.with_what_waits(&waiting);
        self.waiting = waiting;
    }

    /// Forgets the count, the register and the operator that wait.
    pub(crate) fn drop_what_waits(&mut self) {
        self.wait_for(Waiting::default());
    }

    /// Has `operator` act on the selections, which stay as they are. When all are empty it waits
    /// for a motion instead.
    pub(crate) fn operate(&mut self, operator: OperatorName) {
        if self.selections.are_all_empty() {
            self.wait_for(self.waiting.with_operator(operator));
        } else {
            self.act(operator, &self.covered());
        }
    }

    /// Has the waiting `operator` act on what lies between each head and `target`.
    pub(crate) fn operate_up_to(&mut self, operator: OperatorName, target: &Target) {
        let ground = self.ground_for(target, self.waiting.count());
        let taken = TakenFromAll::by(&self.selections, |selection| {
            Taken::up_to(target, selection, &ground)
        });
        self.act_on_what_is_taken(operator, taken);
    }

    /// Has the waiting `operator` act on the `object` at each head.
    pub(crate) fn operate_over(&mut self, operator: OperatorName, object: &Object) {
        let (count, text) = (self.waiting.count(), self.text());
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
                .extend(effect_of_copying(self.waiting.register(), &copied));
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
        let rows = self
            .selections
            .first()
            .and_then(|selection| self.text().rows_showing(selection.head()));
        if let Some(rows) = rows {
            self.scroll = self.scroll.showing(rows);
        }
    }

    /// The cursor of the first selection, when its row is among those shown.
    fn cursor(&self) -> Option<Cursor> {
        let place = self.text().place_of(self.selections.first()?.head())?;
        let row = place.row.checked_sub(self.scroll.top())?;
        (row < self.scroll.height()).then_some(Cursor {
            row,
            column: place.column,
            shape: self.settings_in_force().cursor,
        })
    }

    /// The document's text as lines, for the selections to move in.
    fn text(&self) -> DocumentText<'_> {
        self.layout.text(self.copy.blocks())
    }

    fn settings_in_force(&self) -> InForce {
        settings_in_force(&active_layers(&self.mapping, &self.context))
    }
}
