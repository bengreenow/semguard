//! anvil's fact database (RFD0004): every fact under the source it came from, so a changed
//! file's facts are replaced without touching anyone else's, and read by datafox as a stream
//! of tuples asked for by bound values, so a check never holds every fact.
//!
//! One SQLite file per project. `sources` records each source (a file, or a derived set of
//! facts) and the digest of what its facts were computed from; each relation is a table of
//! `(source, c0, ..., cn)`, indexed by source and by each column.

mod read;

use std::collections::HashMap;
use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError, RwLock};

use anvil_graph::{FactSet, FactValue};
use rusqlite::{Connection, OptionalExtension, params};

pub use read::Reader;

/// The schema's version: a database written with another is rebuilt.
const VERSION: i64 = 3;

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
    #[error("`{relation}` has {found} columns here and {expected} in the database")]
    Arity {
        relation: String,
        expected: usize,
        found: usize,
    },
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

/// A relation the database has: its arity, and about how many rows it has, to plan
/// queries with.
#[derive(Debug, Clone, Copy)]
struct Relation {
    arity: usize,
    rows: usize,
}

/// The relations the database has: what readers may ask for.
type Relations = Arc<RwLock<HashMap<String, Relation>>>;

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
        if schema_version(&writer).map_err(sqlite)? != Some(VERSION) {
            drop(writer);
            remove_database(path)?;
            writer = Connection::open(path).map_err(sqlite)?;
            create_schema(&writer).map_err(sqlite)?;
        }
        writer
            .execute_batch("PRAGMA journal_mode = WAL; PRAGMA synchronous = NORMAL;")
            .map_err(sqlite)?;
        let relations = Arc::new(RwLock::new(load_relations(&writer).map_err(sqlite)?));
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

    /// Every source and its digest.
    ///
    /// # Errors
    /// If the database can't be read.
    pub fn sources(&self) -> Result<Vec<SourceRecord>, StoreError> {
        let writer = self.writer.lock().unwrap_or_else(PoisonError::into_inner);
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

    /// How many facts the database has.
    ///
    /// # Errors
    /// If the database can't be read.
    pub fn count(&self) -> Result<usize, StoreError> {
        let writer = self.writer.lock().unwrap_or_else(PoisonError::into_inner);
        let count: i64 = writer
            .query_row("SELECT coalesce(sum(facts), 0) FROM sources", [], |row| {
                row.get(0)
            })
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
        let mut writer = self.writer.lock().unwrap_or_else(PoisonError::into_inner);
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
            touched: std::collections::HashSet::new(),
        };
        let value = change(&mut batch)?;
        batch.analyze()?;
        batch.count_rows()?;
        transaction.commit().map_err(|source| self.sqlite(source))?;
        *self
            .relations
            .write()
            .unwrap_or_else(PoisonError::into_inner) = relations;
        Ok(value)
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
        let writer = self.writer.lock().unwrap_or_else(PoisonError::into_inner);
        let count: i64 = writer
            .query_row(
                &format!("SELECT count(*) FROM {}", table(relation)),
                [],
                |row| row.get(0),
            )
            .map_err(|source| self.sqlite(source))?;
        Ok(usize::try_from(count).unwrap_or(0))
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

/// One transaction's changes.
pub struct Writer<'t> {
    path: &'t Path,
    transaction: &'t rusqlite::Transaction<'t>,
    relations: &'t mut HashMap<String, Relation>,
    /// The relations written to, whose row counts change.
    touched: std::collections::HashSet<String>,
}

