#![cfg(target_os = "macos")]
//! The window of one document: it holds the view, passes it what the window sees, tells it when a person
//! comes back to it, and follows the system's light or dark setting.

use std::sync::Arc;

use async_channel::{Receiver, Sender};
use gpui::{
    Capslock, ClipboardItem, Context, FocusHandle, IntoElement, Keystroke, MouseDownEvent, Pixels,
    Point, Render, ScrollDelta, Subscription, Task, Window, WindowAppearance, px,
};
use sorcerer_ide_view::buffers::{Buffer, Buffers, Panes};
use sorcerer_ide_view::effect::{ColorsOwed, Effect};
use sorcerer_ide_view::frame::Frame;
use sorcerer_ide_view::input::{Input, Pointer};
use sorcerer_ide_view::keys::key::{KeyPress, Modifiers};
use sorcerer_ide_view::keys::lookup::KeysWait;
use sorcerer_ide_view::link::core_link::CoreLink;
use sorcerer_ide_view::link::reading::FromTheLink;
use sorcerer_ide_view::view::View;

use crate::built_in_themes::flatwhite;
use crate::choosing_a_theme::{theme_named, themes_to_tell};
use crate::coloring::Coloring;
use crate::frame_element::{FrameElement, Painted};
use crate::glowing::WorkShown;
use crate::measuring::{Paint, tell_of_the_paint};
use crate::messages::{Asked, Connection, TimedWait};
use crate::pane_motion::PaneMotion;
use crate::settings::WINDOW_FILE;
use crate::theme::{Palette, Theme};

/// The window's title for the repository folder named `repository`: for `sorcerer-ide`, it is
/// `sorcerer-ide — Sorcerer IDE`.
pub fn title_of(repository: &str) -> String {
    format!("{repository} — Sorcerer IDE")
}

/// The root of the window: the views of the code and the notes, the connection of each to the core, the
/// input method's text, the rows and columns the views were last told of, what moves in each pane, where the
/// pointer drags, the focus its element holds, the last key pressed, the
/// theme, and what was painted last. The last key and what was painted are kept here for the
/// tests.
///
/// Over version A of `fixed_clock.rs` in a window 400 pixels high, the view is told it has 19 rows
/// of text, and the window paints the header, lines 1 to 18 and the status row.
pub struct DocumentWindow {
    pub(crate) buffers: Buffers,
    /// The connection of the code, which watches `main`.
    pub(crate) code: Connection,
    /// That of the notes, on a link of its own. `None` in a window with no notes.
    pub(crate) notes: Option<Connection>,
    /// Where the colors of long blocks are asked for. The thread that works them out ends once this is gone.
    asks_for_colors: Sender<ColorsOwed>,
    /// The moment that the view wants, while it passes.
    pub(crate) moment: Option<Task<()>>,
    /// The wait for the next key that the view wants, while it is timed.
    pub(crate) keys_wait: Option<(KeysWait, Task<()>)>,
    /// The next step of all the stars, while it is timed. `None` while they are still.
    pub(crate) stars: Option<Task<()>>,
    /// The time that the views are told, and the light, while an agent is at work.
    pub(crate) work: WorkShown,
    /// What the views wait for of their cores, each with its timer. It stays here while it is waited for, also once the
    /// view was told that it lasts.
    pub(crate) core_waits: Vec<TimedWait>,
    /// The text the system's input method holds as marked, as it last said. The view can have given up
    /// the composition of it since.
    pub(crate) marked_by_the_system: Option<String>,
    rows_told: Option<usize>,
    columns_told: Option<usize>,
    /// The left button, while it is held and went down on the text. `None` when it went down off the text, or
    /// was let go.
    held: Option<HeldButton>,
    /// Whether the last click was on the text beside the tree, which closed then. A double click is one click here.
    the_click_moved_the_text: bool,
    focus: FocusHandle,
    last_key: Option<KeyPress>,
    theme: Theme,
    /// The system's light or dark setting, which says which palette of the theme is painted in.
    appearance: WindowAppearance,
    /// What was painted last in each pane that was on the screen.
    painted: Vec<(Buffer, Painted)>,
    motion_of_the_code: PaneMotion,
    motion_of_the_notes: PaneMotion,
    /// Who is told of each paint, while typing is measured. `None` in ordinary use.
    pub(crate) tells_of_paints: Option<Sender<Paint>>,
    _follows_the_system: Subscription,
    _hears_of_the_activation: Subscription,
    /// The task that takes the colors of long blocks. It ends with the window too.
    _listens_for_colors: Task<()>,
}

