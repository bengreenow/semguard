//! The server's log: its stderr, which the launcher points at the home's `server.log`.

use std::time::SystemTime;

/// One line of the log: the time, in seconds since the epoch, then what happened, as
/// `key=value` pairs.
pub fn log(line: std::fmt::Arguments<'_>) {
    let now = SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .unwrap_or_default();
    eprintln!("{}.{:03} {line}", now.as_secs(), now.subsec_millis());
}
