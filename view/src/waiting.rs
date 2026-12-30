//! What waits for a later action: a count, the name of a register and an operator.

use crate::actions::action::{Action, OperatorName};

/// What has been typed first and is used by a later action. Nothing at the start.
///
/// After `2`, an operator and `3`, the operator waits for a motion, and the count is 6.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Waiting {
    count: Count,
    register: Register,
    operator: Option<WaitingOperator>,
}

/// Whether a register was named for the next copy or paste. Which one is not kept, as each name is the clipboard's.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Register {
    #[default]
    NotNamed,
    Named,
}

/// An operator that waits for a motion or an object, and the steps of its row that wait with it.
///
/// After the row `operator change`, `insert_text x` it is `change`, which carries `insert_text x`:
/// that runs once a motion has said what to change.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WaitingOperator {
    pub name: OperatorName,
    pub carried: Vec<Action>,
}

/// The numbers typed so far. Two of them multiply.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Count {
    /// The product of the numbers whose last digit has been typed.
    finished: Option<usize>,
    /// The number the next digit is added to.
    being_typed: Option<usize>,
}

impl Waiting {
    /// What waits for a change that is repeated: its `count`. A digit after it begins another number.
    pub fn with(count: Option<usize>) -> Waiting {
        Waiting {
            count: Count {
                finished: count,
                being_typed: None,
            },
            ..Waiting::default()
        }
    }

    /// With `digit` added to the number being typed: 3 and then 6 is 36.
    pub fn with_digit(self, digit: u8) -> Waiting {
        let tens = self.count.being_typed.unwrap_or(0).saturating_mul(10);
        Waiting {
            count: Count {
                being_typed: Some(tens.saturating_add(usize::from(digit))),
                ..self.count
            },
            ..self
        }
    }

    /// With a register named. A digit after it begins another number: `3`, the name of a register and `2` are 6
    /// and not 32.
    pub fn with_a_register(self) -> Waiting {
        Waiting {
            register: Register::Named,
            ..self.with_the_number_finished()
        }
    }

    fn with_the_number_finished(self) -> Waiting {
        Waiting {
            count: self.count.with_the_number_finished(),
            ..self
        }
    }

    /// With `operator` waiting for a motion. A digit after it begins another number.
    pub fn with_operator(self, operator: WaitingOperator) -> Waiting {
        Waiting {
            operator: Some(operator),
            ..self.with_the_number_finished()
        }
    }

    /// The same once an action has used the count. A register that was named before it is for that action too.
    pub fn without_the_count(self) -> Waiting {
        Waiting {
            operator: self.operator,
            ..Waiting::default()
        }
    }

    /// The count, or `None` when no digit has been typed: 6 after `2`, an operator and `3`.
    pub fn count(&self) -> Option<usize> {
        self.count.product()
    }

    /// Whether the last thing typed was a digit, so that a 0 goes on with its number.
    pub fn is_typing_a_number(&self) -> bool {
        self.count.being_typed.is_some()
    }

    pub fn operator(&self) -> Option<&WaitingOperator> {
        self.operator.as_ref()
    }

    /// The editor's contexts that say what waits, each with its value: `waiting` is the word of
    /// the operator that does, `copy` or another, `count` is `begun` from the first digit on, and `register`
    /// is `named` once one is.
    pub fn contexts(&self) -> [(&'static str, &'static str); 3] {
        let operator = self.operator.as_ref();
        let waiting = operator.map_or("nothing", |operator| operator.name.word());
        let count = self.count().map_or("none", |_| "begun");
        let register = match self.register {
            Register::NotNamed => "none",
            Register::Named => "named",
        };
        [
            ("waiting", waiting),
            ("count", count),
            ("register", register),
        ]
    }
}

impl Count {
    fn with_the_number_finished(self) -> Count {
        Count {
            finished: self.product(),
            being_typed: None,
        }
    }

    fn product(self) -> Option<usize> {
        match (self.finished, self.being_typed) {
            (Some(finished), Some(typed)) => Some(finished.saturating_mul(typed)),
            (finished, typed) => finished.or(typed),
        }
    }
}
