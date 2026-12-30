//! The benchmark of finding: times a search over every definition or file of a large repository from the request written
//! to the reply read, in a core that serves on a socket, and holds it to a budget. It also times how long the core reads
//! that repository, and what a key costs meanwhile.
//!
//! Run it with `cargo bench -p sorcerer-ide --bench find`. It makes a repository of 10,000 files with 200,000 definitions
//! in a temporary folder, the same on every run, or of as many files as `SORCERER_BENCH_FILES` says, and starts the built
//! program on it. It never touches a core that is already running. It exits with status 1 when a search is over its
//! budget, unless `SORCERER_BENCH_REPORT_ONLY` is set (CI sets it).
//!
//! The core is built for macOS and Linux only, and so is this; elsewhere it says so.

#[cfg(unix)]
#[path = "support/harness.rs"]
#[allow(dead_code)]
mod harness;
#[cfg(unix)]
#[path = "find/large_repository.rs"]
mod large_repository;
#[cfg(unix)]
#[path = "find/readings.rs"]
mod readings;
#[cfg(unix)]
#[path = "support/running_core.rs"]
mod running_core;
#[cfg(unix)]
#[path = "kernel/rust_file.rs"]
#[allow(dead_code)]
mod rust_file;
#[cfg(unix)]
#[path = "type_in_blocks/sample.rs"]
#[allow(dead_code)]
mod sample;
#[cfg(unix)]
#[path = "find/searches.rs"]
mod searches;
#[cfg(unix)]
#[path = "type_in_blocks/typing_window.rs"]
#[allow(dead_code)]
mod typing_window;

#[cfg(unix)]
fn main() {
    let files = large_repository::files_asked_for();
    let core = readings::measure_the_first(files);
    let searches = searches::measure_all(&core);
    harness::print_table(&searches);
    readings::measure_the_later_ones(&core, files);
    drop(core);
    harness::print_table(&readings::measure_keys_beside_the_first(files));
    std::process::exit(harness::exit_status(&searches));
}

#[cfg(not(unix))]
fn main() {
    println!("the core does not serve on this system, so finding is not measured");
}