impl DocumentWindow {
    /// The window over `view`, a view already settled, titled for `repository` and in the theme of
    /// the system's setting, which it follows as it changes. It takes the focus, so that keys
    /// reach it from the start.
    ///
    /// The view was settled on `link`, and it asks on that until `messages`, which is what the reading of
    /// the link tells, says that it has closed. The colors of long blocks are asked for and come on
    /// `coloring`.
    pub fn new(
        view: View,
        link: Arc<dyn CoreLink>,
        messages: Receiver<FromTheLink>,
        coloring: Coloring,
        repository: &str,
        window: &mut Window,
        cx: &mut Context<DocumentWindow>,
    ) -> DocumentWindow {
        window.set_window_title(&title_of(repository));
        let follows_the_system = cx.observe_window_appearance(window, |document, window, cx| {
            document.appearance_changed(window.appearance(), cx);
        });
        let hears_of_the_activation =
            cx.observe_window_activation(window, |document, window, cx| {
                if window.is_window_active() {
                    document.became_active(window, cx);
                }
                document.follow_the_stars(window, cx);
                document.show_the_work_anew(window, cx);
            });
        let focus = cx.focus_handle();
        window.focus(&focus, cx);
        let code = Connection::of(Buffer::Code, link, messages, window, cx);
        let (asks_for_colors, answers) = coloring;
        let listens_for_colors = DocumentWindow::listen_for_colors(answers, window, cx);
        let theme = flatwhite::theme();
        let mut buffers = Buffers::of(view);
        buffers.take(Input::Themes(themes_to_tell(&theme)));
        DocumentWindow {
            buffers,
            code,
            notes: None,
            asks_for_colors,
            moment: None,
            keys_wait: None,
            stars: None,
            work: WorkShown::nothing_yet(),
            core_waits: Vec::new(),
            marked_by_the_system: None,
            rows_told: None,
            columns_told: None,
            held: None,
            the_click_moved_the_text: false,
            focus,
            last_key: None,
            theme,
            appearance: window.appearance(),
            painted: Vec::new(),
            motion_of_the_code: PaneMotion::default(),
            motion_of_the_notes: PaneMotion::default(),
            tells_of_paints: None,
            _follows_the_system: follows_the_system,
            _hears_of_the_activation: hears_of_the_activation,
            _listens_for_colors: listens_for_colors,
        }
    }

    /// Takes in the person's notes, which are behind the code. Their `view` has not settled: it asks on `link`, which
    /// watches the notes, once it is shown for the first time.
    pub fn take_in_the_notes(
        &mut self,
        view: View,
        link: Arc<dyn CoreLink>,
        messages: Receiver<FromTheLink>,
        window: &Window,
        cx: &Context<DocumentWindow>,
    ) {
        self.buffers.take_in_the_notes(view);
        self.notes = Some(Connection::of(Buffer::Notes, link, messages, window, cx));
        self.tell_of_the_themes();
        // The next frame tells the size of the window, to this view too.
        self.rows_told = None;
        self.columns_told = None;
    }

    /// Shows the code and the notes side by side from the first frame on, where the window has room for both.
    pub fn open_with_both_panes(&mut self, cx: &mut Context<DocumentWindow>) {
        self.buffers.open_with_both();
        self.ask_what_the_views_ask();
        cx.notify();
    }

    /// The system's setting is now `appearance`: the window paints again in that palette of its theme.
    pub fn appearance_changed(
        &mut self,
        appearance: WindowAppearance,
        cx: &mut Context<DocumentWindow>,
    ) {
        self.appearance = appearance;
        cx.notify();
    }

    /// The window paints in `theme` from now on, in its light or its dark palette as the system's setting says.
    pub fn paint_in(&mut self, theme: Theme, cx: &mut Context<DocumentWindow>) {
        self.theme = theme;
        self.tell_of_the_themes();
        cx.notify();
    }

    /// Tells the views which themes there are to choose from, and which one is shown.
    fn tell_of_the_themes(&mut self) {
        let themes = themes_to_tell(&self.theme);
        self.buffers.take(Input::Themes(themes));
    }

