//! Changing the facts: one transaction at a time, a source's facts replaced by what
//! differs.

use std::collections::{HashMap, HashSet};
use std::fmt::Write as _;
use std::path::Path;
use std::sync::Arc;

use anvil_graph::{FactSet, FactValue};
use rusqlite::{OptionalExtension, Transaction, params};
use rustc_hash::FxHashMap;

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
    /// as `stamp`: its old facts are gone, and what was kept of them. Only the rows that
    /// differ are written: an edit changes a few of a file's facts, and each row written
    /// is written to every index of its relation.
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
        if existed {
            self.forget_kept_of(id)?;
        }
        for (relation, tuples) in facts.relations() {
            if let Some(first) = tuples.first() {
                let columns: Vec<Column> = first.iter().map(column_of).collect();
                self.ensure_relation(relation, &columns)?;
            }
        }
        // A new source has no rows to read: on a first write, that's every source, and
        // each read would scan tables whose indexes come at the end.
        let relations: Vec<String> = if existed {
            self.relations.keys().cloned().collect()
        } else {
            facts
                .relations()
                .filter(|(_, tuples)| !tuples.is_empty())
                .map(|(relation, _)| relation.to_owned())
                .collect()
        };
        for relation in relations {
            let columns = self.relations[&relation].columns.clone();
            let tuples = facts.get(&relation);
            let mut now = Vec::with_capacity(tuples.len());
            for tuple in tuples {
                now.push(self.encode(&relation, &columns, tuple)?);
            }
            let before = if existed {
                self.rows_with_ids(id, &relation, columns.len())?
            } else {
                Vec::new()
            };
            let changes = differ(before, now);
            if changes.is_empty() {
                continue;
            }
            self.touched.insert(relation.clone());
            self.write_changes(id, &relation, &changes)?;
        }
        Ok(())
    }

    /// The rows the source `id` has of `relation`, as the integers they hold, each with
    /// its row id.
    fn rows_with_ids(
        &self,
        id: i64,
        relation: &str,
        arity: usize,
    ) -> Result<Vec<Stored>, StoreError> {
        let columns: Vec<String> = (0..arity).map(|i| format!("c{i}")).collect();
        let sql = format!(
            "SELECT rowid, {} FROM {} WHERE source = ?1",
            columns.join(", "),
            table(relation)
        );
        let mut select = self
            .transaction
            .prepare_cached(&sql)
            .map_err(|source| self.sqlite(source))?;
        select
            .query_map([id], |row| {
                let values = (1..=arity)
                    .map(|i| row.get(i))
                    .collect::<Result<Vec<i64>, _>>()?;
                Ok(Stored {
                    rowid: row.get(0)?,
                    values,
                })
            })
            .and_then(Iterator::collect)
            .map_err(|source| self.sqlite(source))
    }

    /// Deletes the rows gone from `relation` and inserts the new ones, for the source `id`.
    fn write_changes(&self, id: i64, relation: &str, changes: &Changes) -> Result<(), StoreError> {
        let delete = format!("DELETE FROM {} WHERE rowid = ?1", table(relation));
        for rowid in &changes.gone {
            self.transaction
                .prepare_cached(&delete)
                .and_then(|mut delete| delete.execute([rowid]))
                .map_err(|source| self.sqlite(source))?;
        }
        let Some(first) = changes.new.first() else {
            return Ok(());
        };
        let placeholders = vec!["?"; first.len() + 1].join(", ");
        let insert = format!("INSERT INTO {} VALUES ({placeholders})", table(relation));
        for row in &changes.new {
            let values = std::iter::once(&id).chain(row);
            self.transaction
                .prepare_cached(&insert)
                .and_then(|mut insert| insert.execute(rusqlite::params_from_iter(values)))
                .map_err(|source| self.sqlite(source))?;
        }
        Ok(())
    }

    /// A tuple as the integers its row holds after its source's id.
    fn encode(
        &mut self,
        relation: &str,
        columns: &[Column],
        tuple: &[FactValue],
    ) -> Result<Vec<i64>, StoreError> {
        if tuple.len() != columns.len() || tuple.iter().map(column_of).ne(columns.iter().copied()) {
            return Err(StoreError::Columns {
                relation: relation.to_owned(),
                expected: schema::codes(columns),
                found: schema::codes(&tuple.iter().map(column_of).collect::<Vec<_>>()),
            });
        }
        let mut row = Vec::with_capacity(tuple.len());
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

    /// Forgets what was kept of the facts of the source `id`.
    fn forget_kept_of(&self, id: i64) -> Result<(), StoreError> {
        self.transaction
            .prepare_cached("DELETE FROM kept WHERE source = ?1")
            .and_then(|mut delete| delete.execute([id]))
            .map_err(|source| self.sqlite(source))?;
        Ok(())
    }

    /// Deletes the facts of the source `id`, and what was kept of them.
    fn delete_facts(&mut self, id: i64) -> Result<(), StoreError> {
        self.forget_kept_of(id)?;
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

/// A source's row of a relation as the database holds it: its id, and the integers it
/// holds after its source's id.
struct Stored {
    rowid: i64,
    values: Vec<i64>,
}

/// What changes a source's rows of a relation into its rows now.
#[derive(Debug, Default, PartialEq, Eq)]
struct Changes {
    /// The ids of the rows gone, in order.
    gone: Vec<i64>,
    /// The rows new, in the order they are now.
    new: Vec<Vec<i64>>,
}

impl Changes {
    fn is_empty(&self) -> bool {
        self.gone.is_empty() && self.new.is_empty()
    }
}

/// What changes `before`, a source's rows of a relation, into `now`: each row there as
/// many times as it's there now is kept.
fn differ(before: Vec<Stored>, now: Vec<Vec<i64>>) -> Changes {
    let mut had: FxHashMap<Vec<i64>, Vec<i64>> = FxHashMap::default();
    for stored in before {
        had.entry(stored.values).or_default().push(stored.rowid);
    }
    let mut new = Vec::new();
    for row in now {
        if had.get_mut(&row).and_then(Vec::pop).is_none() {
            new.push(row);
        }
    }
    let mut gone: Vec<i64> = had.into_values().flatten().collect();
    gone.sort_unstable();
    Changes { gone, new }
}

/// What column a value goes in.
pub(crate) fn column_of(value: &FactValue) -> Column {
    match value {
        FactValue::Str(_) => Column::Str,
        FactValue::Int(_) => Column::Int,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn stored(rows: &[(i64, &[i64])]) -> Vec<Stored> {
        rows.iter()
            .map(|&(rowid, values)| Stored {
                rowid,
                values: values.to_vec(),
            })
            .collect()
    }

    #[test]
    fn what_differs_is_the_rows_gone_and_the_rows_new() {
        let before = stored(&[(1, &[1, 2]), (2, &[3, 4]), (3, &[5, 6])]);
        let now = vec![vec![7, 8], vec![3, 4], vec![0, 1]];
        assert_eq!(
            differ(before, now),
            Changes {
                gone: vec![1, 3],
                new: vec![vec![7, 8], vec![0, 1]],
            }
        );
        let same = stored(&[(4, &[1]), (5, &[2])]);
        assert!(differ(same, vec![vec![2], vec![1]]).is_empty());
    }

    #[test]
    fn a_row_there_twice_is_kept_as_many_times_as_it_is_there_now() {
        let before = stored(&[(1, &[1]), (2, &[1]), (3, &[1])]);
        assert_eq!(
            differ(before, vec![vec![1], vec![1]]),
            Changes {
                gone: vec![1],
                new: vec![],
            }
        );
        let before = stored(&[(1, &[1])]);
        assert_eq!(
            differ(before, vec![vec![1], vec![1]]),
            Changes {
                gone: vec![],
                new: vec![vec![1]],
            }
        );
    }
}
