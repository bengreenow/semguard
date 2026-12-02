//! A watch reports what changes under its root, and nothing once it's dropped.
#![cfg(target_os = "macos")]

use std::path::PathBuf;
use std::sync::mpsc::{self, RecvTimeoutError};
use std::time::{Duration, Instant};

use semguard_fsevents::{Event, Watch};

/// Long enough for `FSEvents`, which reports a change within milliseconds, on a busy machine.
const PATIENCE: Duration = Duration::from_secs(20);

/// A directory removed when the test ends, named as `FSEvents` names it.
struct Root {
    _dir: tempfile::TempDir,
    path: PathBuf,
}

fn root() -> Root {
    let dir = tempfile::tempdir().unwrap();
    let path = std::fs::canonicalize(dir.path()).unwrap();
    Root { _dir: dir, path }
}

#[test]
fn a_file_written_under_the_root_is_reported_by_its_path() {
    let root = root();
    let root = &root.path;
    let (sender, changed) = mpsc::channel();
    let _watch = Watch::new(root, move |event| {
        if let Event::Changed(path) = event {
            let _ = sender.send(path.to_path_buf());
        }
    })
    .unwrap();
    let file = root.join("src/a.py");
    std::fs::create_dir_all(file.parent().unwrap()).unwrap();
    std::fs::write(&file, "x = 1\n").unwrap();

    let deadline = Instant::now() + PATIENCE;
    loop {
        let left = deadline.saturating_duration_since(Instant::now());
        match changed.recv_timeout(left) {
            Ok(path) if path == file => break,
            Ok(_) => {}
            Err(err) => panic!("{} wasn't reported: {err}", file.display()),
        }
    }
}

#[test]
fn a_dropped_watch_frees_what_it_calls() {
    let root = root();
    let root = &root.path;
    let (sender, changed) = mpsc::channel::<()>();
    let watch = Watch::new(root, move |_| {
        let _ = sender.send(());
    })
    .unwrap();
    std::fs::write(root.join("a.py"), "x = 1\n").unwrap();
    drop(watch);
    std::fs::write(root.join("b.py"), "x = 2\n").unwrap();

    // The closure holds the only sender: once the stream frees it, the channel closes.
    let deadline = Instant::now() + PATIENCE;
    loop {
        let left = deadline.saturating_duration_since(Instant::now());
        match changed.recv_timeout(left) {
            Ok(()) => {}
            Err(RecvTimeoutError::Disconnected) => break,
            Err(RecvTimeoutError::Timeout) => panic!("the watch's closure outlived it"),
        }
    }
}

#[test]
fn a_root_that_is_not_utf8_is_an_error() {
    use std::os::unix::ffi::OsStrExt as _;
    let root = std::path::Path::new(std::ffi::OsStr::from_bytes(b"/tmp/\xff"));
    let err = Watch::new(root, |_| {}).unwrap_err();
    assert_eq!(err.kind(), std::io::ErrorKind::InvalidInput, "{err}");
}