impl Writer<'_> {
    /// Makes `facts` the facts of `source`, computed from what `digest` identifies, seen
    /// as `stamp`: its old facts are gone.
    ///
    /// # Errors
    /// If a relation has another arity in the database, or a write fails.
    pub fn replace(
        &mut self,
        source: &str,
        digest: &[u8],
        stamp: &[u8],
        facts: &FactSet,
    ) -> Result<(), StoreError> {
        let id = self.source_id(source, digest, stamp, facts.len())?;
        self.delete_facts(id)?;
        for (relation, tuples) in facts.relations() {
            let Some(first) = tuples.first() else {
                continue;
            };
            self.ensure_relation(relation, first.len())?;
            self.touched.insert(relation.to_owned());
            let columns = vec!["?"; first.len() + 1].join(", ");
            let mut insert = self
                .transaction
                .prepare_cached(&format!(
                    "INSERT INTO {} VALUES ({columns})",
                    table(relation)
                ))
                .map_err(|source| self.sqlite(source))?;
            for tuple in tuples {
                if tuple.len() != first.len() {
                    return Err(StoreError::Arity {
                        relation: relation.to_owned(),
                        expected: first.len(),
                        found: tuple.len(),
                    });
                }
                let values = std::iter::once(rusqlite::types::Value::Integer(id))
                    .chain(tuple.iter().map(sql_value));
                insert
                    .execute(rusqlite::params_from_iter(values))
                    .map_err(|source| self.sqlite(source))?;
            }
        }
        Ok(())
    }

    /// Forgets `source` and its facts.
    ///
    /// # Errors
    /// If a write fails.
    pub fn remove(&mut self, source: &str) -> Result<(), StoreError> {
        let id: Option<i64> = self
            .transaction
            .query_row("SELECT id FROM sources WHERE path = ?1", [source], |row| {
                row.get(0)
            })
            .optional()
            .map_err(|source| self.sqlite(source))?;
        if let Some(id) = id {
            self.delete_facts(id)?;
            self.transaction
                .execute("DELETE FROM sources WHERE id = ?1", [id])
                .map_err(|source| self.sqlite(source))?;
        }
        Ok(())
    }

    /// Every row of `relation`, as this transaction sees it.
    ///
    /// # Errors
    /// If the database can't be read.
    pub fn rows(&self, relation: &str) -> Result<Vec<Vec<FactValue>>, StoreError> {
        let Some(known) = self.relations.get(relation) else {
            return Ok(Vec::new());
        };
        let columns: Vec<String> = (0..known.arity).map(|i| format!("c{i}")).collect();
        let mut select = self
            .transaction
            .prepare(&format!(
                "SELECT {} FROM {}",
                columns.join(", "),
                table(relation)
            ))
            .map_err(|source| self.sqlite(source))?;
        let rows = select
            .query_map([], |row| {
                (0..known.arity)
                    .map(|column| {
                        Ok(match row.get_ref(column)? {
                            rusqlite::types::ValueRef::Integer(number) => FactValue::Int(number),
                            rusqlite::types::ValueRef::Text(text) => {
                                FactValue::from(String::from_utf8_lossy(text).as_ref())
                            }
                            _ => FactValue::from(""),
                        })
                    })
                    .collect::<rusqlite::Result<Vec<_>>>()
            })
            .map_err(|source| self.sqlite(source))?;
        rows.collect::<Result<_, _>>()
            .map_err(|source| self.sqlite(source))
    }

    /// Records that `source`, whose facts are current, is now seen as `stamp`.
    ///
    /// # Errors
    /// If a write fails.
    pub fn restamp(&mut self, source: &str, stamp: &[u8]) -> Result<(), StoreError> {
        self.transaction
            .prepare_cached("UPDATE sources SET stamp = ?2 WHERE path = ?1")
            .and_then(|mut update| update.execute(params![source, stamp]))
            .map_err(|source| self.sqlite(source))?;
        Ok(())
    }

    fn source_id(
        &self,
        source: &str,
        digest: &[u8],
        stamp: &[u8],
        facts: usize,
    ) -> Result<i64, StoreError> {
        self.transaction
            .prepare_cached(
                "INSERT INTO sources (path, digest, stamp, facts) VALUES (?1, ?2, ?3, ?4)
                 ON CONFLICT (path) DO UPDATE
                 SET digest = excluded.digest, stamp = excluded.stamp, facts = excluded.facts
                 RETURNING id",
            )
            .and_then(|mut upsert| {
                upsert.query_row(
                    params![
                        source,
                        digest,
                        stamp,
                        i64::try_from(facts).unwrap_or(i64::MAX)
                    ],
                    |row| row.get(0),
                )
            })
            .map_err(|source| self.sqlite(source))
    }

    fn delete_facts(&mut self, id: i64) -> Result<(), StoreError> {
        for relation in self.relations.keys() {
            let deleted = self
                .transaction
                .prepare_cached(&format!(
                    "DELETE FROM {} WHERE source = ?1",
                    table(relation)
                ))
                .and_then(|mut delete| delete.execute([id]))
                .map_err(|source| StoreError::Sqlite {
                    path: self.path.to_path_buf(),
                    source,
                })?;
            if deleted > 0 {
                self.touched.insert(relation.clone());
            }
        }
        Ok(())
    }

    /// Samples the statistics SQLite chooses an index with, for the relations written to:
    /// without them it guesses, and a lookup can scan thousands of rows.
    ///
    /// Only the per-index averages are kept (`sqlite_stat1`): with per-value samples
    /// (`sqlite_stat4`) SQLite plans every statement again each time a value is bound to
    /// it, which is most of a lookup's cost.
    fn analyze(&self) -> Result<(), StoreError> {
        if self.touched.is_empty() {
            return Ok(());
        }
        let mut sql = String::from("PRAGMA analysis_limit = 1000;");
        for relation in &self.touched {
            let _ = write!(sql, "ANALYZE {};", table(relation));
        }
        self.transaction
            .execute_batch(&sql)
            .map_err(|source| self.sqlite(source))?;
        let has_stat4: bool = self
            .transaction
            .query_row(
                "SELECT count(*) > 0 FROM sqlite_master WHERE name = 'sqlite_stat4'",
                [],
                |row| row.get(0),
            )
            .map_err(|source| self.sqlite(source))?;
        if has_stat4 {
            self.transaction
                .execute_batch("DELETE FROM sqlite_stat4;")
                .map_err(|source| self.sqlite(source))?;
        }
        Ok(())
    }

    /// Counts again the rows of the relations written to: about, as their tables' largest
    /// row id, which is cheap and good enough to plan with.
    fn count_rows(&mut self) -> Result<(), StoreError> {
        for relation in std::mem::take(&mut self.touched) {
            let rows: Option<i64> = self
                .transaction
                .query_row(
                    &format!("SELECT max(rowid) FROM {}", table(&relation)),
                    [],
                    |row| row.get(0),
                )
                .map_err(|source| self.sqlite(source))?;
            if let Some(known) = self.relations.get_mut(&relation) {
                known.rows = usize::try_from(rows.unwrap_or(0)).unwrap_or(0);
            }
        }
        Ok(())
    }

    fn ensure_relation(&mut self, relation: &str, arity: usize) -> Result<(), StoreError> {
        match self.relations.get(relation) {
            Some(known) if known.arity == arity => return Ok(()),
            Some(known) => {
                return Err(StoreError::Arity {
                    relation: relation.to_owned(),
                    expected: known.arity,
                    found: arity,
                });
            }
            None => {}
        }
        let columns: Vec<String> = (0..arity).map(|i| format!("c{i}")).collect();
        let mut sql = format!(
            "CREATE TABLE {} (source INTEGER NOT NULL, {});
             CREATE INDEX {} ON {} (source);",
            table(relation),
            columns.join(", "),
            quoted(&format!("i:{relation}:source")),
            table(relation),
        );
        // The first two columns together, so a lookup of both matches one index on both
        // (and one of the first, on its prefix); then each other column alone.
        let first = columns
            .iter()
            .take(2)
            .cloned()
            .collect::<Vec<_>>()
            .join(", ");
        let _ = write!(
            sql,
            "CREATE INDEX {} ON {} ({first});",
            quoted(&format!("i:{relation}:c0")),
            table(relation),
        );
        for column in columns.iter().skip(1) {
            let _ = write!(
                sql,
                "CREATE INDEX {} ON {} ({column});",
                quoted(&format!("i:{relation}:{column}")),
                table(relation),
            );
        }
        self.transaction
            .execute_batch(&sql)
            .map_err(|source| self.sqlite(source))?;
        self.transaction
            .execute(
                "INSERT INTO relations (name, arity) VALUES (?1, ?2)",
                params![relation, i64::try_from(arity).unwrap_or(i64::MAX)],
            )
            .map_err(|source| self.sqlite(source))?;
        self.relations
            .insert(relation.to_owned(), Relation { arity, rows: 0 });
        Ok(())
    }

    fn sqlite(&self, source: rusqlite::Error) -> StoreError {
        StoreError::Sqlite {
            path: self.path.to_path_buf(),
            source,
        }
    }
}

