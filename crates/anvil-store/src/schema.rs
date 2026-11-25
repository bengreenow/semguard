//! The database's shape: what a relation's columns hold, and the names of its table and
//! indexes.
//!
//! Strings are stored once, in `strings`, and a relation's string columns hold their ids:
//! a fact's strings are mostly long names that a project repeats in many facts and every
//! index, and a lookup compares integers.

use std::fmt::Write as _;

use rusqlite::Connection;

/// The schema's version, and of what's extracted into it: a database written with another
/// is rebuilt. 5: files parsed as oxlint parses them, and `ts:lint`. 6: `kept`.
pub const VERSION: i64 = 6;

/// What a column of a relation holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Column {
    /// A string's id in `strings`.
    Str,
    Int,
}

impl Column {
    const fn code(self) -> char {
        match self {
            Self::Str => 's',
            Self::Int => 'i',
        }
    }

    fn parse(code: char) -> Option<Self> {
        match code {
            's' => Some(Self::Str),
            'i' => Some(Self::Int),
            _ => None,
        }
    }
}

/// A relation the database has: its columns, and about how many rows it has, to plan
/// queries with.
#[derive(Debug, Clone)]
pub struct Relation {
    pub columns: Vec<Column>,
    pub rows: usize,
}

impl Relation {
    pub fn arity(&self) -> usize {
        self.columns.len()
    }
}

/// A relation's table.
pub fn table(relation: &str) -> String {
    quoted(&format!("r:{relation}"))
}

/// `name` as an SQL identifier.
pub fn quoted(name: &str) -> String {
    format!("\"{}\"", name.replace('"', "\"\""))
}

/// The columns' codes, as `relations` keeps them.
pub fn codes(columns: &[Column]) -> String {
    columns.iter().map(|column| column.code()).collect()
}

/// The statements that create a relation's table.
pub fn create_table(relation: &str, arity: usize) -> String {
    let columns: Vec<String> = (0..arity).map(|i| format!("c{i} INTEGER")).collect();
    format!(
        "CREATE TABLE {} (source INTEGER NOT NULL, {});",
        table(relation),
        columns.join(", ")
    )
}

/// The statements that index a relation: by source, so a source's facts are replaced
/// fast; by its first two columns together, so a lookup of both matches one index on
/// both (and a lookup of the first, its prefix); by each other column alone.
pub fn create_indexes(relation: &str, arity: usize) -> String {
    let index = |suffix: &str| quoted(&format!("i:{relation}:{suffix}"));
    let mut sql = format!(
        "CREATE INDEX {} ON {} (source);",
        index("source"),
        table(relation)
    );
    let first: Vec<String> = (0..arity.min(2)).map(|i| format!("c{i}")).collect();
    if !first.is_empty() {
        let _ = write!(
            sql,
            "CREATE INDEX {} ON {} ({});",
            index("c0"),
            table(relation),
            first.join(", ")
        );
    }
    for column in 1..arity {
        let _ = write!(
            sql,
            "CREATE INDEX {} ON {} (c{column});",
            index(&format!("c{column}")),
            table(relation)
        );
    }
    sql
}

pub fn version(connection: &Connection) -> rusqlite::Result<Option<i64>> {
    let has_meta: bool = connection.query_row(
        "SELECT count(*) > 0 FROM sqlite_master WHERE type = 'table' AND name = 'meta'",
        [],
        |row| row.get(0),
    )?;
    if !has_meta {
        return Ok(None);
    }
    let mut statement = connection.prepare("SELECT value FROM meta WHERE key = 'version'")?;
    let mut rows = statement.query([])?;
    rows.next()?.map(|row| row.get(0)).transpose()
}

pub fn create(connection: &Connection) -> rusqlite::Result<()> {
    connection.execute_batch(&format!(
        "CREATE TABLE meta (key TEXT PRIMARY KEY, value);
         INSERT INTO meta VALUES ('version', {VERSION});
         CREATE TABLE sources (id INTEGER PRIMARY KEY, path TEXT NOT NULL UNIQUE,
                               digest BLOB NOT NULL, stamp BLOB NOT NULL, facts INTEGER NOT NULL);
         CREATE TABLE strings (id INTEGER PRIMARY KEY, text TEXT NOT NULL UNIQUE);
         CREATE TABLE relations (name TEXT PRIMARY KEY, columns TEXT NOT NULL);
         CREATE TABLE kept (source INTEGER NOT NULL, key TEXT NOT NULL, value BLOB NOT NULL,
                            PRIMARY KEY (source, key)) WITHOUT ROWID;"
    ))
}

/// Every relation the database has, with about how many rows each has.
pub fn relations(
    connection: &Connection,
) -> rusqlite::Result<std::collections::HashMap<String, Relation>> {
    let mut statement = connection.prepare("SELECT name, columns FROM relations")?;
    let named: Vec<(String, String)> = statement
        .query_map([], |row| Ok((row.get(0)?, row.get(1)?)))?
        .collect::<rusqlite::Result<_>>()?;
    let mut relations = std::collections::HashMap::new();
    for (name, codes) in named {
        let columns = codes.chars().filter_map(Column::parse).collect();
        let rows = approximate_rows(connection, &name)?;
        relations.insert(name, Relation { columns, rows });
    }
    Ok(relations)
}

/// About how many rows a relation has: its table's largest row id, which is cheap and
/// good enough to plan with.
pub fn approximate_rows(connection: &Connection, relation: &str) -> rusqlite::Result<usize> {
    let rows: Option<i64> = connection.query_row(
        &format!("SELECT max(rowid) FROM {}", table(relation)),
        [],
        |row| row.get(0),
    )?;
    Ok(usize::try_from(rows.unwrap_or(0)).unwrap_or(0))
}
