//! The thread workers adapter: the workers port of the definitions feature,
//! as the running core uses it.

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::thread::{self, Builder};

use crate::definitions::internals::ports::workers::Workers;

/// The real workers: half of the machine's threads and at least one, so that a key and an agent's program find room
/// while a large repository is read. The thread that asks is one of them.
#[derive(Debug, Default)]
pub struct ThreadWorkers;

impl Workers for ThreadWorkers {
    fn do_each(&self, count: usize, job: &(dyn Fn(usize) + Sync)) {
        let next = AtomicUsize::new(0);
        let do_what_is_left = || {
            while let Some(number) = next_below(count, &next) {
                // What a job says as it panics is printed, as any panic is.
                let _ = catch_unwind(AssertUnwindSafe(|| job(number)));
            }
        };
        thread::scope(|scope| {
            for _ in 1..workers_for(count) {
                // With no thread to be had the others do its work.
                let _ = Builder::new().spawn_scoped(scope, do_what_is_left);
            }
            do_what_is_left();
        });
    }
}

fn next_below(count: usize, next: &AtomicUsize) -> Option<usize> {
    let number = next.fetch_add(1, Ordering::Relaxed);
    (number < count).then_some(number)
}

fn workers_for(count: usize) -> usize {
    let threads = thread::available_parallelism().map_or(1, usize::from);
    (threads / 2).min(count).max(1)
}
