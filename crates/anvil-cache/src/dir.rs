//! A cache directory: its files are checksummed `postcard`, written atomically.
//! From `oxc_cache`'s `CacheDir`.

use std::fs;
use std::io::Write;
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

    /// Writes `value` to `name` through a temporary file and a rename, so readers see either the
    /// old or the new file. Failures are ignored: a cache only saves work.
    pub fn write(&self, name: &str, value: &impl Serialize) {
        let Ok(payload) = postcard::to_stdvec(value) else {
            return;
        };
        let path = self.path.join(name);
        let Some(parent) = path.parent() else { return };
        let _ = fs::create_dir_all(parent);
        let _ = tempfile::NamedTempFile::new_in(parent).and_then(|mut file| {
            file.write_all(Digest::of_bytes(&payload).as_ref())?;
            file.write_all(&payload)?;
            file.persist(&path)?;
            Ok(())
        });
    }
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
}
