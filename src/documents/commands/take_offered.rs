//! The `take_offered` command of the documents feature: gives what an agent offered to whoever keeps it from then on.

use crate::documents::internals::domain::offers::Offered;
use crate::documents::main::Documents;
use crate::workspace::SessionNumber;

/// The `take_offered` command: what the agent of `session` offered, in that order, each place once. The feature forgets it,
/// so a second call gives nothing. Who calls writes it on the block that the agent was asked in, which is in the store.
pub fn take_offered(documents: &Documents, session: SessionNumber) -> Vec<Offered> {
    documents.offers.take(session)
}
