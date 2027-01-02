//! The two buffers of a window: the code and the person's notes. One has the keys. The window shows that one, or both side
//! by side.

use sorcerer_ide::protocol::messages::Request;

use crate::actions::action::{Action, PaneAction};
use crate::core_wait::CoreWait;
use crate::effect::Effect;
use crate::exchange::InLine;
use crate::frame::Frame;
use crate::input::Input;
use crate::register::Register;
use crate::view::View;

/// Shown when the notes are asked for in a window that has none.
const NO_NOTES: &str = "there are no notes here";

/// Shown when a key is to go to a pane that is not there.
const ONLY_ONE_PANE: &str = "only one pane is open: space v opens both";

/// The columns that each of two panes has at the least.
const LEAST_COLUMNS: usize = 40;

/// The columns that no text goes into while there are two panes: the margin of the right one, and a line before that.
const BETWEEN_THE_PANES: usize = 2;

/// Which buffer something is of, or for.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Buffer {
    /// The document `main`.
    #[default]
    Code,
    /// The document `notes`, each block of which is a small file of its own.
    Notes,
}

impl Buffer {
    /// The value that the context `buffer` has in it.
    pub fn name(self) -> &'static str {
        match self {
            Buffer::Code => "code",
            Buffer::Notes => "notes",
        }
    }

    fn other(self) -> Buffer {
        match self {
            Buffer::Code => Buffer::Notes,
            Buffer::Notes => Buffer::Code,
        }
    }
}

/// How the window is shared out.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Panes {
    /// This buffer has all of it, and the keys.
    One(Buffer),
    /// The code is at the left, with this many columns, and the notes are at the right with the others.
    Both { left: usize },
}

/// How many panes the person asked for. A window can be too narrow for two.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Wanted {
    One,
    /// Both, as a key said.
    Both,
    /// Both, as a window opens. Nobody is told where it is too narrow for them.
    BothWhereTheyFit,
}

/// What is beside a pane.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Neighbor {
    None,
    TheOtherPane,
}

/// The view of the code and that of the notes, each on a connection of its own. So each keeps its cursor, its mode and
/// its history, and hears of changes also while the other has the keys. Neither reads the other's state.
///
/// With `i`, `a`, `space p`, `j` pressed at once in the code, the first three are the code's: the `space p` goes to the
/// notes, and the `j` moves the cursor there.
pub struct Buffers {
    code: View,
    notes: Option<View>,
    /// Which one has the keys.
    shown: Buffer,
    wanted: Wanted,
    /// Those of the whole window. `None` until it has told.
    columns: Option<usize>,
    /// Whether the notes were asked for, as they are when a window opens with both. Until then nothing is, as a view opened with
    /// the code alone.
    notes_are_wanted: bool,
}

/// What a view leaves to the one that has the keys next: what is left of the row that went there, and what was pressed
/// behind it.
pub(crate) struct HandedOver {
    pub(crate) to: PaneAction,
    pub(crate) row: Vec<Action>,
    pub(crate) keys: Vec<InLine>,
    /// What was copied last, to be pasted there as it was copied: whole lines as whole lines.
    pub(crate) register: Option<Register>,
}

impl Buffers {
    /// The code alone, which is shown.
    pub fn of(code: View) -> Buffers {
        Buffers {
            code,
            notes: None,
            shown: Buffer::Code,
            wanted: Wanted::One,
            columns: None,
            notes_are_wanted: false,
        }
    }

    /// Takes in the view of the notes, which is not shown yet.
    pub fn take_in_the_notes(&mut self, notes: View) {
        self.notes = Some(notes.with_the_stars_of(&self.code));
    }

    /// Which one is shown and has the keys. With both side by side it is the one of the two that has the keys.
    pub fn shown(&self) -> Buffer {
        self.shown
    }

    /// The view that has the keys.
    pub fn view(&self) -> &View {
        match (self.shown, &self.notes) {
            (Buffer::Notes, Some(notes)) => notes,
            _ => &self.code,
        }
    }

    fn view_mut(&mut self) -> &mut View {
        match (self.shown, &mut self.notes) {
            (Buffer::Notes, Some(notes)) => notes,
            _ => &mut self.code,
        }
    }

    /// The view of `buffer`, or `None` for notes that are not there.
    pub fn view_of(&self, buffer: Buffer) -> Option<&View> {
        match buffer {
            Buffer::Code => Some(&self.code),
            Buffer::Notes => self.notes.as_ref(),
        }
    }

    fn view_of_mut(&mut self, buffer: Buffer) -> Option<&mut View> {
        match buffer {
            Buffer::Code => Some(&mut self.code),
            Buffer::Notes => self.notes.as_mut(),
        }
    }

    // --- What comes in ---

