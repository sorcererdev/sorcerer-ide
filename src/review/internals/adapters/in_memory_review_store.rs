//! The in-memory review store: the test double of the review store port of the review feature.

use std::sync::{Mutex, MutexGuard, PoisonError};

use crate::review::internals::domain::kept_review::KeptReview;
use crate::review::internals::ports::review_store::ReviewStore;

/// A review store that keeps everything in memory, so a test that uses it is fast, deterministic and
/// isolated: it touches no disk, network or clock, and shares nothing with another test.
#[derive(Debug, Default)]
pub struct InMemoryReviewStore {
    written: Mutex<Written>,
}

#[derive(Debug, Default)]
struct Written {
    review: Option<KeptReview>,
    times: usize,
}

impl InMemoryReviewStore {
    /// How often something was written.
    pub fn writes(&self) -> usize {
        self.written().times
    }

    fn written(&self) -> MutexGuard<'_, Written> {
        // A poisoned lock is taken over: a test that panicked has failed already.
        self.written.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl ReviewStore for InMemoryReviewStore {
    fn kept(&self) -> Option<KeptReview> {
        self.written().review.clone()
    }

    fn keep(&self, review: &KeptReview) {
        let mut written = self.written();
        if review.is_worth_a_write_after(written.review.as_ref()) {
            *written = Written {
                review: Some(review.clone()),
                times: written.times + 1,
            };
        }
    }
}
