//! The benchmark of the notes: times a key and a new block in notes of 500 blocks, in a core that serves on a socket, and holds
//! each to a budget.
//!
//! Run it with `cargo bench -p sorcerer-ide --bench notes`. It starts the built program on a repository of its own in a
//! temporary folder, and never touches a core that is already running. It prints one line per row and exits with status 1 when
//! a row is over its budget, unless `SORCERER_BENCH_REPORT_ONLY` is set (CI sets it). What a person waits for once, as the
//! notes open, is measured and not judged.
//!
//! The core is built for macOS and Linux only, and so is this; elsewhere it says so.

#[cfg(unix)]
#[allow(
    dead_code,
    reason = "each key has to wait for its turn, so this benchmark times its runs itself"
)]
#[path = "support/harness.rs"]
mod harness;
#[cfg(unix)]
#[path = "notes/keys.rs"]
mod keys;
#[cfg(unix)]
#[path = "support/running_core.rs"]
mod running_core;

#[cfg(unix)]
fn main() {
    let results = keys::measure_all();
    harness::print_table(&results);
    std::process::exit(harness::exit_status(&results));
}

#[cfg(not(unix))]
fn main() {
    println!("the core does not serve on this system, so the notes are not measured");
}
