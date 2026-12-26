//! The view: a value that takes input and says what to send to the core. It has no thread and does
//! no I/O; the link carries what it asks.

use sorcerer_ide::protocol::messages::{
    Answer, Reply, Request, WireBlock, WireNode, WireNodeLine, WirePlace,
};

use crate::actions::action::{Action, End, Target};
use crate::actions::run::{can_run, run_in_order};
use crate::colour::colours::Colours;
use crate::context::Context;
use crate::copy::DocumentCopy;
use crate::frame::{Cursor, Frame};
use crate::input::Input;
use crate::keys::lookup::{
    Found, KeysSoFar, Pressed, active_layers, default_action, look_up, with_character,
};
use crate::keys::mapping::{Mapping, Moves};
use crate::keys::settings_in_force::{InForce, settings_in_force};
use crate::layout::DocumentLayout;
use crate::scroll::Scroll;
use crate::selections::selection::{Covered, Selection};
use crate::selections::targets::{gone_to, rows_the_window_moves};
use crate::selections::text::DocumentText;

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
    selections: Vec<Selection>,
    opening: Opening,
    status: String,
    /// Shown in place of the status until the next key.
    notice: Option<String>,
    colours: Box<dyn Colours>,
    mapping: Mapping,
    context: Context,
    /// The sequence that has begun and waits for more keys, if any.
    keys_so_far: Option<KeysSoFar>,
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
            selections: vec![],
            opening: Opening::Awaiting(Awaited::Document { show }),
            status: String::new(),
            notice: None,
            colours,
            context: Context::at_the_start(&mapping),
            mapping,
            keys_so_far: None,
        }
    }

    /// Takes one input. A reply from the core changes the copy and the status, and moves the
    /// opening exchange on; a refusal ends the exchange, and its text is the status.
    pub fn take(&mut self, input: Input) {
        match input {
            Input::FromCore(reply) => self.take_reply(&reply),
            Input::Key(press) => self.take_pressed(Pressed::of(&press)),
            Input::Scroll { rows } => {
                self.scroll = self.scroll.scrolled(rows, self.layout.total_rows());
            }
            Input::Resize { rows } => {
                self.scroll = self.scroll.resized(rows, self.layout.total_rows());
            }
        }
    }

    /// Runs one action as a key bound to it would: `move down` moves the cursor a line down. When
    /// it cannot run nothing changes, and the status row says so.
    pub fn run(&mut self, action: Action) {
        self.notice = None;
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
        &self.selections
    }

    /// What each selection covers under the settings in force. With `selection = "with_its_ends"`, a
    /// selection from 1028 to 1031 of version A of `fixed_clock.rs` covers 1028 to 1032.
    pub fn covered(&self) -> Vec<Covered> {
        let covers = self.settings_in_force().selection;
        let text = self.text();
        self.selections
            .iter()
            .filter_map(|selection| selection.covered(covers, &text))
            .collect()
    }

    /// The value the context `name` has now, or `None` when there is no such context: `prompt` is
    /// `closed` in a view that has just opened.
    pub fn context(&self, name: &str) -> Option<&str> {
        self.context.value(name)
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
        }
    }

    fn take_reply(&mut self, reply: &Reply) {
        let was_settled = self.settled();
        let previous = std::mem::take(&mut self.copy);
        self.copy = copy_after(previous.clone(), reply);
        self.layout = DocumentLayout::after(
            previous.blocks(),
            std::mem::take(&mut self.layout),
            self.copy.blocks(),
            self.colours.as_ref(),
        );
        self.scroll = self.scroll.within(self.layout.total_rows());
        // Until the exchange is done a block may still go in above, and the cursor starts there.
        if !was_settled {
            self.selections = vec![];
        }
        self.keep_the_selections_in_the_text();
        self.rest_the_heads();
        let opening = std::mem::replace(&mut self.opening, Opening::Done);
        self.opening = opening.after(reply, &self.copy);
        self.status = match reply {
            Reply::Refused(refusal) => refusal.text.clone(),
            Reply::Ok(_) => self.copy.summary_text(),
        };
    }

    /// Keeps every selection the text still has a place for. When none is left there is one, empty,
    /// at the start of the first block that has text, or none without text.
    fn keep_the_selections_in_the_text(&mut self) {
        let text = self.text();
        let kept: Vec<Selection> = self
            .selections
            .iter()
            .filter_map(|selection| selection.kept_in(&text))
            .collect();
        self.selections = if kept.is_empty() {
            let start = text.first_position();
            start.map(Selection::empty_at).into_iter().collect()
        } else {
            kept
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
            vec![]
        }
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

    /// Moves every head to `target`, and the window with it for a half-window target.
    fn send_the_heads_to(&mut self, target: &Target, moves: Moves) {
        let half_window = self.scroll.half_height();
        self.change_each_selection(|selection, text, settings| {
            let settings = InForce { moves, ..*settings };
            gone_to(target, selection, text, half_window, &settings)
        });
        self.scroll = self.scroll.scrolled(
            rows_the_window_moves(target, half_window),
            self.layout.total_rows(),
        );
    }

    /// Makes every selection empty, at its start, its end or its head.
    pub(crate) fn collapse_selections(&mut self, end: End) {
        self.change_each_selection(|selection, text, _| selection.collapsed_to(end, text));
    }

    /// Pulls every head back to where the settings in force let it rest.
    pub(crate) fn rest_the_heads(&mut self) {
        self.change_each_selection(|selection, text, settings| selection.rested(settings, text));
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

    /// Puts what `changed` gives for each selection in its place.
    fn change_each_selection(
        &mut self,
        changed: impl Fn(&Selection, &DocumentText, &InForce) -> Selection,
    ) {
        let (text, settings) = (self.text(), self.settings_in_force());
        self.selections = self
            .selections
            .iter()
            .map(|selection| changed(selection, &text, &settings))
            .collect();
    }
}

/// The copy as `reply` leaves it: a document replaces it, a block added goes first, and every
/// other reply leaves it as it was.
fn copy_after(copy: DocumentCopy, reply: &Reply) -> DocumentCopy {
    match reply {
        Reply::Ok(Answer::Document(document)) => DocumentCopy::of(document.clone()),
        Reply::Ok(Answer::BlockAdded { block }) => copy.with_block_first(block.clone()),
        _ => copy,
    }
}

/// Where the opening exchange stands.
enum Opening {
    /// `request` is to be sent; once it is, `then` is awaited.
    ToSend { request: Request, then: Awaited },
    /// A reply is awaited.
    Awaiting(Awaited),
    /// Nothing is to be sent or awaited.
    Done,
}

/// The reply the opening exchange awaits.
enum Awaited {
    /// The document, whose `Watch` the link sent; `show` is the file to add, if any.
    Document { show: Option<String> },
    /// The own node of `file`, to add it.
    OwnNode { file: String },
    /// The block made of that node.
    Block,
}

impl Opening {
    /// Where the exchange stands once `reply` is taken and `copy` is as it left it. A refusal ends
    /// it; a reply it does not await, such as a document the core sent of itself, leaves it where
    /// it was.
    fn after(self, reply: &Reply, copy: &DocumentCopy) -> Opening {
        match (self, reply) {
            (_, Reply::Refused(_)) => Opening::Done,
            (
                Opening::Awaiting(Awaited::Document { show: Some(file) }),
                Reply::Ok(Answer::Document(_)),
            ) if !copy.shows(&file) => Opening::ToSend {
                request: own_node_of(&file),
                then: Awaited::OwnNode { file },
            },
            (Opening::Awaiting(Awaited::Document { .. }), Reply::Ok(Answer::Document(_))) => {
                Opening::Done
            }
            (Opening::Awaiting(Awaited::OwnNode { file }), Reply::Ok(Answer::Nodes(lines))) => {
                match the_file_node(lines) {
                    Some(node) => Opening::ToSend {
                        request: block_at_the_top(copy.name(), file, node),
                        then: Awaited::Block,
                    },
                    None => Opening::Done,
                }
            }
            (Opening::Awaiting(Awaited::Block), Reply::Ok(Answer::BlockAdded { .. })) => {
                Opening::Done
            }
            (unchanged, _) => unchanged,
        }
    }
}

/// The request for the own node of `file`: the node of kind `file`, which spans the whole file.
fn own_node_of(file: &str) -> Request {
    Request::Nodes {
        file: file.to_string(),
        kind: Some("file".to_string()),
        lines: None,
    }
}

fn the_file_node(lines: &[WireNodeLine]) -> Option<WireNode> {
    lines
        .iter()
        .find(|line| line.kind == "file")
        .map(|line| line.node.clone())
}

fn block_at_the_top(document: &str, file: String, node: WireNode) -> Request {
    Request::AddBlock {
        document: document.to_string(),
        file,
        node,
        place: WirePlace::Top,
    }
}
