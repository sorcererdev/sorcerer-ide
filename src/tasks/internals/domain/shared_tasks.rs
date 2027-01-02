//! The tasks behind one lock, and the news of them.

use std::sync::{Condvar, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, SystemTime};

use super::held_tasks::HeldTasks;
use super::pace::NewsDue;
use super::task::Task;

/// The tasks, shared by the threads that change them, one that hears each program and one that tells the windows.
///
/// Its lock is the last one taken: nothing that is done while holding it calls another feature or a port, and it is never
/// held while a program is started or stopped. The time is read before it is taken.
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
    /// When it did. `None` until the first time.
    told_at: Option<SystemTime>,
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
                told_at: None,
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

    /// The tasks as they are now, once they are other than this gave the last time and that is due: it blocks until then.
    /// Many changes between two calls are one piece of news. `None` once the news has ended and all of it was given.
    ///
    /// 1. Wait until there is news.
    /// 2. Wait until it is due. A clock that stands still or is set back makes that no longer than `apart`.
    /// 3. Give it, unless the change was taken back meanwhile.
    pub fn wait_for_news(
        &self,
        now: impl Fn() -> SystemTime,
        apart: Duration,
    ) -> Option<Vec<Task>> {
        loop {
            self.wait_until_there_is_news();
            self.wait_until_it_is_due(now(), apart);
            let at = now();
            let mut shared = self.locked();
            if !shared.has_no_news() {
                return Some(shared.tell(at));
            }
            if shared.news == News::Ended {
                return None;
            }
        }
    }

    /// When `wait_for_news` gives what there is.
    pub fn news_due(&self, now: SystemTime, apart: Duration) -> NewsDue {
        self.locked().due(now, apart)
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

    fn wait_until_there_is_news(&self) {
        let waits =
            |shared: &mut Shared<Program>| shared.has_no_news() && shared.news == News::GoesOn;
        let there_is = self.changed.wait_while(self.locked(), waits);
        drop(there_is.unwrap_or_else(PoisonError::into_inner));
    }

    /// A task that ends meanwhile, and the end of all news, end the wait.
    fn wait_until_it_is_due(&self, now: SystemTime, apart: Duration) {
        let shared = self.locked();
        let NewsDue::In(left) = shared.due(now, apart) else {
            return;
        };
        let waits =
            |shared: &mut Shared<Program>| !shared.has_an_end() && shared.news == News::GoesOn;
        let is_due = self.changed.wait_timeout_while(shared, left, waits);
        drop(is_due.unwrap_or_else(PoisonError::into_inner));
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

    /// Whether a task is over and was not told as it is now: it has ended, or its changes were followed.
    fn has_an_end(&self) -> bool {
        let mut over = self.held.shown().filter(|task| task.state.is_over());
        over.any(|task| !self.told.contains(task))
    }

    fn due(&self, now: SystemTime, apart: Duration) -> NewsDue {
        if self.has_no_news() {
            NewsDue::Nothing
        } else if self.has_an_end() {
            NewsDue::Now
        } else {
            NewsDue::after(self.told_at, now, apart)
        }
    }

    fn tell(&mut self, at: SystemTime) -> Vec<Task> {
        self.told = self.held.shown().cloned().collect();
        self.told_at = Some(at);
        self.told.clone()
    }
}
