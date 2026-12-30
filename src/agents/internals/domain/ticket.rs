//! A ticket: what the core gives to a program that it starts, to know its session by.

use std::fmt;

use crate::kernel::hash::Hash;

/// 32 hex digits that nobody can guess, good for one session. Whoever shows it is the program that it was given to, so it
/// is written nowhere but on that program's command line: printing one for a developer gives `Ticket(..)`.
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct Ticket(String);

impl Ticket {
    /// The ticket of sixteen random bytes.
    pub(in crate::agents) fn of(random: [u8; 16]) -> Ticket {
        Ticket(random.iter().map(|byte| format!("{byte:02x}")).collect())
    }

    /// The ticket that is written as these 32 hex digits, or `None` when they are not 32 of them.
    ///
    /// ```
    /// use sorcerer_ide::agents::Ticket;
    /// let ticket = Ticket::read("9f0c4e00000000000000000000000001").unwrap();
    /// assert_eq!(ticket.digits(), "9f0c4e00000000000000000000000001");
    /// assert_eq!(format!("{ticket:?}"), "Ticket(..)");
    /// assert_eq!(Ticket::read("2"), None);
    /// ```
    pub fn read(digits: &str) -> Option<Ticket> {
        Hash::from_digits(digits).map(|hash| Ticket(hash.to_string()))
    }

    /// Its 32 digits, for the command line of the program and for the claim. They go nowhere else.
    pub fn digits(&self) -> &str {
        &self.0
    }
}

impl fmt::Debug for Ticket {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("Ticket(..)")
    }
}
