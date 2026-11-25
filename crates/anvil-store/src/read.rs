//! Reading facts as datafox asks for them: a request's bound values become a `WHERE`, and
//! its rows go down a bounded channel as SQLite steps through them, so a reader holds a
//! batch of rows, not a relation.

use std::collections::HashMap;
use std::fmt::Write as _;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, PoisonError};

use async_trait::async_trait;
use datafox::{
    FactEstimate, FactRequest, FactRequestMode, FactTuple, Storage, TaggedTupleStream, TupleStream,
    Value,
};
use rusqlite::types::{ToSqlOutput, ValueRef};
use rusqlite::{Connection, OpenFlags};
use tokio::sync::mpsc;

use crate::{Relations, table};

/// How many rows wait in a stream for the evaluation to take them.
const STREAM_BUFFER: usize = 1024;

/// Read-only connections, opened as needed and kept: an evaluation keeps one per clause it
/// is in the middle of.
pub(crate) struct Pool {
    path: PathBuf,
    idle: Mutex<Vec<Connection>>,
}

impl Pool {
    pub(crate) fn new(path: PathBuf) -> Self {
        Self {
            path,
            idle: Mutex::new(Vec::new()),
        }
    }

    fn take(&self) -> rusqlite::Result<Connection> {
        if let Some(connection) = self
            .idle
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .pop()
        {
            return Ok(connection);
        }
        let connection = Connection::open_with_flags(
            &self.path,
            OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX,
        )?;
        connection.execute_batch("PRAGMA cache_size = -65536; PRAGMA mmap_size = 268435456;")?;
        connection.set_prepared_statement_cache_capacity(256);
        Ok(connection)
    }

    fn give(&self, connection: Connection) {
        self.idle
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(connection);
    }
}

/// The database, as datafox reads it.
#[derive(Clone)]
pub struct Reader {
    pool: Arc<Pool>,
    relations: Relations,
}

impl Reader {
    pub(crate) fn new(pool: Arc<Pool>, relations: Relations) -> Self {
        Self { pool, relations }
    }

    /// Whether the database has `relation`.
    #[must_use]
    pub fn has(&self, relation: &str) -> bool {
        self.relations
            .read()
            .unwrap_or_else(PoisonError::into_inner)
            .contains_key(relation)
    }

    /// Every row of `relation` that matches `pattern` (a value per column, or none for
    /// any), read now, on this thread: for what needs a relation's rows at once, not a
    /// query's.
    ///
    /// # Errors
    /// If the database can't be read.
    pub fn rows(
        &self,
        relation: &str,
        pattern: &[Option<Value>],
    ) -> datafox::Result<Vec<FactTuple>> {
        let Some(arity) = self.arity(relation) else {
            return Ok(Vec::new());
        };
        let request = FactRequest::matching(relation, pattern.to_vec());
        let connection = self.pool.take().map_err(|err| storage_error(&err))?;
        let mut rows = Vec::new();
        let mut shapes = Shapes::default();
        let sql = shapes.sql(&request, arity);
        let answered = answer(&connection, &request, sql, arity, &mut |tuple| {
            rows.push(tuple);
            Flow::Continue
        });
        self.pool.give(connection);
        answered?;
        Ok(rows)
    }

    /// How many columns `relation` has, if the database has it.
    #[must_use]
    pub fn arity(&self, relation: &str) -> Option<usize> {
        self.relations
            .read()
            .unwrap_or_else(PoisonError::into_inner)
            .get(relation)
            .map(|relation| relation.arity)
    }

    /// Streams the rows of `requests` into `tx`, each with its request's index, on a
    /// blocking thread with a connection of its own.
    fn stream(
        &self,
        requests: Vec<FactRequest>,
        tx: mpsc::Sender<datafox::Result<(usize, FactTuple)>>,
    ) {
        let pool = Arc::clone(&self.pool);
        let arities: HashMap<String, usize> = {
            let relations = self
                .relations
                .read()
                .unwrap_or_else(PoisonError::into_inner);
            requests
                .iter()
                .filter_map(|request| {
                    relations
                        .get(&request.predicate)
                        .map(|relation| (request.predicate.clone(), relation.arity))
                })
                .collect()
        };
        tokio::task::spawn_blocking(move || {
            let connection = match pool.take() {
                Ok(connection) => connection,
                Err(err) => {
                    let _ = tx.blocking_send(Err(storage_error(&err)));
                    return;
                }
            };
            let mut shapes = Shapes::default();
            for (index, request) in requests.iter().enumerate() {
                // A relation the database doesn't have has no facts.
                let Some(&arity) = arities.get(&request.predicate) else {
                    continue;
                };
                let sql = shapes.sql(request, arity);
                let mut send = |tuple| match tx.blocking_send(Ok((index, tuple))) {
                    Ok(()) => Flow::Continue,
                    Err(_) => Flow::Stop,
                };
                match answer(&connection, request, sql, arity, &mut send) {
                    Ok(Flow::Continue) => {}
                    Ok(Flow::Stop) => break,
                    Err(err) => {
                        let _ = tx.blocking_send(Err(err));
                        break;
                    }
                }
            }
            pool.give(connection);
        });
    }
}

enum Flow {
    Continue,
    /// The evaluation stopped listening.
    Stop,
}

/// The SQL of each shape of request a batch has: which relation, which columns are
/// bound or equal, how many rows. A batch's requests mostly share one.
#[derive(Default)]
struct Shapes {
    last: Option<(Shape, String)>,
}

#[derive(PartialEq, Eq)]
struct Shape {
    predicate: String,
    bound: Vec<bool>,
    equal: Vec<Vec<usize>>,
    limit: Option<usize>,
}

