//! What an operator does to the text: at once to what is selected, or to what a motion or an object
//! takes once it has waited for one.

use crate::actions::action::{Object, OperatorName, Target};
use crate::actions::operators::{Taken, TakenFromAll, copied, effect_of_copying};
use crate::selections::selection::Covered;
use crate::view::View;

impl View {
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
}
