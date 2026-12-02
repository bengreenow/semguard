//! A server's cache writes, done in the background in the order they're asked for: a
//! check answers before its disk is written. The server reads what it keeps from its
//! memory; a check in another process reads what was written before, as it would if the
//! server had stopped mid-write, and every reader takes what it can't use as a miss.

use std::sync::OnceLock;
use std::sync::mpsc::{self, SendError, Sender};

type Write = Box<dyn FnOnce() + Send>;

/// The thread that writes, if one could start.
static WRITER: OnceLock<Option<Sender<Write>>> = OnceLock::new();

fn writer() -> Option<&'static Sender<Write>> {
    let writer = WRITER.get_or_init(|| {
        let (sender, writes) = mpsc::channel::<Write>();
        let thread = std::thread::Builder::new().name("semguard-cache".to_owned());
        let started = thread.spawn(move || writes.into_iter().for_each(|write| write()));
        started.ok().map(|_| sender)
    });
    writer.as_ref()
}

/// Does `write` after every write asked for before it, on the writer's thread; now, if
/// there's none.
pub(crate) fn later(write: impl FnOnce() + Send + 'static) {
    let Some(writer) = writer() else {
        write();
        return;
    };
    if let Err(SendError(write)) = writer.send(Box::new(write)) {
        write();
    }
}

/// Waits for every write asked for so far: what a server does before it exits.
pub fn flush() {
    let (done, finished) = mpsc::channel();
    later(move || {
        let _ = done.send(());
    });
    let _ = finished.recv();
}

#[cfg(test)]
mod tests {
    use std::sync::{Arc, Mutex};

    use super::*;

    #[test]
    fn writes_are_done_in_the_order_they_are_asked_for_and_flushed() {
        let done = Arc::new(Mutex::new(Vec::new()));
        for at in 0..100 {
            let done = Arc::clone(&done);
            later(move || done.lock().unwrap().push(at));
        }
        flush();
        assert_eq!(*done.lock().unwrap(), (0..100).collect::<Vec<_>>());
    }
}
