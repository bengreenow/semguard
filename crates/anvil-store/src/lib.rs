//! anvil's fact database (RFD0004): every fact under the source it came from, so a changed
//! file's facts are replaced without touching anyone else's, and read by datafox as a stream
//! of tuples asked for by bound values, so a check never holds every fact.
//!
//! One SQLite file per project. `sources` records each source (a file, or a derived set of
//! facts) and the digest of what its facts were computed from; each relation is a table of
//! `(source, c0, ..., cn)`, whose string columns hold ids in `strings` (see [`schema`]).
//! `kept` holds what was computed from a source but isn't facts (what a rule checked one
//! file at a time found in it), by key, forgotten with the source's facts.

mod read;
mod schema;
mod write;

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError, RwLock};

use rusqlite::Connection;

pub use read::Reader;
pub use write::Writer;

#[derive(Debug, thiserror::Error)]
pub enum StoreError {
    #[error("{path}: {source}")]
    Sqlite {
        path: PathBuf,
        source: rusqlite::Error,
    },
    #[error("{path}: {source}")]
    Io {
        path: PathBuf,
        source: std::io::Error,
    },
    #[error("reading facts: {0}")]
    Read(String),
    #[error("`{relation}`'s columns are `{found}` here and `{expected}` in the database")]
    Columns {
        relation: String,
        expected: String,
        found: String,
    },
    #[error("nothing can be kept for `{0}`, which has no facts")]
    NoSource(String),
    /// The change's caller stopped it, for a reason of its own: nothing was written.
    #[error("the change was abandoned")]
    Abandoned,
}

/// A value kept for a source, under a key.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Kept {
    pub source: String,
    pub key: String,
    pub value: Vec<u8>,
}

/// A source the database has facts of, the digest of what they were computed from, and
/// the stamp its writer last saw it with (for a file, its `stat`): a source whose stamp
/// still holds needn't be read again to know its facts are current.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SourceRecord {
    pub path: String,
    pub digest: Vec<u8>,
    pub stamp: Vec<u8>,
}

/// The relations the database has: what readers may ask for.
type Relations = Arc<RwLock<HashMap<String, schema::Relation>>>;

/// A project's fact database.
pub struct FactDb {
    path: PathBuf,
    writer: Mutex<Connection>,
    relations: Relations,
    readers: Arc<read::Pool>,
}

impl std::fmt::Debug for FactDb {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("FactDb")
            .field("path", &self.path)
            .finish_non_exhaustive()
    }
}