    /// The window has become the active one: the core looks at the disk, as the person may have changed
    /// files in another program. No reply is waited for, as nothing was typed.
    pub fn became_active(&mut self, window: &mut Window, cx: &mut Context<DocumentWindow>) {
        self.give(Input::BecameActive, window, cx);
        self.ask_what_the_views_ask();
        self.follow_the_waits(window, cx);
    }

    /// The number of rows of text the view was last told the window has: 0 before the first frame.
    pub fn rows_asked(&self) -> usize {
        self.rows_told.unwrap_or(0)
    }

    /// The number of columns the view was last told the window has: 0 before the first frame.
    pub fn columns_asked(&self) -> usize {
        self.columns_told.unwrap_or(0)
    }

    /// What the window painted in its last frame in the pane that has the keys; `None` before the first.
    pub fn painted(&self) -> Option<&Painted> {
        self.painted_in(self.buffers.shown())
    }

    /// What the window painted in `pane` in its last frame; `None` where that was not on the screen.
    pub fn painted_in(&self, pane: Buffer) -> Option<&Painted> {
        let mut painted = self.painted.iter();
        painted.find_map(|(of, painted)| (*of == pane).then_some(painted))
    }

    /// The last press given to the view; `None` before the first.
    pub fn last_key(&self) -> Option<&KeyPress> {
        self.last_key.as_ref()
    }

    /// The focus the window's element holds.
    pub(crate) fn focus_handle(&self) -> &FocusHandle {
        &self.focus
    }

    /// The window has `rows` rows of text and `columns` columns, those of both panes. The views are told how many there are
    /// of each only when that is not what they were told last.
    pub(crate) fn tell_the_size(
        &mut self,
        rows: usize,
        columns: usize,
        window: &mut Window,
        cx: &mut Context<DocumentWindow>,
    ) {
        // The panes are painted at once, so there is no other frame to ask for.
        if self.columns_told != Some(columns) {
            self.give(Input::Width { columns }, window, cx);
            self.columns_told = Some(columns);
            self.motion_of_the_code.forget_the_cursor();
            self.motion_of_the_notes.forget_the_cursor();
        }
        if self.rows_told != Some(rows) {
            self.give(Input::Resize { rows }, window, cx);
            self.rows_told = Some(rows);
        }
    }

    /// The frame of `pane` as it is now, and the palette to paint it in. It can be a frame that is not
    /// painted yet.
    pub(crate) fn frame_now(&self, pane: Buffer) -> (Frame, Palette) {
        (
            self.buffers.frame_of(pane),
            self.theme_now().palette_for(self.appearance),
        )
    }

    /// The theme that both panes are painted in: the one that the person tries on in the list, or that of the window.
    fn theme_now(&self) -> Theme {
        let tried_on = self.view().theme_to_try_on().and_then(theme_named);
        tried_on.unwrap_or(self.theme)
    }

    /// How the window is shared out now.
    pub(crate) fn panes(&self) -> Panes {
        self.buffers.panes()
    }

    /// The view that has the keys: that of the code or that of the notes.
    pub(crate) fn view(&self) -> &View {
        self.buffers.view()
    }

    /// Keeps what the element painted in each pane, for [`DocumentWindow::painted`], and times what follows from it.
    pub(crate) fn has_painted(
        &mut self,
        painted: Vec<(Buffer, Painted)>,
        window: &Window,
        cx: &Context<DocumentWindow>,
    ) {
        self.painted = painted;
        if let (Some(told), Some(painted)) = (&self.tells_of_paints, self.painted()) {
            tell_of_the_paint(told, painted);
        }
        self.follow_the_stars(window, cx);
        self.follow_the_work(window, cx);
        self.follow_the_waits(window, cx);
    }

    /// Whether a star was in sight in the last frame, in any pane.
    pub(crate) fn has_painted_a_star(&self) -> bool {
        let mut painted = self.painted.iter().map(|(_, painted)| painted);
        painted.any(|painted| {
            painted.star_in_the_margin.is_some() || painted.frame.has_a_star_in_sight()
        })
    }

    /// Whether the last frame had the clock of an agent at work, in any pane.
    pub(crate) fn has_painted_work(&self) -> bool {
        let mut painted = self.painted.iter().map(|(_, painted)| painted);
        painted.any(|painted| !painted.at_work.is_empty() || painted.frame.is_at_work)
    }