impl Shapes {
    fn sql(&mut self, request: &FactRequest, arity: usize) -> &str {
        let shape = Shape {
            predicate: request.predicate.clone(),
            bound: request
                .pattern
                .iter()
                .map(|v| !matches!(v, datafox::PatternValue::Any))
                .collect(),
            equal: request.hints.equality_groups.clone(),
            limit: limit(request),
        };
        let reuse = self.last.as_ref().is_some_and(|(last, _)| *last == shape);
        if !reuse {
            let sql = query(request, &shape.bound, arity);
            self.last = Some((shape, sql));
        }
        self.last.as_ref().map_or("", |(_, sql)| sql.as_str())
    }
}

fn limit(request: &FactRequest) -> Option<usize> {
    match request.mode {
        FactRequestMode::Tuples => request.hints.limit,
        FactRequestMode::Exists => Some(1),
    }
}

/// Hands the rows `request` asks for, by the query `sql`, to `sink`, until it says stop.
fn answer(
    connection: &Connection,
    request: &FactRequest,
    sql: &str,
    arity: usize,
    sink: &mut dyn FnMut(FactTuple) -> Flow,
) -> datafox::Result<Flow> {
    if request.pattern.len() != arity {
        return Err(datafox::Error::ArityMismatch {
            predicate: request.predicate.clone(),
            expected: arity,
            found: request.pattern.len(),
        });
    }
    let mut statement = connection
        .prepare_cached(sql)
        .map_err(|err| storage_error(&err))?;
    let values = request.pattern.iter().filter_map(|value| match value {
        datafox::PatternValue::Exact(Value::String(text)) => {
            Some(ToSqlOutput::Borrowed(ValueRef::Text(text.as_bytes())))
        }
        datafox::PatternValue::Exact(Value::Integer(number)) => {
            Some(ToSqlOutput::Borrowed(ValueRef::Integer(*number)))
        }
        datafox::PatternValue::Any => None,
    });
    let mut rows = statement
        .query(rusqlite::params_from_iter(values))
        .map_err(|err| storage_error(&err))?;
    while let Some(row) = rows.next().map_err(|err| storage_error(&err))? {
        let mut tuple = Vec::with_capacity(arity);
        for column in 0..arity {
            tuple.push(
                match row.get_ref(column).map_err(|err| storage_error(&err))? {
                    ValueRef::Integer(number) => Value::integer(number),
                    ValueRef::Text(text) => Value::string(String::from_utf8_lossy(text).as_ref()),
                    ValueRef::Real(number) => Value::string(number.to_string()),
                    ValueRef::Null | ValueRef::Blob(_) => Value::string(""),
                },
            );
        }
        if let Flow::Stop = sink(tuple) {
            return Ok(Flow::Stop);
        }
    }
    Ok(Flow::Continue)
}

/// The query a request is: its bound columns are parameters, in order.
fn query(request: &FactRequest, bound: &[bool], arity: usize) -> String {
    let columns: Vec<String> = (0..arity).map(|i| format!("c{i}")).collect();
    let mut conditions = Vec::new();
    let mut parameters = 0;
    for (column, bound) in bound.iter().enumerate() {
        if *bound {
            parameters += 1;
            conditions.push(format!("c{column} = ?{parameters}"));
        }
    }
    // A variable that appears twice in the atom: its columns are equal.
    for group in &request.hints.equality_groups {
        for pair in group.windows(2) {
            conditions.push(format!("c{} = c{}", pair[0], pair[1]));
        }
    }
    let mut sql = format!(
        "SELECT {} FROM {}",
        columns.join(", "),
        table(&request.predicate)
    );
    if !conditions.is_empty() {
        sql.push_str(" WHERE ");
        sql.push_str(&conditions.join(" AND "));
    }
    if let Some(limit) = limit(request) {
        let _ = write!(sql, " LIMIT {limit}");
    }
    sql
}

fn storage_error(err: &rusqlite::Error) -> datafox::Error {
    datafox::Error::InvalidProgram {
        message: format!("reading facts: {err}"),
    }
}

/// How much of a relation one bound column keeps, to plan with: a guess, but one that puts
/// a clause with a constant before a scan.
const SELECTIVITY: usize = 64;

#[async_trait]
impl Storage for Reader {
    fn estimate_matches(&self, predicate: &str, pattern: &[Option<Value>]) -> Option<FactEstimate> {
        let relations = self
            .relations
            .read()
            .unwrap_or_else(PoisonError::into_inner);
        let Some(relation) = relations.get(predicate) else {
            return Some(FactEstimate::exact(0));
        };
        let bound =
            u32::try_from(pattern.iter().filter(|v| v.is_some()).count()).unwrap_or(u32::MAX);
        let kept = SELECTIVITY.saturating_pow(bound).max(1);
        Some(FactEstimate::upper_bound(
            (relation.rows / kept).max(usize::from(relation.rows > 0)),
        ))
    }

    async fn get_facts(&self, request: FactRequest) -> datafox::Result<TupleStream> {
        let (tx, mut tagged) = mpsc::channel(STREAM_BUFFER);
        self.stream(vec![request], tx);
        let (untag, rx) = mpsc::channel(STREAM_BUFFER);
        tokio::spawn(async move {
            while let Some(row) = tagged.recv().await {
                if untag.send(row.map(|(_, tuple)| tuple)).await.is_err() {
                    return;
                }
            }
        });
        Ok(rx)
    }

    async fn get_facts_many(
        &self,
        requests: Vec<FactRequest>,
    ) -> datafox::Result<TaggedTupleStream> {
        let (tx, rx) = mpsc::channel(STREAM_BUFFER);
        self.stream(requests, tx);
        Ok(rx)
    }
}
