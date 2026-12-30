//! What an operator does to the text: at once to what is selected, or to what a motion or an object
//! takes once it has waited for one.

use crate::actions::action::{Object, OperatorName, Target};
use crate::actions::edits::{Landing, PlannedEdits};
use crate::actions::operators::{Taken, TakenFromAll, copied, edits_of};
use crate::actions::row::Ran;
use crate::actions::shifting::{Shift, landing_on_the_first_line};
use crate::selections::selection::Covered;
use crate::selections::targets::Steps;
use crate::view::View;

/// Said by a shift of more levels than one request can have.
const LINES_TOO_LONG: &str = "the lines would be too long";

impl View {
    /// Has `operator` act on the selections, or wait for a motion when all are empty.
    pub(crate) fn operate(&mut self, operator: OperatorName) -> Ran {
        if self.selections.are_all_empty() {
            Ran::WaitsForAMotion(operator)
        } else {
            self.act_on_the_selections(operator)
        }
    }

    /// Has `operator` act on what the selections cover. A copy leaves them as they are, and a shift on the text
    /// they were on.
    pub(crate) fn act_on_the_selections(&mut self, operator: OperatorName) -> Ran {
        let (covers, text) = (self.settings_in_force().selection, self.text());
        let taken: Vec<Taken> = self
            .selections()
            .iter()
            .map(|selection| Taken::selected(selection, covers, &text))
            .collect();
        if let OperatorName::Shift(way) = operator {
            let levels = self.keys.waiting().count().unwrap_or(1);
            let landings = self.selections().iter().map(Landing::on_the_text_of);
            let landings = landings.collect();
            return self.shift(Shift { way, levels }, &taken, landings);
        }
        self.act(operator, &taken)
    }

    /// Has the `operator` that waited act on what lies between each head and `target`, or gives `None`
    /// when no head has such a target. With none to the left or to the right, as on an empty line, the
    /// heads no longer want a column they had before.
    pub(crate) fn operate_up_to(&mut self, operator: OperatorName, target: &Target) -> Option<Ran> {
        let ground = self
            .document
            .ground_for(target, self.keys.waiting().count(), Steps::Lines);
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
        if let OperatorName::Shift(way) = operator {
            let text = self.text();
            let on_the_first_line =
                |taken: &Taken| landing_on_the_first_line(&taken.covered, &text);
            let landings = taken.taken.iter().map(on_the_first_line).collect();
            return self.shift(Shift { way, levels: 1 }, &taken.taken, landings);
        }
        let ran = self.act(operator, &taken.taken);
        if operator == OperatorName::Copy {
            self.selections = taken.selections;
        }
        ran
    }

    /// Copies what is `taken`, and has the edits made that `operator` makes of it. Nothing waits then.
    fn act(&mut self, operator: OperatorName, taken: &[Taken]) -> Ran {
        if self.lets_go_of_edits() && operator != OperatorName::Copy {
            return self.let_go_of_an_edit();
        }
        let covered: Vec<Covered> = taken.iter().map(|taken| taken.covered).collect();
        self.copy(&covered);
        self.drop_what_waits();
        if operator == OperatorName::Copy {
            return Ran::GoesOn;
        }
        let planned = edits_of(operator, taken, &self.text(), self.blocks());
        self.have_made_or_land(planned)
    }

    /// Has the lines of what is `taken` moved as `shift` says, which leaves the heads at `landings`. Nothing is
    /// copied, and nothing waits then.
    fn shift(&mut self, shift: Shift, taken: &[Taken], landings: Vec<Landing>) -> Ran {
        if self.lets_go_of_edits() {
            return self.let_go_of_an_edit();
        }
        self.drop_what_waits();
        let covered: Vec<Covered> = taken.iter().map(|taken| taken.covered).collect();
        let (text, blocks) = (self.text(), self.blocks());
        let shifted = shift.of_the_lines_of(&covered, &text, blocks);
        let planned = PlannedEdits::of(shifted, landings, &text, blocks);
        if planned.are_too_long() {
            self.give_notice(LINES_TOO_LONG.to_string());
            return Ran::GivesUp;
        }
        self.have_made_or_land(planned)
    }

    /// Has the edits `planned` made. Where there are none the heads go where those would have left them.
    fn have_made_or_land(&mut self, planned: PlannedEdits) -> Ran {
        if planned.edits.is_empty() {
            self.land(&planned.landings);
            return Ran::GoesOnFromALanding;
        }
        self.have_made(planned)
    }

    /// Copies the text that is `covered`. Where there is none the clipboard stays as it was.
    fn copy(&mut self, covered: &[Covered]) {
        if let Some(copied) = copied(covered, &self.text()) {
            self.put_on_the_clipboard(copied);
        }
    }
}
