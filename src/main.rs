//! The start of the Sorcerer IDE core, and its composition root.
//!
//! This is the one place that builds the real adapters and hands them to the features that need
//! them. Each feature's own `main.rs` says how that feature is built; this file will call each of
//! them in turn. There are no features yet, so for now it only says which program and version it
//! is.

fn main() {
    println!("{}", name_and_version_text());
}

/// The line the program prints: its name and its version, such as `sorcerer-ide 0.0.0`.
fn name_and_version_text() -> String {
    format!("{} {}", env!("CARGO_PKG_NAME"), env!("CARGO_PKG_VERSION"))
}
