#![cfg(target_os = "macos")]
//! GPUI's warnings, written to standard error, so that a font that cannot be loaded is seen.

use log::{Level, LevelFilter, Log, Metadata, Record};

/// A log that writes each warning and error to standard error, one line each, and drops the rest.
///
/// GPUI tells of a font it cannot load only through its log, as a line such as
/// `warning: failed to load font "Menlo"`; without a log installed, the window paints no text and
/// says nothing.
pub struct StderrLog;

static STDERR_LOG: StderrLog = StderrLog;

/// Installs the log for the whole program. A second call changes nothing.
pub fn install() {
    if log::set_logger(&STDERR_LOG).is_ok() {
        log::set_max_level(LevelFilter::Warn);
    }
}

impl Log for StderrLog {
    fn enabled(&self, metadata: &Metadata) -> bool {
        metadata.level() <= Level::Warn
    }

    fn log(&self, record: &Record) {
        if self.enabled(record.metadata()) {
            eprintln!("{}", line_text(record));
        }
    }

    fn flush(&self) {}
}

/// The line for one record: its level in small letters, then its message.
fn line_text(record: &Record) -> String {
    let level = match record.level() {
        Level::Error => "error",
        _ => "warning",
    };
    format!("{level}: {}", record.args())
}
