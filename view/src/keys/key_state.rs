//! The state of the keys: the mapping, and all that the keys pressed so far have left.

use crate::actions::action::Action;
use crate::buffers::Buffer;
use crate::context::{Context, TextAtTheCursor};
use crate::history_panel::HistoryPanel;
use crate::keys::built_in::{HISTORY_PANEL, NO_PANEL, REVIEW_PANEL, TREE_PANEL};
use crate::keys::lookup::{KeysWait, PendingKeys, Press, default_action, layers_that_hold};
use crate::keys::mapping::{Mapping, Typed};
use crate::keys::settings_in_force::{InForce, settings_in_force};
use crate::prompt::Prompt;
use crate::question::Question;
use crate::review_panel::ReviewPanel;
use crate::waiting::Waiting;

/// The mapping and all that the keys pressed so far have left. `waiting` and `prompt` are always
/// in step with the contexts of the same names.
///
/// After `wait_for` a waiting copy operator, the context `waiting` is `copy`; after
/// `set_prompt(None)` the contexts `prompt` and `list` are `closed`.
pub struct KeyState {
    mapping: Mapping,
    context: Context,
    waiting: Waiting,
    /// The sequence that has begun and waits for more keys, if any.
    pending_keys: Option<PendingKeys>,
    /// The last wait for a next key that a key began.
    last_wait: KeysWait,
    /// The line being typed, while the prompt is open.
    prompt: Option<Prompt>,
    /// The question that waits for an answer. The prompt and it are never open together.
    question: Option<Question>,
    /// The panel that is open, over the document or beside it. A question may be open with the first.
    panel: Option<OpenPanel>,
}

/// A panel that is open. It has all the keys.
pub(crate) enum OpenPanel {
    /// What agents changed, over the document.
    Review(Box<ReviewPanel>),
    /// The tree of the files, beside the document. What is in it is the view's, which keeps it while the tree is closed.
    Tree,
    /// The versions of a definition, over the document.
    History(Box<HistoryPanel>),
}

impl OpenPanel {
    /// The value that the context `panel` has while it is open.
    pub(crate) fn name(&self) -> &'static str {
        match self {
            OpenPanel::Review(_) => REVIEW_PANEL,
            OpenPanel::Tree => TREE_PANEL,
            OpenPanel::History(_) => HISTORY_PANEL,
        }
    }
}

impl KeyState {
    /// The state of a view that has had no key yet: nothing waits, no prompt is open.
    pub fn at_the_start(mapping: Mapping) -> KeyState {
        KeyState {
            context: Context::at_the_start(&mapping),
            mapping,
            waiting: Waiting::default(),
            pending_keys: None,
            last_wait: KeysWait::default(),
            prompt: None,
            question: None,
            panel: None,
        }
    }

    /// The same state in the view of `buffer`, which the contexts say from then on.
    pub fn in_the_buffer(self, buffer: Buffer) -> KeyState {
        KeyState {
            context: self.context.with_the_buffer(buffer),
            ..self
        }
    }

    /// The mapping the keys are looked up in. It is the same one from the start.
    pub fn mapping(&self) -> &Mapping {
        &self.mapping
    }

    /// The value of every context.
    pub fn context(&self) -> &Context {
        &self.context
    }

    /// What waits for a later action.
    pub fn waiting(&self) -> &Waiting {
        &self.waiting
    }

    /// The prompt, while it is open.
    pub fn prompt(&self) -> Option<&Prompt> {
        self.prompt.as_ref()
    }

    /// The question, while it is open.
    pub fn question(&self) -> Option<&Question> {
        self.question.as_ref()
    }

    /// The panel that is open, whichever it is.
    pub(crate) fn panel(&self) -> Option<&OpenPanel> {
        self.panel.as_ref()
    }

    /// The panel of what agents changed, while it is open.
    pub(crate) fn review_panel(&self) -> Option<&ReviewPanel> {
        match &self.panel {
            Some(OpenPanel::Review(panel)) => Some(panel),
            Some(OpenPanel::Tree | OpenPanel::History(_)) | None => None,
        }
    }

    /// The same, for what a key does in it. Whether it is open stays as it is.
    pub(crate) fn review_panel_mut(&mut self) -> Option<&mut ReviewPanel> {
        match &mut self.panel {
            Some(OpenPanel::Review(panel)) => Some(panel),
            Some(OpenPanel::Tree | OpenPanel::History(_)) | None => None,
        }
    }

    /// The panel of the versions of a definition, while it is open.
    pub(crate) fn history_panel(&self) -> Option<&HistoryPanel> {
        match &self.panel {
            Some(OpenPanel::History(panel)) => Some(panel),
            Some(OpenPanel::Tree | OpenPanel::Review(_)) | None => None,
        }
    }

    /// The same, for what a key does in it and for what the core says to it.
    pub(crate) fn history_panel_mut(&mut self) -> Option<&mut HistoryPanel> {
        match &mut self.panel {
            Some(OpenPanel::History(panel)) => Some(panel),
            Some(OpenPanel::Tree | OpenPanel::Review(_)) | None => None,
        }
    }