    /// Whether the light went over a header in the last frame, in any pane.
    pub(crate) fn has_painted_a_light(&self) -> bool {
        let mut painted = self.painted.iter().map(|(_, painted)| painted);
        painted.any(|painted| painted.light.is_some())
    }

    /// What moves in `pane`, as it was painted last.
    pub(crate) fn motion(&self, pane: Buffer) -> &PaneMotion {
        match pane {
            Buffer::Code => &self.motion_of_the_code,
            Buffer::Notes => &self.motion_of_the_notes,
        }
    }

    pub(crate) fn motion_mut(&mut self, pane: Buffer) -> &mut PaneMotion {
        match pane {
            Buffer::Code => &mut self.motion_of_the_code,
            Buffer::Notes => &mut self.motion_of_the_notes,
        }
    }

    /// A key was pressed, or is held down and repeats: the view takes it, and the window paints
    /// again.
    pub(crate) fn key_pressed(
        &mut self,
        keystroke: &Keystroke,
        window: &mut Window,
        cx: &mut Context<DocumentWindow>,
    ) {
        let press = press_of(keystroke, window.capslock());
        self.last_key = Some(press.clone());
        self.take(Input::Key(press), window, cx);
    }

    /// The wheel turned by `delta` over `pane`, with the keys or not. Its view moves by the whole rows turned, and the
    /// part of a row
    /// left over waits for the next turn. The pointer is `from_the_left` edge of the pane, over the tree or not.
    pub(crate) fn wheel_turned(
        &mut self,
        pane: Buffer,
        delta: ScrollDelta,
        from_the_left: Pixels,
        window: &mut Window,
        cx: &mut Context<DocumentWindow>,
    ) {
        let rows = self.motion_mut(pane).rows_turned(delta);
        if rows == 0 {
            return;
        }
        let input = match self.is_over_the_tree(pane, from_the_left) {
            true => Input::WheelBeside { rows },
            false => Input::Wheel { rows },
        };
        if pane == self.buffers.shown() {
            return self.take(input, window, cx);
        }
        self.give_to(pane, input, window, cx);
        self.ask_what_the_views_ask();
        cx.notify();
    }

    fn is_over_the_tree(&self, pane: Buffer, from_the_left: Pixels) -> bool {
        let side = self
            .painted_in(pane)
            .and_then(|painted| painted.side.as_ref());
        side.is_some_and(|side| from_the_left < side.width)
    }

    /// The left button went down in `pane` with `event`, `on` a row of the tree, the text or neither. That gives the pane
    /// the keys. On the text it is a click,
    /// and a drag may follow, but not where the tree was beside it: that closes then, and other text comes under the
    /// hand. So the second press of a double click there is told to nobody: the hand was still for it, and not the text.
    pub(crate) fn button_pressed(
        &mut self,
        pane: Buffer,
        event: &MouseDownEvent,
        on: PressedOn,
        window: &mut Window,
        cx: &mut Context<DocumentWindow>,
    ) {
        self.held = None;
        let is_a_new_click = event.click_count <= 1;
        if !is_a_new_click && self.the_click_moved_the_text {
            return;
        }
        let is_on_the_text = matches!(on, PressedOn::TheText(_));
        self.the_click_moved_the_text =
            is_on_the_text && self.buffers.frame_of(pane).side.is_some();
        self.go_by_a_click(pane, window, cx);
        match on {
            PressedOn::TheText(pointer) => {
                self.held = (!self.the_click_moved_the_text).then_some(HeldButton {
                    pane,
                    told: pointer,
                    still_at: Some(event.position),
                });
                self.take(Input::Click(pointer), window, cx);
            }
            PressedOn::TheTree { row } => self.take(Input::ClickBeside { row }, window, cx),
            PressedOn::NoRow => {}
        }
    }

    /// Gives `pane` the keys, wherever in it the click was.
    fn go_by_a_click(
        &mut self,
        pane: Buffer,
        window: &mut Window,
        cx: &mut Context<DocumentWindow>,
    ) {
        if pane == self.buffers.shown() {
            return;
        }
        let panes_before = self.buffers.panes();
        self.buffers.go_by_a_click(pane);
        self.do_what_the_views_ask(panes_before, window, cx);
        self.ask_what_the_views_ask();
        cx.notify();
    }

