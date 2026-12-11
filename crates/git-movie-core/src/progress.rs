//! Progress, warnings and estimates on stderr.

use std::sync::atomic::{AtomicBool, Ordering};

static VERBOSE: AtomicBool = AtomicBool::new(false);

pub fn set_verbose(on: bool) {
    VERBOSE.store(on, Ordering::Relaxed);
}

/// A line the user always sees.
pub fn info(message: impl AsRef<str>) {
    eprintln!("{}", message.as_ref());
}

/// A line shown only with `--verbose`.
pub fn verbose(message: impl AsRef<str>) {
    if VERBOSE.load(Ordering::Relaxed) {
        eprintln!("  {}", message.as_ref());
    }
}

pub fn warn(message: impl AsRef<str>) {
    eprintln!("warning: {}", message.as_ref());
}
