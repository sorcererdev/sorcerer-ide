//! The in-memory workers: the test double of the workers port of the
//! definitions feature.

use std::panic::{AssertUnwindSafe, catch_unwind};

use crate::definitions::internals::ports::workers::Workers;

/// Workers that do each piece of work in turn, on the thread that asks, so a test that uses them has one order.
#[derive(Debug, Default)]
pub struct InMemoryWorkers;

impl Workers for InMemoryWorkers {
    fn do_each(&self, count: usize, job: &(dyn Fn(usize) + Sync)) {
        for number in 0..count {
            let _ = catch_unwind(AssertUnwindSafe(|| job(number)));
        }
    }
}
