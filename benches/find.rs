//! The benchmark of finding: times a search over every definition, file or line of a large repository, from the request
//! to the reply read, in a core that serves on a socket, and holds it to a budget. It also times how long the core reads
//! that repository, and what a key costs meanwhile.
//!
//! Run it with `cargo bench -p sorcerer-ide --bench find`. It makes a repository of 10,000 files with 200,000 definitions
//! in a temporary folder, the same on every run, or of as many files as `SORCERER_BENCH_FILES` says, and starts the built
//! program on it. A second repository has as many files of 10,000 bytes, and there it times a search over every line. It
//! never touches a core that is already running. It exits with status 1 when a search is over its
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
use large_repository::{Files, Length};

#[cfg(unix)]
fn main() {
    let short = Files {
        count: large_repository::files_asked_for(),
        length: Length::OfTheirDefinitions,
    };
    let core = readings::measure_the_first(short);
    let searches = searches::measure_all(&core);
    harness::print_table(&searches);
    readings::measure_the_later_ones(&core, short);
    drop(core);
    harness::print_table(&readings::measure_keys_beside_the_first(short));

    let long = Files {
        length: Length::TenThousandBytes,
        ..short
    };
    let core = readings::measure_the_first(long);
    let lines = searches::measure_lines(&core);
    harness::print_table(&lines);
    readings::measure_the_later_ones(&core, long);
    drop(core);
    std::process::exit(harness::exit_status(&searches).max(harness::exit_status(&lines)));
}

#[cfg(not(unix))]
fn main() {
    println!("the core does not serve on this system, so finding is not measured");
}