/// A relation's table.
fn table(relation: &str) -> String {
    quoted(&format!("r:{relation}"))
}

/// `name` as an SQL identifier.
fn quoted(name: &str) -> String {
    format!("\"{}\"", name.replace('"', "\"\""))
}

fn sql_value(value: &FactValue) -> rusqlite::types::Value {
    match value {
        FactValue::Str(text) => rusqlite::types::Value::Text(text.to_string()),
        FactValue::Int(number) => rusqlite::types::Value::Integer(*number),
    }
}

fn schema_version(connection: &Connection) -> rusqlite::Result<Option<i64>> {
    let has_meta: bool = connection.query_row(
        "SELECT count(*) > 0 FROM sqlite_master WHERE type = 'table' AND name = 'meta'",
        [],
        |row| row.get(0),
    )?;
    if !has_meta {
        return Ok(None);
    }
    connection
        .query_row("SELECT value FROM meta WHERE key = 'version'", [], |row| {
            row.get(0)
        })
        .optional()
}

fn create_schema(connection: &Connection) -> rusqlite::Result<()> {
    connection.execute_batch(&format!(
        "CREATE TABLE meta (key TEXT PRIMARY KEY, value);
         INSERT INTO meta VALUES ('version', {VERSION});
         CREATE TABLE sources (id INTEGER PRIMARY KEY, path TEXT NOT NULL UNIQUE, digest BLOB NOT NULL,
                               stamp BLOB NOT NULL, facts INTEGER NOT NULL);
         CREATE TABLE relations (name TEXT PRIMARY KEY, arity INTEGER NOT NULL);"
    ))
}

fn load_relations(connection: &Connection) -> rusqlite::Result<HashMap<String, Relation>> {
    let mut statement = connection.prepare("SELECT name, arity FROM relations")?;
    let names = statement.query_map([], |row| {
        let arity: i64 = row.get(1)?;
        Ok((
            row.get::<_, String>(0)?,
            usize::try_from(arity).unwrap_or(0),
        ))
    })?;
    let mut relations = HashMap::new();
    for name in names {
        let (name, arity) = name?;
        let rows: Option<i64> = connection.query_row(
            &format!("SELECT max(rowid) FROM {}", table(&name)),
            [],
            |row| row.get(0),
        )?;
        let rows = usize::try_from(rows.unwrap_or(0)).unwrap_or(0);
        relations.insert(name, Relation { arity, rows });
    }
    Ok(relations)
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
