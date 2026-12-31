//! The person of a test: the double of the committing person port.

use std::sync::{Mutex, PoisonError};

use crate::history::internals::domain::change_to_keep::PersonNamed;
use crate::history::internals::ports::committing_person::CommittingPerson;

/// Says whom the test named last. It is Ann until then.
#[derive(Debug)]
pub struct PersonOfATest {
    named: Mutex<Option<PersonNamed>>,
}

impl Default for PersonOfATest {
    fn default() -> PersonOfATest {
        PersonOfATest {
            named: Mutex::new(Some(PersonNamed {
                name: "Ann".to_string(),
                email: "ann@example.com".to_string(),
            })),
        }
    }
}

impl PersonOfATest {
    /// From now on Git has this name and address, or none.
    pub fn is(&self, named: Option<PersonNamed>) {
        *self.named.lock().unwrap_or_else(PoisonError::into_inner) = named;
    }
}

impl CommittingPerson for PersonOfATest {
    fn who_commits(&self) -> Option<PersonNamed> {
        let named = self.named.lock().unwrap_or_else(PoisonError::into_inner);
        named.clone()
    }
}
