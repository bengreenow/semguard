//! A cache directory: its files are checksummed `postcard`. A file a reader can't use,
//! however it came to be (written partly, by two writers at once, or corrupted), is a
//! miss. From `oxc_cache`'s `CacheDir`.

use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};

use serde::Serialize;
use serde::de::DeserializeOwned;

use crate::digest::Digest;

/// A cache's directory.
#[derive(Debug, Clone)]
pub struct CacheDir {
    /// Where it is: every name read or written is relative to it.
    path: PathBuf,
}

impl CacheDir {
    /// Opens the directory at `path`, creating it if needed. Returns `None` if it can't be created.
    #[must_use]
    pub fn open(path: &Path) -> Option<Self> {
        fs::create_dir_all(path).ok()?;
        Some(Self {
            path: path.to_path_buf(),
        })
    }

    #[must_use]
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Reads the value in `name`, a path relative to the directory.
    /// Returns `None` if it's missing or corrupt: a miss, never a wrong value.
    #[must_use]
    pub fn read<T: DeserializeOwned>(&self, name: &str) -> Option<T> {
        let bytes = fs::read(self.path.join(name)).ok()?;
        let (checksum, payload) = bytes.split_at_checked(32)?;
        if Digest::of_bytes(payload).as_ref() != checksum {
            return None;
        }
        postcard::from_bytes(payload).ok()
    }

    /// Writes `value` to `name`, in place: a reader meanwhile reads a file whose checksum
    /// doesn't hold, a miss. A temporary file and a rename would show it whole, at the cost
    /// of creating a file and renaming it, twice what writing one costs: on a project's
    /// first check, most of what writing its cache costs. Failures are ignored: a cache
    /// only saves work.
    pub fn write(&self, name: &str, value: &impl Serialize) {
        let Ok(payload) = postcard::to_stdvec(value) else {
            return;
        };
        let path = self.path.join(name);
        let Some(parent) = path.parent() else { return };
        let _ = fs::create_dir_all(parent);
        let mut bytes = Vec::with_capacity(32 + payload.len());
        bytes.extend_from_slice(Digest::of_bytes(&payload).as_ref());
        bytes.extend_from_slice(&payload);
        let _ = create(&path).and_then(|mut file| file.write_all(&bytes));
    }
}

/// The file at `path`, created or emptied, readable by its owner alone where files have
/// owners.
fn create(path: &Path) -> io::Result<fs::File> {
    let mut options = fs::OpenOptions::new();
    options.write(true).create(true).truncate(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    options.open(path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_what_it_wrote_and_nothing_corrupt() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = CacheDir::open(tmp.path()).unwrap();
        dir.write("a/value", &(1u32, "a".to_owned()));
        assert_eq!(
            dir.read::<(u32, String)>("a/value"),
            Some((1, "a".to_owned()))
        );

        let path = dir.path.join("a/value");
        let mut bytes = fs::read(&path).unwrap();
        *bytes.last_mut().unwrap() ^= 1;
        fs::write(&path, &bytes).unwrap();
        assert_eq!(dir.read::<(u32, String)>("a/value"), None);
        fs::write(&path, &bytes[..10]).unwrap();
        assert_eq!(dir.read::<(u32, String)>("a/value"), None);
    }

    #[test]
    fn a_value_written_over_a_longer_one_reads_as_itself() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = CacheDir::open(tmp.path()).unwrap();
        dir.write("a/value", &"a longer value than the next".to_owned());
        dir.write("a/value", &"short".to_owned());
        assert_eq!(dir.read::<String>("a/value"), Some("short".to_owned()));
    }

    #[cfg(unix)]
    #[test]
    fn a_value_is_readable_by_its_owner_alone() {
        use std::os::unix::fs::PermissionsExt as _;
        let tmp = tempfile::tempdir().unwrap();
        let dir = CacheDir::open(tmp.path()).unwrap();
        dir.write("a/value", &1u32);
        let mode = fs::metadata(tmp.path().join("a/value"))
            .unwrap()
            .permissions()
            .mode();
        assert_eq!(mode & 0o777, 0o600);
    }
}
