//! What the view waits for, for the window to time, and what is shown once that has lasted long.

use crate::core_wait::{CoreWait, Waited};
use crate::opening::Opening;
use crate::view::View;

impl View {
    /// What the core has yet to say that a person waits for. The window gives each back as [`Input::CoreWaitedFor`] once it
    /// has lasted 250 ms, and then a star is shown for it. While the core is gone there is none: the status row says that.
    ///
    /// A word of the cursor is not among them, as nobody waits for that.
    ///
    /// [`Input::CoreWaitedFor`]: crate::input::Input::CoreWaitedFor
    pub fn core_waits(&self) -> Vec<CoreWait> {
        if self.core_is_gone() {
            return Vec::new();
        }
        let waits = [
            self.wait_for_the_answer(),
            self.wait_for_the_versions(),
            self.wait_for_the_repository(),
        ];
        waits.into_iter().flatten().collect()
    }

    fn wait_for_the_answer(&self) -> Option<CoreWait> {
        let is_awaited = if self.has_opened() {
            self.exchange.awaits_an_answer() && !self.the_panel_waits_for_it()
        } else {
            matches!(self.opening, Opening::Awaiting(_))
        };
        is_awaited.then(|| self.waits.for_the_answer())
    }

    /// Whether the answer is one for the panel of the versions, which says itself that it waits. Once that is closed nobody
    /// reads the answer, but the next request goes out behind it: a letter that is typed then waits for it too.
    fn the_panel_waits_for_it(&self) -> bool {
        self.exchange.awaits_versions() && self.wait_for_the_versions().is_some()
    }

    fn wait_for_the_versions(&self) -> Option<CoreWait> {
        let question = self.keys.history_panel()?.question_awaited()?;
        Some(CoreWait::Versions {
            opening: self.openings_of_the_history,
            question,
        })
    }

    fn wait_for_the_repository(&self) -> Option<CoreWait> {
        let finding = self.finding()?;
        finding
            .waits_for_the_repository()
            .then(|| self.waits.for_the_repository())
    }

    /// `wait` has lasted long. One that is over by now changes nothing.
    pub(super) fn take_a_long_wait(&mut self, wait: CoreWait) {
        let now = self.core_waits();
        if !now.contains(&wait) {
            return;
        }
        self.waits.has_lasted_long(wait, &now);
        if matches!(wait, CoreWait::Versions { .. })
            && let Some(panel) = self.keys.history_panel_mut()
        {
            panel.say_that_it_waits();
        }
    }

    /// Whether the answer that is awaited takes long, which the star beside the status row says.
    pub(super) fn waits_long_for_an_answer(&self) -> bool {
        let wait = self.wait_for_the_answer();
        wait.is_some_and(|wait| self.waits.waited(wait) == Waited::Long)
    }

    /// How long the open list has waited for the core to have read the repository.
    pub(super) fn waited_for_the_repository(&self) -> Waited {
        self.waits.waited(self.waits.for_the_repository())
    }
}
