//! The system's random bytes: the random bytes port read from the operating system.

use crate::platform::ports::random_bytes::RandomBytes;

/// The operating system's own source of random bytes, which the running core uses.
#[derive(Debug, Clone, Copy, Default)]
pub struct SystemRandomBytes;

impl RandomBytes for SystemRandomBytes {
    /// Panics when the system has none to give, which no system that is up does: bytes that somebody could guess would
    /// be worse than the end of the one request that asked.
    fn sixteen(&self) -> [u8; 16] {
        let mut bytes = [0; 16];
        getrandom::fill(&mut bytes).expect("the system gives random bytes");
        bytes
    }
}