    /// Takes what a person did, or what the window tells. A key, a click and the wheel are for the view that has the keys.
    /// The size of the window, a moment that has passed and the colors of a long block are for both, as each view knows
    /// what of it is its own. So is a step of the stars, which turn bright together. That the window became active is for the
    /// code's: one look at the disk is enough.
    pub fn take(&mut self, input: Input) {
        match input {
            Input::Width { columns } => {
                self.columns = Some(columns);
                self.share_the_columns();
            }
            Input::Resize { .. }
            | Input::AMomentPassed
            | Input::StarsMoveOn
            | Input::TimeIs { .. }
            | Input::Themes(_)
            | Input::Colored(_) => {
                if let Some(notes) = &mut self.notes {
                    notes.take(input.clone());
                }
                self.code.take(input);
            }
            Input::BecameActive => self.code.take(input),
            _ => self.view_mut().take(input),
        }
        self.go_where_a_key_said();
    }

    /// Takes what is for the view of `buffer` alone, whether it has the keys or not: a message of its core, that its link
    /// has closed or is there again, the clipboard's text that it asked for, and the wheel over its pane.
    pub fn take_for(&mut self, buffer: Buffer, input: Input) {
        if let Some(view) = self.view_of_mut(buffer) {
            view.take(input);
        }
        self.go_where_a_key_said();
    }

    /// Runs one action as a key bound to it would, in the view that has the keys.
    pub fn run(&mut self, action: Action) {
        self.view_mut().run(action);
        self.go_where_a_key_said();
    }

    // --- Which one has the keys ---

    /// The person clicked in the pane of `buffer`, which has the keys from now on.
    pub fn go_by_a_click(&mut self, buffer: Buffer) {
        if buffer == self.shown {
            return;
        }
        let handed_over = self.view_mut().hand_over_by_a_click(buffer);
        self.give_the_keys_to(buffer);
        self.close_a_panel_without_the_keys();
        self.view_mut().take_over(handed_over);
    }

    /// Does with the panes what a key has said, and gives the keys that were pressed behind that one to the view that has
    /// them then.
    fn go_where_a_key_said(&mut self) {
        self.stay_where_a_click_went();
        while let Some(handed_over) = self.view_mut().hand_over() {
            let done = self.change_the_panes(handed_over.to);
            self.view_mut().take_over(handed_over);
            if let Err(why) = done {
                self.view_mut().give_notice(why.to_string());
            }
        }
        self.close_a_panel_without_the_keys();
    }

    /// The panels are of the code, and one is open only while the code has the keys. It can also open after a click in the
    /// notes, as the core answers a key from before that.
    fn close_a_panel_without_the_keys(&mut self) {
        if self.shown != Buffer::Code {
            self.code.close_a_panel_without_the_keys();
        }
    }

    /// A key that was in line as the person clicked in the other pane can say to go over. They have gone since, so what is
    /// behind that key goes on where it was pressed.
    fn stay_where_a_click_went(&mut self) {
        let Some(left) = self.view_of_mut(self.shown.other()) else {
            return;
        };
        while let Some(handed_over) = left.hand_over() {
            left.take_over(handed_over);
        }
    }

