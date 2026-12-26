//! The kernel's benchmark: times each function on one Rust file and holds it to a budget.
//!
//! Run it with `cargo bench`. It prints one line per function and exits with status 1 when a
//! function is over its budget, unless `SORCERER_BENCH_REPORT_ONLY` is set (CI sets it, because
//! shared runners are too noisy to judge). `SORCERER_BENCH_FILE` names a real Rust file to use
//! instead of the generated one.
//!
//! The benchmark is not the kernel: it may read the clock and the environment.

#[path = "support/harness.rs"]
mod harness;
#[path = "kernel/rows.rs"]
mod rows;
#[path = "kernel/rust_file.rs"]
mod rust_file;
#[path = "kernel/rust_spans.rs"]
mod rust_spans;

fn main() {
    let source = rust_file::source();
    let sample = rows::Sample::new(&source);
    println!("{}", sample.description());
    let results = rows::measure_all(&sample);
    harness::print_table(&results);
    std::process::exit(harness::exit_status(&results));
}
