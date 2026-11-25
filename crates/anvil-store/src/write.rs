//! Changing the facts: one transaction at a time, a source's facts replaced whole.

use std::collections::{HashMap, HashSet};
use std::fmt::Write as _;
use std::path::Path;
use std::sync::Arc;

use anvil_graph::{FactSet, FactValue};
use rusqlite::{OptionalExtension, Transaction, params};

use crate::StoreError;
use crate::schema::{self, Column, Relation, table};

/// One transaction's changes.
pub struct Writer<'t> {
    pub(crate) path: &'t Path,
    pub(crate) transaction: &'t Transaction<'t>,
    pub(crate) relations: &'t mut HashMap<String, Relation>,
    /// The relations written to, whose row counts and statistics change.
    pub(crate) touched: HashSet<String>,
    /// The relations created here: indexed once their rows are in, which is faster than
    /// keeping indexes up to date row by row.
    pub(crate) created: Vec<String>,
    /// Each string's id, as this transaction knows it.
    pub(crate) strings: HashMap<Arc<str>, i64>,
}

impl Writer<'_> {
    /// Makes `facts` the facts of `source`, computed from what `digest` identifies, seen
    /// as `stamp`: its old facts are gone.
    ///
    /// # Errors
    /// If a relation has other columns in the database, or a write fails.
    pub fn replace(
        &mut self,
        source: &str,
        digest: &[u8],
        stamp: &[u8],
        facts: &FactSet,
    ) -> Result<(), StoreError> {
        let (id, existed) = self.source_id(source, digest, stamp, facts.len())?;
        // A new source has no facts to delete: on a first write, that's every source, and
        // each delete would scan tables whose indexes come at the end.
        if existed {
            self.delete_facts(id)?;
        }
        for (relation, tuples) in facts.relations() {
            let Some(first) = tuples.first() else {
                continue;
            };
            let columns: Vec<Column> = first.iter().map(column_of).collect();
            self.ensure_relation(relation, &columns)?;
            self.touched.insert(relation.to_owned());
            let placeholders = vec!["?"; columns.len() + 1].join(", ");
            let sql = format!("INSERT INTO {} VALUES ({placeholders})", table(relation));
            for tuple in tuples {
                let row = self.encode(relation, &columns, id, tuple)?;
                self.transaction
                    .prepare_cached(&sql)
                    .and_then(|mut insert| insert.execute(rusqlite::params_from_iter(row)))
                    .map_err(|source| self.sqlite(source))?;
            }
        }
        Ok(())
    }

    /// A tuple as the integers its row holds, after its source's id.
    fn encode(
        &mut self,
        relation: &str,
        columns: &[Column],
        source: i64,
        tuple: &[FactValue],
    ) -> Result<Vec<i64>, StoreError> {
        if tuple.len() != columns.len() || tuple.iter().map(column_of).ne(columns.iter().copied()) {
            return Err(StoreError::Columns {
                relation: relation.to_owned(),
                expected: schema::codes(columns),
                found: schema::codes(&tuple.iter().map(column_of).collect::<Vec<_>>()),
            });
        }
        let mut row = Vec::with_capacity(tuple.len() + 1);
        row.push(source);
        for value in tuple {
            row.push(match value {
                FactValue::Str(text) => self.intern(text)?,
                FactValue::Int(number) => *number,
            });
        }
        Ok(row)
    }

    /// The id of `text` in `strings`, adding it if it isn't there.
    fn intern(&mut self, text: &Arc<str>) -> Result<i64, StoreError> {
        if let Some(&id) = self.strings.get(text) {
            return Ok(id);
        }
        let known: Option<i64> = self
            .transaction
            .prepare_cached("SELECT id FROM strings WHERE text = ?1")
            .and_then(|mut select| {
                select
                    .query_row([text.as_ref()], |row| row.get(0))
                    .optional()
            })
            .map_err(|source| self.sqlite(source))?;
        let id = if let Some(id) = known {
            id
        } else {
            self.transaction
                .prepare_cached("INSERT INTO strings (text) VALUES (?1)")
                .and_then(|mut insert| insert.execute([text.as_ref()]))
                .map_err(|source| self.sqlite(source))?;
            self.transaction.last_insert_rowid()
        };
        self.strings.insert(Arc::clone(text), id);
        Ok(id)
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

    /// Keeps `value` for `source`, under `key`, until its facts are replaced or removed.
    ///
    /// # Errors
    /// If the database has no facts of `source`, or a write fails.
    pub fn keep(&mut self, source: &str, key: &str, value: &[u8]) -> Result<(), StoreError> {
        let id: Option<i64> = self
            .transaction
            .prepare_cached("SELECT id FROM sources WHERE path = ?1")
            .and_then(|mut select| select.query_row([source], |row| row.get(0)).optional())
            .map_err(|source| self.sqlite(source))?;
        let id = id.ok_or_else(|| StoreError::NoSource(source.to_owned()))?;
        self.transaction
            .prepare_cached("INSERT OR REPLACE INTO kept (source, key, value) VALUES (?1, ?2, ?3)")
            .and_then(|mut insert| insert.execute(params![id, key, value]))
            .map_err(|source| self.sqlite(source))?;
        Ok(())
    }

    /// Forgets what's kept under any key but `keys`.
    ///
    /// # Errors
    /// If a write fails.
    pub fn forget_kept_but(&mut self, keys: &[String]) -> Result<(), StoreError> {
        let sql = format!(
            "DELETE FROM kept WHERE key NOT IN ({})",
            vec!["?"; keys.len()].join(", ")
        );
        self.transaction
            .execute(&sql, rusqlite::params_from_iter(keys))
            .map_err(|source| self.sqlite(source))?;
        Ok(())
    }

    /// Every row of `relation`, as this transaction sees it.
    ///
    /// # Errors
    /// If the database can't be read.
    pub fn rows(&self, relation: &str) -> Result<Vec<Vec<FactValue>>, StoreError> {
        self.select(relation, None)
    }

    /// The rows `source` has of `relation`, as this transaction sees them.
    ///
    /// # Errors
    /// If the database can't be read.
    pub fn rows_of(&self, source: &str, relation: &str) -> Result<Vec<Vec<FactValue>>, StoreError> {
        self.select(relation, Some(source))
    }

    fn select(
        &self,
        relation: &str,
        source: Option<&str>,
    ) -> Result<Vec<Vec<FactValue>>, StoreError> {
        let Some(known) = self.relations.get(relation) else {
            return Ok(Vec::new());
        };
        let selected: Vec<String> = known
            .columns
            .iter()
            .enumerate()
            .map(|(i, column)| match column {
                Column::Str => format!("(SELECT text FROM strings WHERE id = r.c{i})"),
                Column::Int => format!("r.c{i}"),
            })
            .collect();
        let mut sql = format!("SELECT {} FROM {} r", selected.join(", "), table(relation));
        if source.is_some() {
            sql.push_str(" WHERE r.source = (SELECT id FROM sources WHERE path = ?1)");
        }
        let mut select = self
            .transaction
            .prepare_cached(&sql)
            .map_err(|source| self.sqlite(source))?;
        let rows = select
            .query_map(rusqlite::params_from_iter(source), |row| {
                (0..known.arity())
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

    /// The database's `key`, as this transaction sees it.
    ///
    /// # Errors
    /// If the database can't be read.
    pub fn meta(&self, key: &str) -> Result<Option<String>, StoreError> {
        self.transaction
            .prepare_cached("SELECT value FROM meta WHERE key = ?1")
            .and_then(|mut select| select.query_row([key], |row| row.get(0)).optional())
            .map_err(|source| self.sqlite(source))
    }

    /// Records `value` as the database's `key`: what its facts were extracted under, beside
    /// each source's content.
    ///
    /// # Errors
    /// If a write fails.
    pub fn set_meta(&mut self, key: &str, value: &str) -> Result<(), StoreError> {
        self.transaction
            .prepare_cached("INSERT OR REPLACE INTO meta (key, value) VALUES (?1, ?2)")
            .and_then(|mut upsert| upsert.execute(params![key, value]))
            .map_err(|source| self.sqlite(source))?;
        Ok(())
    }

    /// The id of `source`, recorded now with its digest, stamp and number of facts, and
    /// whether it was already there.
    fn source_id(
        &self,
        source: &str,
        digest: &[u8],
        stamp: &[u8],
        facts: usize,
    ) -> Result<(i64, bool), StoreError> {
        let facts = i64::try_from(facts).unwrap_or(i64::MAX);
        let known: Option<i64> = self
            .transaction
            .prepare_cached("SELECT id FROM sources WHERE path = ?1")
            .and_then(|mut select| select.query_row([source], |row| row.get(0)).optional())
            .map_err(|source| self.sqlite(source))?;
        if let Some(id) = known {
            self.transaction
                .prepare_cached(
                    "UPDATE sources SET digest = ?2, stamp = ?3, facts = ?4 WHERE id = ?1",
                )
                .and_then(|mut update| update.execute(params![id, digest, stamp, facts]))
                .map_err(|source| self.sqlite(source))?;
            return Ok((id, true));
        }
        self.transaction
            .prepare_cached(
                "INSERT INTO sources (path, digest, stamp, facts) VALUES (?1, ?2, ?3, ?4)",
            )
            .and_then(|mut insert| insert.execute(params![source, digest, stamp, facts]))
            .map_err(|source| self.sqlite(source))?;
        Ok((self.transaction.last_insert_rowid(), false))
    }

    /// Deletes the facts of the source `id`, and what was kept of them.
    fn delete_facts(&mut self, id: i64) -> Result<(), StoreError> {
        self.transaction
            .prepare_cached("DELETE FROM kept WHERE source = ?1")
            .and_then(|mut delete| delete.execute([id]))
            .map_err(|source| self.sqlite(source))?;
        let relations: Vec<String> = self.relations.keys().cloned().collect();
        for relation in relations {
            let deleted = self
                .transaction
                .prepare_cached(&format!(
                    "DELETE FROM {} WHERE source = ?1",
                    table(&relation)
                ))
                .and_then(|mut delete| delete.execute([id]))
                .map_err(|source| self.sqlite(source))?;
            if deleted > 0 {
                self.touched.insert(relation);
            }
        }
        Ok(())
    }

    /// Forgets every source with its facts, and every relation with its columns: what a
    /// database whose facts were extracted otherwise starts again from, as a relation's
    /// columns may be others now.
    ///
    /// # Errors
    /// If a write fails.
    pub fn clear(&mut self) -> Result<(), StoreError> {
        let mut sql = String::new();
        for relation in self.relations.keys() {
            let _ = write!(sql, "DROP TABLE {};", table(relation));
        }
        sql.push_str("DELETE FROM relations; DELETE FROM sources; DELETE FROM kept;");
        self.transaction
            .execute_batch(&sql)
            .map_err(|source| self.sqlite(source))?;
        self.relations.clear();
        self.touched.clear();
        self.created.clear();
        Ok(())
    }

    fn ensure_relation(&mut self, relation: &str, columns: &[Column]) -> Result<(), StoreError> {
        if let Some(known) = self.relations.get(relation) {
            if known.columns == columns {
                return Ok(());
            }
            return Err(StoreError::Columns {
                relation: relation.to_owned(),
                expected: schema::codes(&known.columns),
                found: schema::codes(columns),
            });
        }
        self.transaction
            .execute_batch(&schema::create_table(relation, columns.len()))
            .map_err(|source| self.sqlite(source))?;
        self.transaction
            .execute(
                "INSERT INTO relations (name, columns) VALUES (?1, ?2)",
                params![relation, schema::codes(columns)],
            )
            .map_err(|source| self.sqlite(source))?;
        self.relations.insert(
            relation.to_owned(),
            Relation {
                columns: columns.to_vec(),
                rows: 0,
            },
        );
        self.created.push(relation.to_owned());
        Ok(())
    }

    /// What ends a transaction: indexes for the relations created, then statistics and
    /// row counts for those written to.
    pub(crate) fn finish(&mut self) -> Result<(), StoreError> {
        for relation in std::mem::take(&mut self.created) {
            let arity = self.relations.get(&relation).map_or(0, Relation::arity);
            self.transaction
                .execute_batch(&schema::create_indexes(&relation, arity))
                .map_err(|source| self.sqlite(source))?;
        }
        self.analyze()?;
        for relation in std::mem::take(&mut self.touched) {
            let rows = schema::approximate_rows(self.transaction, &relation)
                .map_err(|source| self.sqlite(source))?;
            if let Some(known) = self.relations.get_mut(&relation) {
                known.rows = rows;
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

    fn sqlite(&self, source: rusqlite::Error) -> StoreError {
        StoreError::Sqlite {
            path: self.path.to_path_buf(),
            source,
        }
    }
}

/// What column a value goes in.
pub(crate) fn column_of(value: &FactValue) -> Column {
    match value {
        FactValue::Str(_) => Column::Str,
        FactValue::Int(_) => Column::Int,
    }
}