impl FactDb {
    /// Opens the database at `path`, creating it, or rebuilding it if another version of
    /// anvil wrote it.
    ///
    /// # Errors
    /// If it can't be opened or created.
    pub fn open(path: &Path) -> Result<Self, StoreError> {
        let sqlite = |source| StoreError::Sqlite {
            path: path.to_path_buf(),
            source,
        };
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).map_err(|source| StoreError::Io {
                path: parent.to_path_buf(),
                source,
            })?;
        }
        let mut writer = Connection::open(path).map_err(sqlite)?;
        if schema::version(&writer).map_err(sqlite)? != Some(schema::VERSION) {
            drop(writer);
            remove_database(path)?;
            writer = Connection::open(path).map_err(sqlite)?;
            schema::create(&writer).map_err(sqlite)?;
        }
        // A large page cache: writing a file's facts touches a page of every index.
        writer
            .execute_batch(
                "PRAGMA journal_mode = WAL; PRAGMA synchronous = NORMAL;
                 PRAGMA cache_size = -131072;",
            )
            .map_err(sqlite)?;
        let relations = Arc::new(RwLock::new(schema::relations(&writer).map_err(sqlite)?));
        Ok(Self {
            path: path.to_path_buf(),
            writer: Mutex::new(writer),
            readers: Arc::new(read::Pool::new(path.to_path_buf())),
            relations,
        })
    }

    #[must_use]
    pub fn path(&self) -> &Path {
        &self.path
    }

    fn writer(&self) -> MutexGuard<'_, Connection> {
        self.writer.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Every source and its digest.
    ///
    /// # Errors
    /// If the database can't be read.
    pub fn sources(&self) -> Result<Vec<SourceRecord>, StoreError> {
        let writer = self.writer();
        let mut statement = writer
            .prepare("SELECT path, digest, stamp FROM sources ORDER BY path")
            .map_err(|source| self.sqlite(source))?;
        let rows = statement
            .query_map([], |row| {
                Ok(SourceRecord {
                    path: row.get(0)?,
                    digest: row.get(1)?,
                    stamp: row.get(2)?,
                })
            })
            .map_err(|source| self.sqlite(source))?;
        rows.collect::<Result<_, _>>()
            .map_err(|source| self.sqlite(source))
    }

    /// The files (sources but the derived ones, whose names start with `:`) that have
    /// nothing kept under one of `keys`, sorted.
    ///
    /// # Errors
    /// If the database can't be read.
    pub fn lacking(&self, keys: &[String]) -> Result<Vec<String>, StoreError> {
        if keys.is_empty() {
            return Ok(Vec::new());
        }
        let writer = self.writer();
        let sql = format!(
            // One pass over what's kept, in its key's order, rather than a look up per
            // source and key: 660,000 of them on a tree of 30,000 files.
            "SELECT s.path FROM sources s
               LEFT JOIN (SELECT source, count(*) AS n FROM kept WHERE key IN ({}) GROUP BY source) k
                 ON k.source = s.id
             WHERE s.path NOT LIKE ':%' AND coalesce(k.n, 0) < ?
             ORDER BY s.path",
            vec!["?"; keys.len()].join(", ")
        );
        let count = i64::try_from(keys.len()).unwrap_or(i64::MAX);
        let mut params: Vec<rusqlite::types::Value> = keys
            .iter()
            .map(|key| rusqlite::types::Value::Text(key.clone()))
            .collect();
        params.push(rusqlite::types::Value::Integer(count));
        let mut statement = writer.prepare(&sql).map_err(|source| self.sqlite(source))?;
        let rows = statement
            .query_map(rusqlite::params_from_iter(params), |row| row.get(0))
            .map_err(|source| self.sqlite(source))?;
        rows.collect::<Result<_, _>>()
            .map_err(|source| self.sqlite(source))
    }

    /// Every value kept under one of `keys` that isn't empty.
    ///
    /// # Errors
    /// If the database can't be read.
    pub fn kept(&self, keys: &[String]) -> Result<Vec<Kept>, StoreError> {
        if keys.is_empty() {
            return Ok(Vec::new());
        }
        let writer = self.writer();
        let sql = format!(
            "SELECT s.path, k.key, k.value FROM kept k JOIN sources s ON s.id = k.source
             WHERE length(k.value) > 0 AND k.key IN ({})",
            vec!["?"; keys.len()].join(", ")
        );
        let mut statement = writer.prepare(&sql).map_err(|source| self.sqlite(source))?;
        let rows = statement
            .query_map(rusqlite::params_from_iter(keys), |row| {
                Ok(Kept {
                    source: row.get(0)?,
                    key: row.get(1)?,
                    value: row.get(2)?,
                })
            })
            .map_err(|source| self.sqlite(source))?;
        rows.collect::<Result<_, _>>()
            .map_err(|source| self.sqlite(source))
    }

    /// How many facts the database has.
    ///
    /// # Errors
    /// If the database can't be read.
    pub fn count(&self) -> Result<usize, StoreError> {
        let count: i64 = self
            .writer()
            .query_row("SELECT coalesce(sum(facts), 0) FROM sources", [], |row| {
                row.get(0)
            })
            .map_err(|source| self.sqlite(source))?;
        Ok(usize::try_from(count).unwrap_or(0))
    }

    /// The database's `key`, as [`Writer::set_meta`] recorded it; none if it never did.
    ///
    /// # Errors
    /// If the database can't be read.
    pub fn meta(&self, key: &str) -> Result<Option<String>, StoreError> {
        let writer = self.writer();
        let mut select = writer
            .prepare_cached("SELECT value FROM meta WHERE key = ?1")
            .map_err(|source| self.sqlite(source))?;
        let mut rows = select.query([key]).map_err(|source| self.sqlite(source))?;
        let row = rows.next().map_err(|source| self.sqlite(source))?;
        row.map(|row| row.get(0))
            .transpose()
            .map_err(|source| self.sqlite(source))
    }

    /// The relations the database has, sorted.
    #[must_use]
    pub fn relations(&self) -> Vec<String> {
        let mut names: Vec<String> = self
            .relations
            .read()
            .unwrap_or_else(PoisonError::into_inner)
            .keys()
            .cloned()
            .collect();
        names.sort_unstable();
        names
    }

    /// How many rows `relation` has.
    ///
    /// # Errors
    /// If the database can't be read.
    pub fn count_rows(&self, relation: &str) -> Result<usize, StoreError> {
        let known = self
            .relations
            .read()
            .unwrap_or_else(PoisonError::into_inner)
            .contains_key(relation);
        if !known {
            return Ok(0);
        }
        let count: i64 = self
            .writer()
            .query_row(
                &format!("SELECT count(*) FROM {}", schema::table(relation)),
                [],
                |row| row.get(0),
            )
            .map_err(|source| self.sqlite(source))?;
        Ok(usize::try_from(count).unwrap_or(0))
    }

    /// Runs `change` in one transaction: readers see the facts before it or after it.
    ///
    /// # Errors
    /// If a write fails; nothing is written then.
    pub fn write<T>(
        &self,
        change: impl FnOnce(&mut Writer<'_>) -> Result<T, StoreError>,
    ) -> Result<T, StoreError> {
        let mut writer = self.writer();
        let transaction = writer.transaction().map_err(|source| self.sqlite(source))?;
        let mut relations = self
            .relations
            .read()
            .unwrap_or_else(PoisonError::into_inner)
            .clone();
        let mut batch = Writer {
            path: &self.path,
            transaction: &transaction,
            relations: &mut relations,
            touched: HashSet::new(),
            created: Vec::new(),
            strings: HashMap::new(),
        };
        let value = change(&mut batch)?;
        batch.finish()?;
        drop(batch);
        transaction.commit().map_err(|source| self.sqlite(source))?;
        // The log holds the whole transaction, as large as the facts on a first write, and
        // a connection opening the database reads all of it: moved into the database, it's
        // emptied. A reader still on the old facts keeps it until the next write.
        writer
            .query_row("PRAGMA wal_checkpoint(TRUNCATE)", [], |_| Ok(()))
            .map_err(|source| self.sqlite(source))?;
        *self
            .relations
            .write()
            .unwrap_or_else(PoisonError::into_inner) = relations;
        Ok(value)
    }

    /// What datafox reads the facts through.
    #[must_use]
    pub fn reader(&self) -> Reader {
        Reader::new(Arc::clone(&self.readers), Arc::clone(&self.relations))
    }

    fn sqlite(&self, source: rusqlite::Error) -> StoreError {
        StoreError::Sqlite {
            path: self.path.clone(),
            source,
        }
    }
}

/// Removes a database and its write-ahead log.
fn remove_database(path: &Path) -> Result<(), StoreError> {
    for suffix in ["", "-wal", "-shm"] {
        let file = PathBuf::from(format!("{}{suffix}", path.display()));
        match std::fs::remove_file(&file) {
            Ok(()) => {}
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => {}
            Err(source) => return Err(StoreError::Io { path: file, source }),
        }
    }
    Ok(())
}
