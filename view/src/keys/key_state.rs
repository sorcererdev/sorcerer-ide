//! The state of the keys: the mapping, and all that the keys pressed so far have left.

use crate::context::Context;
use crate::keys::lookup::{KeysSoFar, active_layers};
use crate::keys::mapping::Mapping;
use crate::keys::settings_in_force::{InForce, settings_in_force};
use crate::prompt::Prompt;
use crate::waiting::Waiting;

/// The mapping and all that the keys pressed so far have left. `waiting` and `prompt` are always
/// in step with the contexts of the same names.
///
/// After `wait_for` a waiting copy operator, the context `waiting` is `operator`; after
/// `set_prompt(None)` the context `prompt` is `closed`.
pub struct KeyState {
    mapping: Mapping,
    context: Context,
    waiting: Waiting,
    /// The sequence that has begun and waits for more keys, if any.
    keys_so_far: Option<KeysSoFar>,
    /// The line being typed, while the prompt is open.
    prompt: Option<Prompt>,
}

impl KeyState {
    /// The state of a view that has had no key yet: nothing waits, no prompt is open.
    pub fn at_the_start(mapping: Mapping) -> KeyState {
        KeyState {
            context: Context::at_the_start(&mapping),
            mapping,
            waiting: Waiting::default(),
            keys_so_far: None,
            prompt: None,
        }
    }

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

    /// The sequence that has begun and waits for more keys, if any.
    pub fn keys_so_far(&self) -> Option<&KeysSoFar> {
        self.keys_so_far.as_ref()
    }

    /// The settings that the active layers give, in the context as it is now.
    pub fn settings_in_force(&self) -> InForce {
        settings_in_force(&active_layers(&self.mapping, &self.context))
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

    /// Sets the mapping's context `name` to `value`. Where it cannot be set, the context stays as
    /// it was.
    pub fn set_context(&mut self, name: &str, value: &str) {
        if let Some(context) = self.context.with(name, value) {
            self.context = context;
        }
    }

    /// Keeps `keys` as the sequence that has begun, or forgets it with `None`.
    pub fn keep_the_keys(&mut self, keys: Option<KeysSoFar>) {
        self.keys_so_far = keys;
    }
}