    /// The sequence that has begun and waits for more keys, if any.
    pub fn pending_keys(&self) -> Option<&PendingKeys> {
        self.pending_keys.as_ref()
    }

    /// The settings that the layers give, in the context as it is now. A panel changes none of them.
    pub fn settings_in_force(&self) -> InForce {
        settings_in_force(&layers_that_hold(&self.mapping, &self.context))
    }

    /// The action for a `sequence` that no layer binds, as [`default_action`] says. A typed character is
    /// `insert_text` only where it has somewhere to go: into the line of the prompt while it is open,
    /// or into the text where the setting `typed` says so. Elsewhere it is `cancel`, as `escape` is.
    pub fn action_for_unbound(&self, sequence: &[Press]) -> Action {
        if self.accepts_text() {
            default_action(sequence)
        } else {
            Action::Cancel
        }
    }

    /// Whether a character that is typed goes somewhere: into the prompt's line, or into the text.
    pub fn accepts_text(&self) -> bool {
        let types_into_the_text = self.settings_in_force().typed == Typed::IntoTheText;
        let is_kept_from_it = self.question.is_some() || self.panel.is_some();
        !is_kept_from_it && (self.prompt.is_some() || types_into_the_text)
    }

    /// Makes `waiting` what waits, and has the contexts say so.
    pub fn wait_for(&mut self, waiting: Waiting) {
        self.context = self.context.with_what_waits(&waiting);
        self.waiting = waiting;
    }

    /// Opens the prompt, changes its line, or closes it, and has the context say so.
    pub fn set_prompt(&mut self, prompt: Option<Prompt>) {
        self.context = self.context.with_the_prompt(prompt.as_ref());
        self.prompt = prompt;
    }

    /// Closes the prompt and gives it, for a changed one to take its place. One with a list may have many
    /// thousand files, which are then not copied for each key.
    pub fn take_prompt(&mut self) -> Option<Prompt> {
        let prompt = self.prompt.take();
        self.set_prompt(None);
        prompt
    }

    /// Opens `question`, or closes the one that is open, and has the context say so. No prompt is open then. The view
    /// opens one with `open_the_question` only, which lets go of the keys in line.
    pub fn set_question(&mut self, question: Option<Question>) {
        if self.question != question {
            self.context = self.context.with_the_question(question.as_ref());
            self.question = question;
        }
    }

    /// Opens `panel`, puts it in the place of the one that is open, or closes that, and has the context say so. The
    /// prompt is closed then. The view closes one with `close_the_panel`, which gives the text its columns back.
    pub(crate) fn set_panel(&mut self, panel: Option<OpenPanel>) {
        let value = panel.as_ref().map_or(NO_PANEL, OpenPanel::name);
        self.context = self.context.with_the_panel(value);
        self.panel = panel;
    }

    /// Has the context say what can be done with the text that the cursor is in.
    pub(crate) fn set_what_the_cursor_is_in(&mut self, text: TextAtTheCursor) {
        self.context = self.context.with_the_text(text);
    }

    /// Sets the mapping's context `name` to `value`. Where it cannot be set, the context stays as
    /// it was. That is so for the editor's own, `waiting`, `count`, `register`, `prompt`, `list` and `panel`: only
    /// what they tell of changes them, and no mapping may declare one.
    pub fn set_context(&mut self, name: &str, value: &str) {
        if let Some(context) = self.context.with(name, value) {
            self.context = context;
        }
    }

    /// Keeps `keys` as the sequence that has begun, or forgets it with `None`.
    pub fn keep_the_keys(&mut self, keys: Option<PendingKeys>) {
        self.pending_keys = keys;
    }

    /// Keeps `keys`, which a key has just left waiting for the next one, and begins their wait.
    pub fn wait_for_the_next_key(&mut self, keys: PendingKeys) {
        self.last_wait = self.last_wait.next();
        self.keep_the_keys(Some(keys));
    }

    /// The wait whose end is to show the menu, or `None` where no menu is to come: nothing has begun, the
    /// keys have waited already, or they are text. With `j k` bound where a person types, `j` is text for as
    /// long as they like.
    pub fn wait_wanted(&self) -> Option<KeysWait> {
        let keys = self.pending_keys()?;
        let are_text = self.accepts_text() && keys.typed().is_some();
        (!keys.have_waited() && !are_text).then_some(self.last_wait)
    }

    /// `wait` is over. One that is not wanted now was for earlier keys, and changes nothing.
    pub fn end_the_wait(&mut self, wait: KeysWait) {
        if self.wait_wanted() == Some(wait) {
            self.pending_keys = self.pending_keys.take().map(PendingKeys::once_waited);
        }
    }

    /// The sequence that has begun, which is forgotten: the next key starts a new one.
    pub fn take_the_pending_keys(&mut self) -> Option<PendingKeys> {
        self.pending_keys.take()
    }
}
