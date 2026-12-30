//! The benchmark of typing: times one key from the request written to the reply read, in a core that
//! serves on a socket, and holds it to a budget.
//!
//! Run it with `cargo bench -p sorcerer-ide --bench type_in_blocks`. It starts the built program on a
//! repository of its own in a temporary folder, with one connection that watches the document `main`,
//! and never touches a core that is already running. It prints one line per row and exits with status
//! 1 when a row is over its budget, unless `SORCERER_BENCH_REPORT_ONLY` is set (CI sets it).
//!
//! With `SORCERER_BENCH_MORE` set it then measures what is behind a key (the first one in a file, one
//! with 10,000 changes kept, settling, undo, memory) and what a key costs beside a finding of the nodes of
//! ten blocks, which takes about two minutes and has no budgets.
//!
//! The core is built for macOS and Linux only, and so is this; elsewhere it says so.

#[cfg(unix)]
#[path = "type_in_blocks/behind_a_key.rs"]
mod behind_a_key;
#[cfg(unix)]
#[path = "type_in_blocks/findings.rs"]
mod findings;
#[cfg(unix)]
#[path = "support/harness.rs"]
mod harness;
#[cfg(unix)]
#[path = "type_in_blocks/keys.rs"]
mod keys;
#[cfg(unix)]
#[path = "support/running_core.rs"]
mod running_core;
#[cfg(unix)]
#[path = "kernel/rust_file.rs"]
mod rust_file;
#[cfg(unix)]
#[path = "type_in_blocks/sample.rs"]
mod sample;
#[cfg(unix)]
#[path = "type_in_blocks/typing_window.rs"]
mod typing_window;

#[cfg(unix)]
fn main() {
    let results = keys::measure_all();
    harness::print_table(&results);
    if std::env::var_os("SORCERER_BENCH_MORE").is_some_and(|value| !value.is_empty()) {
        behind_a_key::measure_and_print();
    }
    std::process::exit(harness::exit_status(&results));
}

#[cfg(not(unix))]
fn main() {
    println!("the core does not serve on this system, so typing is not measured");
}