    fn change_the_panes(&mut self, to: PaneAction) -> Result<(), &'static str> {
        if self.notes.is_none() {
            return Err(NO_NOTES);
        }
        match (to, self.panes()) {
            (PaneAction::Other, _) => self.give_the_keys_to(self.shown.other()),
            (PaneAction::To(_), Panes::One(_)) => return Err(ONLY_ONE_PANE),
            (PaneAction::To(buffer), Panes::Both { .. }) => self.give_the_keys_to(buffer),
            (PaneAction::Both, Panes::One(_)) => self.want(Wanted::Both),
            (PaneAction::Both, Panes::Both { .. }) => self.want(Wanted::One),
        }
        Ok(())
    }

    /// The notes are saved whenever they are left. Nothing waits for that, and where it cannot be done they are left all
    /// the same: the core has them.
    fn give_the_keys_to(&mut self, buffer: Buffer) {
        if buffer == self.shown {
            return;
        }
        self.code.have_the_answers_seen();
        match buffer {
            Buffer::Notes => self.have_the_notes_made(),
            Buffer::Code => self.view_mut().save_the_notes(),
        }
        self.shown = buffer;
        self.view_mut().have_the_person_back();
    }

    fn have_the_notes_made(&mut self) {
        self.notes_are_wanted = true;
        if let Some(notes) = &mut self.notes {
            notes.ask_for_missing_notes();
        }
    }

    // --- How the window is shared out ---

    /// How many panes there are, and whose. A window that is too narrow for two has one, until it is made wider.
    pub fn panes(&self) -> Panes {
        match self.columns_of_both() {
            Some((left, _)) => Panes::Both { left },
            None => Panes::One(self.shown),
        }
    }

    fn want(&mut self, wanted: Wanted) {
        self.wanted = wanted;
        if wanted != Wanted::One {
            self.have_the_notes_made();
        }
        self.share_the_columns();
    }

    /// Has both panes open from the start, where the window has the room. Nobody asked for that with a key, so nothing is said
    /// where it has not. The code has the keys.
    pub fn open_with_both(&mut self) {
        self.want(Wanted::BothWhereTheyFit);
    }

    /// Tells each view how many columns it has, and the person why there is one pane where they asked for two. The view
    /// that is not shown is told of the whole window, which it has when it is.
    fn share_the_columns(&mut self) {
        let Some(columns) = self.columns else {
            return;
        };
        let of_two = self.columns_of_both();
        let (code, notes) = of_two.unwrap_or((columns, columns));
        let beside = match of_two {
            Some(_) => Neighbor::TheOtherPane,
            None => Neighbor::None,
        };
        for (buffer, columns) in [(Buffer::Code, code), (Buffer::Notes, notes)] {
            if let Some(view) = self.view_of_mut(buffer) {
                view.say_what_is_beside(beside);
                view.take(Input::Width { columns });
            }
        }
        if self.wanted == Wanted::Both && of_two.is_none() {
            self.view_mut().give_notice(too_narrow_text(columns));
        }
    }

    /// The columns of the left and the right pane, or `None` where there is one: the person wants no more, there are no
    /// notes, or the window is too narrow.
    fn columns_of_both(&self) -> Option<(usize, usize)> {
        let are_wanted = self.wanted != Wanted::One && self.notes.is_some();
        self.columns.filter(|_| are_wanted).and_then(columns_of_two)
    }

    // --- What goes out ---

    /// The next request to send on the link of `buffer`. Taking it means it is sent.
    pub fn next_request(&mut self, buffer: Buffer) -> Option<Request> {
        if !self.is_wanted(buffer) {
            return None;
        }
        self.view_of_mut(buffer)?.next_request()
    }

    /// The word of where the cursor of `buffer` is, as [`View::next_word_of_the_cursor`] has it. It goes on the link of
    /// `buffer`, before the next request.
    pub fn next_word_of_the_cursor(&mut self, buffer: Buffer) -> Option<Request> {
        if !self.is_wanted(buffer) {
            return None;
        }
        self.view_of_mut(buffer)?.next_word_of_the_cursor()
    }

    /// Whether the view of `buffer` has nothing to send and awaits no reply.
    pub fn settled(&self, buffer: Buffer) -> bool {
        !self.is_wanted(buffer) || self.view_of(buffer).is_none_or(View::settled)
    }

    fn is_wanted(&self, buffer: Buffer) -> bool {
        buffer == Buffer::Code || self.notes_are_wanted
    }

    /// What each view waits for of its core, for the window to time. Each goes back to the view of its buffer.
    pub fn core_waits(&self) -> Vec<(Buffer, CoreWait)> {
        let wanted = [Buffer::Code, Buffer::Notes].into_iter();
        let wanted = wanted.filter(|buffer| self.is_wanted(*buffer));
        let views = wanted.filter_map(|buffer| Some((buffer, self.view_of(buffer)?)));
        let waits = views.flat_map(|(buffer, view)| {
            let waits = view.core_waits().into_iter();
            waits.map(move |wait| (buffer, wait))
        });
        waits.collect()
    }

    /// Whether one of the views wants [`Input::AMomentPassed`] in a moment.
    pub fn wants_a_moment(&self) -> bool {
        let notes = self.notes.as_ref().filter(|_| self.notes_are_wanted);
        self.code.wants_a_moment() || notes.is_some_and(View::wants_a_moment)
    }

    /// The next thing for the window to do, and the view that asks for it.
    pub fn next_effect(&mut self) -> Option<(Buffer, Effect)> {
        let of_the_code = self.code.next_effect().map(|effect| (Buffer::Code, effect));
        of_the_code.or_else(|| {
            let effect = self.notes.as_mut()?.next_effect()?;
            Some((Buffer::Notes, effect))
        })
    }

    /// What the pane with the keys shows now.
    pub fn frame(&self) -> Frame {
        self.view().frame()
    }

    /// What the pane of `buffer` shows now. Without the keys it has no cursor.
    pub fn frame_of(&self, buffer: Buffer) -> Frame {
        match self.view_of(buffer) {
            Some(view) if buffer != self.shown => view.frame().without_the_keys(),
            _ => self.frame(),
        }
    }
}

/// The columns of the left and the right one of two panes in a window with `columns`: 49 and 50 of 101. `None` where one
/// would have fewer than [`LEAST_COLUMNS`].
fn columns_of_two(columns: usize) -> Option<(usize, usize)> {
    let for_the_text = columns.checked_sub(BETWEEN_THE_PANES)?;
    let left = for_the_text / 2;
    (left >= LEAST_COLUMNS).then_some((left, for_the_text - left))
}

fn too_narrow_text(columns: usize) -> String {
    let needed = 2 * LEAST_COLUMNS + BETWEEN_THE_PANES;
    format!(
        "the window is too narrow for two panes: it has {columns} columns, and they need {needed}"
    )
}
