//! The tasks behind one lock, and the news of them.

use std::sync::{Condvar, Mutex, MutexGuard, PoisonError};

use super::held_tasks::HeldTasks;
use super::task::Task;

/// The tasks, shared by the threads that change them, one that hears each program and one that tells the windows.
///
/// Its lock is the last one taken: nothing that is done while holding it calls another feature or a port, and it is never
/// held while a program is started or stopped.
#[derive(Debug)]
pub struct SharedTasks<Program> {
    state: Mutex<Shared<Program>>,
    /// Told after each change.
    changed: Condvar,
}

#[derive(Debug)]
struct Shared<Program> {
    held: HeldTasks<Program>,
    /// The tasks as `wait_for_news` last gave them.
    told: Vec<Task>,
    news: News,
}

#[derive(Debug, PartialEq, Eq)]
enum News {
    GoesOn,
    Ended,
}

impl<Program: Clone> Default for SharedTasks<Program> {
    fn default() -> SharedTasks<Program> {
        SharedTasks {
            state: Mutex::new(Shared {
                held: HeldTasks::default(),
                told: Vec::new(),
                news: News::GoesOn,
            }),
            changed: Condvar::new(),
        }
    }
}

impl<Program: Clone> SharedTasks<Program> {
    /// Changes the tasks, and gives what `change` does. It must call no other feature and no port.
    pub fn change<T>(&self, change: impl FnOnce(&mut HeldTasks<Program>) -> T) -> T {
        let outcome = change(&mut self.locked().held);
        self.changed.notify_all();
        outcome
    }

    /// The tasks as they are now, the oldest first.
    pub fn now(&self) -> Vec<Task> {
        self.locked().held.shown().cloned().collect()
    }

    /// The tasks as they are now, once they are other than this gave the last time: it blocks until then. Many changes
    /// between two calls are one piece of news. `None` once the news has ended and all of it was given.
    pub fn wait_for_news(&self) -> Option<Vec<Task>> {
        let waits =
            |shared: &mut Shared<Program>| shared.has_no_news() && shared.news == News::GoesOn;
        let mut shared = self
            .changed
            .wait_while(self.locked(), waits)
            .unwrap_or_else(PoisonError::into_inner);
        if shared.has_no_news() {
            return None;
        }
        shared.told = shared.held.shown().cloned().collect();
        Some(shared.told.clone())
    }

    /// Has a `wait_for_news` that blocks return.
    pub fn end_news(&self) {
        self.locked().news = News::Ended;
        self.changed.notify_all();
    }

    /// Blocks until no program runs or is being started.
    pub fn wait_until_none_is_at_work(&self) {
        let some_is = |shared: &mut Shared<Program>| shared.held.at_work().next().is_some();
        let all_gone = self.changed.wait_while(self.locked(), some_is);
        drop(all_gone.unwrap_or_else(PoisonError::into_inner));
    }

    /// A poisoned lock is taken over: each change of one task is made in whole or not at all.
    fn locked(&self) -> MutexGuard<'_, Shared<Program>> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl<Program: Clone> Shared<Program> {
    fn has_no_news(&self) -> bool {
        self.held.shown().eq(&self.told)
    }
}
