//! The counted random bytes: the test double of the random bytes port.

use std::sync::atomic::{AtomicU64, Ordering};

use crate::platform::ports::random_bytes::RandomBytes;

/// Bytes that are the count of the times they were asked for, so a test gets the same ones on every run, and never the
/// same twice.
///
/// ```
/// use sorcerer_ide::platform::adapters::counted_random_bytes::CountedRandomBytes;
/// use sorcerer_ide::platform::ports::random_bytes::RandomBytes;
///
/// let counted = CountedRandomBytes::default();
/// assert_eq!(counted.sixteen(), 1u128.to_be_bytes());
/// assert_eq!(counted.sixteen(), 2u128.to_be_bytes());
/// ```
#[derive(Debug, Default)]
pub struct CountedRandomBytes {
    asked: AtomicU64,
}

impl RandomBytes for CountedRandomBytes {
    fn sixteen(&self) -> [u8; 16] {
        let before = self.asked.fetch_add(1, Ordering::Relaxed);
        u128::from(before + 1).to_be_bytes()
    }
}