    /// The pointer moved to `position` with the left button held, and `pointer` is the nearest place in the text.
    /// It is a drag when the button went down on the text and the pointer has once been more than [`A_SHAKE`]
    /// from where it went down, and is over another character than before: the shake of a hand after a click selects
    /// nothing.
    pub(crate) fn pointer_dragged(
        &mut self,
        pane: Buffer,
        position: Point<Pixels>,
        pointer: Pointer,
        window: &mut Window,
        cx: &mut Context<DocumentWindow>,
    ) {
        let is_of_the_pane = |held: &HeldButton| held.pane == pane && self.buffers.shown() == pane;
        let Some(held) = self.held.filter(is_of_the_pane) else {
            return;
        };
        let held = held.moved_to(position);
        self.held = Some(held);
        if held.drags_to(pointer) {
            self.held = Some(HeldButton {
                told: pointer,
                ..held
            });
            self.take(Input::Drag(pointer), window, cx);
        }
    }

    /// The button was let go: what moves now is no drag.
    pub(crate) fn button_let_go(&mut self) {
        self.held = None;
    }

    /// Takes what a person did: the view takes `input`, what it then asks goes to the core, and the reply is
    /// waited for a little, so that the next frame shows what was typed.
    pub(crate) fn take(
        &mut self,
        input: Input,
        window: &mut Window,
        cx: &mut Context<DocumentWindow>,
    ) {
        self.give(input, window, cx);
        if self.ask_what_the_views_ask() == Asked::Something {
            self.wait_for_the_echo(window, cx);
        }
        cx.notify();
    }

    /// Gives the view `input`, and then does all that the view asks of the window. It asks the core for
    /// nothing. Every input goes this way.
    pub(crate) fn give(
        &mut self,
        input: Input,
        window: &mut Window,
        cx: &mut Context<DocumentWindow>,
    ) {
        let panes_before = self.buffers.panes();
        self.buffers.take(input);
        self.do_what_the_views_ask(panes_before, window, cx);
    }

    /// The same with what is for the view of `buffer` alone, with the keys or not: what its link tells, and the wheel.
    pub(crate) fn give_to(
        &mut self,
        buffer: Buffer,
        input: Input,
        window: &mut Window,
        cx: &mut Context<DocumentWindow>,
    ) {
        let panes_before = self.buffers.panes();
        self.buffers.take_for(buffer, input);
        self.do_what_the_views_ask(panes_before, window, cx);
    }

    fn do_what_the_views_ask(
        &mut self,
        panes_before: Panes,
        window: &mut Window,
        cx: &mut Context<DocumentWindow>,
    ) {
        while let Some((asked_by, effect)) = self.buffers.next_effect() {
            self.carry_out(asked_by, effect, window, cx);
        }
        if self.buffers.panes() != panes_before {
            self.put_the_text_in_place();
        }
        self.begin_a_moment(window, cx);
        self.follow_the_keys(window, cx);
    }

    /// The window shows another buffer, or one more or one less: the text of each is painted in its place, and nothing of
    /// before slides or is dragged on.
    fn put_the_text_in_place(&mut self) {
        self.motion_of_the_code = PaneMotion::default();
        self.motion_of_the_notes = PaneMotion::default();
        self.held = None;
    }

    /// Does one thing the view asks of the window. Closing it ends the program, as closing it by hand
    /// does: it is the last window. A paste waits for what the clipboard holds, so that is always answered,
    /// also when it is no text.
    fn carry_out(
        &mut self,
        asked_by: Buffer,
        effect: Effect,
        window: &mut Window,
        cx: &mut Context<DocumentWindow>,
    ) {
        match effect {
            Effect::ToClipboard(text) => cx.write_to_clipboard(ClipboardItem::new_string(text)),
            Effect::ReadClipboard => {
                let text = cx.read_from_clipboard().and_then(|item| item.text());
                self.buffers.take_for(asked_by, Input::Clipboard(text));
            }
            Effect::PaintIn(name) => {
                if let Some(theme) = theme_named(&name) {
                    self.paint_in(theme, cx);
                    let notice = Input::Notice(now_in_text(&theme));
                    self.buffers.take_for(asked_by, notice);
                }
            }
            Effect::CloseWindow => window.remove_window(),
            // With no thread to take it, the block keeps the colors it has.
            Effect::ColorBlock(owed) => {
                let _ = self.asks_for_colors.try_send(owed);
            }
        }
    }
}

