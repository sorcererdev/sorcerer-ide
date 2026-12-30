//! The workers port of the definitions feature: does many pieces of work at once.

/// The workers port: does many pieces of work at once, so that a large repository is read soon.
///
/// The feature's commands and queries depend on this trait, never on what implements it. Its
/// methods speak only in domain and kernel types. When the core runs, `main.rs` fills it with
/// the real adapter; in tests, with the in-memory double.
pub trait Workers: Send + Sync {
    /// Calls `job` once with each number below `count`, in any order, and returns when all are done. A job that panics
    /// ends alone: the others are done all the same.
    fn do_each(&self, count: usize, job: &(dyn Fn(usize) + Sync));
}
