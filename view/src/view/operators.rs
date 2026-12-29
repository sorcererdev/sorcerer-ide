//! What an operator does to the text: at once to what is selected, or to what a motion or an object
//! takes once it has waited for one.

use crate::actions::action::{Object, OperatorName, Target};
use crate::actions::operators::{Taken, TakenFromAll, copied, edits_of, effect_of_copying};
use crate::actions::row::Ran;
use crate::register::RegisterName;
use crate::selections::selection::Covered;
use crate::view::View;

impl View {
    /// Has `operator` act on the selections, or wait for a motion when all are empty.
    pub(crate) fn operate(&mut self, operator: OperatorName) -> Ran {
        if self.selections.are_all_empty() {
            Ran::WaitsForAMotion(operator)
        } else {
            self.act_on_the_selections(operator)
        }
    }

    /// Has `operator` act on what the selections cover. A copy leaves them as they are.
    pub(crate) fn act_on_the_selections(&mut self, operator: OperatorName) -> Ran {
        let (covers, text) = (self.settings_in_force().selection, self.text());
        let taken: Vec<Taken> = self
            .selections()
            .iter()
            .map(|selection| Taken::selected(selection, covers, &text))
            .collect();
        self.act(operator, &taken)
    }

    /// Has the `operator` that waited act on what lies between each head and `target`, or gives `None`
    /// when no head has such a target. With none to the left or to the right, as on an empty line, the
    /// heads no longer want a column they had before.
    pub(crate) fn operate_up_to(&mut self, operator: OperatorName, target: &Target) -> Option<Ran> {
        let ground = self
            .document
            .ground_for(target, self.keys.waiting().count());
        let taken = TakenFromAll::by(&self.selections, &ground.text, |selection| {
            Taken::up_to(target, selection, &ground)
        });
        if taken.is_none() && matches!(target, Target::Left | Target::Right) {
            self.selections = self.selections.wanting_the_columns_they_are_at();
        }
        taken.map(|taken| self.act_on_what_is_taken(operator, taken))
    }

    /// Has the `operator` that waited act on the `object` at each head, or gives `None` when no head has
    /// one.
    pub(crate) fn operate_over(&mut self, operator: OperatorName, object: &Object) -> Option<Ran> {
        let (count, text) = (self.keys.waiting().count(), self.text());
        let taken = TakenFromAll::by(&self.selections, &text, |selection| {
            Taken::over(object, selection, count, &text)
        });
        taken.map(|taken| self.act_on_what_is_taken(operator, taken))
    }

    /// Has `operator` act on what is `taken`. A copy leaves each selection empty where the cursor then
    /// is. For the others the core's answer says where that is.
    fn act_on_what_is_taken(&mut self, operator: OperatorName, taken: TakenFromAll) -> Ran {
        let ran = self.act(operator, &taken.taken);
        if operator == OperatorName::Copy {
            self.selections = taken.selections;
        }
        ran
    }

    /// Fills the register, and has the edits made that `operator` makes of `taken`. Nothing waits then.
    fn act(&mut self, operator: OperatorName, taken: &[Taken]) -> Ran {
        if self.lets_go_of_edits() && operator != OperatorName::Copy {
            return self.let_go_of_an_edit();
        }
        let covered: Vec<Covered> = taken.iter().map(|taken| taken.covered).collect();
        self.fill_the_register(&covered, self.waiting().register());
        self.drop_what_waits();
        if operator == OperatorName::Copy {
            return Ran::GoesOn;
        }
        let planned = edits_of(operator, taken, &self.text(), self.blocks());
        if planned.edits.is_empty() {
            self.land(&planned.landings);
            return Ran::GoesOnFromALanding;
        }
        self.have_made(planned)
    }

    /// Puts the text that is `covered` in the register, and on the clipboard when the register `name`
    /// is that one. Where there is no text the register stays as it was.
    fn fill_the_register(&mut self, covered: &[Covered], name: Option<RegisterName>) {
        if let Some(copied) = copied(covered, &self.text()) {
            self.effects.extend(effect_of_copying(name, &copied));
            self.register = Some(copied);
        }
    }
}