impl Render for DocumentWindow {
    fn render(
        &mut self,
        _window: &mut Window,
        cx: &mut Context<DocumentWindow>,
    ) -> impl IntoElement {
        FrameElement::new(cx.entity())
    }
}

impl Drop for DocumentWindow {
    /// The threads that read and write the link hold it too, and end once it is closed. The one that colors
    /// ends as its channels go with the window.
    fn drop(&mut self) {
        let connections = std::iter::once(&self.code).chain(&self.notes);
        for link in connections.filter_map(|connection| connection.link.as_ref()) {
            link.close();
        }
    }
}

/// What the status row says once a key changed the theme: its name first, as a narrow pane shows no more, and how to open
/// with it the next time.
fn now_in_text(theme: &Theme) -> String {
    let name = theme.name;
    format!("{name}: to open with it, put theme = \"{name}\" in {WINDOW_FILE}")
}

/// The view's press for a key as GPUI reports it. The `g` key with Shift is named `g` and types
/// `G`. With caps lock on the same key types `G` with no Shift.
pub(crate) fn press_of(keystroke: &Keystroke, capslock: Capslock) -> KeyPress {
    let held = keystroke.modifiers;
    KeyPress {
        name: keystroke.key.clone(),
        modifiers: Modifiers {
            control: held.control,
            option: held.alt,
            shift: held.shift,
            command: held.platform,
        },
        typed: character_typed(keystroke, capslock),
    }
}

/// The character the press puts in a text, if any. GPUI gives `enter` and `tab` a line end and a
/// tab, and `ctrl-space` a space: none of those is typed. The space bar types a plain space with Option
/// too. GPUI leaves caps lock out, so a letter is raised here while that is on, unless Shift is held: that
/// one comes as a capital. What a key types with Option is left as it is: no key types the capital of `µ`.
fn character_typed(keystroke: &Keystroke, capslock: Capslock) -> Option<char> {
    let first = text_typed(keystroke)?.chars().next()?;
    let held = keystroke.modifiers;
    match keystroke.key.as_str() {
        "space" => Some(' '),
        _ if capslock.on && !held.shift && !held.alt => Some(raised(first)),
        _ => Some(first),
    }
}

/// All that the press puts in a text, as GPUI reports it. A key of some layouts types two characters or
/// more at once: `லா` on a Tamil one.
pub(crate) fn text_typed(keystroke: &Keystroke) -> Option<&str> {
    let types_nothing = keystroke.modifiers.control || keystroke.modifiers.platform;
    let text = keystroke.key_char.as_deref()?;
    (!types_nothing && !text.contains(char::is_control)).then_some(text)
}

/// The capital of `letter` where that is one character, and else `letter`: `É` for `é`, and `ß` for `ß`.
fn raised(letter: char) -> char {
    let mut capital = letter.to_uppercase();
    match (capital.next(), capital.next()) {
        (Some(capital), None) => capital,
        _ => letter,
    }
}

/// How far a hand can shake after a click before it drags: less than half a column, which is 7.8 pixels wide.
const A_SHAKE: Pixels = px(3.);

/// What the left button went down on.
#[derive(Clone, Copy, Debug)]
pub(crate) enum PressedOn {
    TheText(Pointer),
    /// This row beside the text, counted from the top of the window. The tree may have none there.
    TheTree {
        row: usize,
    },
    /// A list, the status row, or a window that shows no text.
    NoRow,
}

/// The left button, held since it went down on the text.
#[derive(Clone, Copy, Debug)]
struct HeldButton {
    /// The pane whose text the button went down on. In the other one nothing is dragged.
    pane: Buffer,
    /// Where in the text the view was last told that the pointer is.
    told: Pointer,
    /// The point of the screen where the button went down, until the pointer has left it. The text can slide on
    /// under a hand that is still, so the place in the text does not say whether the hand has moved.
    still_at: Option<Point<Pixels>>,
}

impl HeldButton {
    /// The button once the pointer has moved to `position`.
    fn moved_to(self, position: Point<Pixels>) -> HeldButton {
        let is_a_shake =
            |down_at: &Point<Pixels>| (position - *down_at).magnitude() <= A_SHAKE.into();
        HeldButton {
            still_at: self.still_at.filter(is_a_shake),
            ..self
        }
    }

    /// Whether the pointer, which is now on `pointer`, drags there.
    fn drags_to(&self, pointer: Pointer) -> bool {
        self.still_at.is_none() && self.told != pointer
    }
}
