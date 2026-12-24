//! The refused core sockets: the test double of the core sockets port.

use std::sync::Arc;

use crate::platform::ports::core_sockets::{
    Connection, CoreSocket, CoreSockets, CoreSocketsError, Listener,
};

/// Sockets that always give the error they were made with, so a test can check that a refusal
/// reaches the caller, with no socket and on every system.
///
/// For example, sockets that say another core is serving:
///
/// ```
/// use sorcerer_ide::platform::adapters::refused_core_sockets::RefusedCoreSockets;
/// use sorcerer_ide::platform::ports::core_sockets::{CoreSocket, CoreSockets, CoreSocketsError};
///
/// let sockets = RefusedCoreSockets::with(CoreSocketsError::AlreadyServing);
/// let refused = sockets.listen(CoreSocket::Requests).err();
/// assert_eq!(refused, Some(CoreSocketsError::AlreadyServing));
/// ```
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RefusedCoreSockets {
    error: CoreSocketsError,
}

impl RefusedCoreSockets {
    /// Sockets that give `error` to every `listen` and every `connect`.
    pub fn with(error: CoreSocketsError) -> Self {
        Self { error }
    }
}

impl CoreSockets for RefusedCoreSockets {
    fn listen(&self, _socket: CoreSocket) -> Result<Box<dyn Listener>, CoreSocketsError> {
        Err(self.error.clone())
    }

    fn connect(&self, _socket: CoreSocket) -> Result<Arc<dyn Connection>, CoreSocketsError> {
        Err(self.error.clone())
    }
}
