//! The in-memory parent program: the test double of the parent program port of the tool server feature.

use std::sync::atomic::{AtomicUsize, Ordering};

use crate::tool_server::internals::ports::parent_program::ParentProgram;

/// A program that is none: it counts how often it was asked to end.
#[derive(Default)]
pub struct InMemoryParentProgram(AtomicUsize);

impl InMemoryParentProgram {
    pub fn times_asked_to_end(&self) -> usize {
        self.0.load(Ordering::SeqCst)
    }
}

impl ParentProgram for InMemoryParentProgram {
    fn end(&self) {
        self.0.fetch_add(1, Ordering::SeqCst);
    }
}
