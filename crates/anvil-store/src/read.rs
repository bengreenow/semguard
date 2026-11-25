//! Reading facts as datafox asks for them: a request's bound values become a `WHERE`, and
//! its rows go down a bounded channel as SQLite steps through them, so a reader holds a
//! batch of rows, not a relation.

use std::collections::HashMap;
use std::fmt::Write as _;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, PoisonError};

use async_trait::async_trait;
use datafox::{
    FactEstimate, FactRequest, FactRequestMode, FactTuple, PatternValue, Storage,
    TaggedTupleStream, TupleStream, Value,
};
use rusqlite::{Connection, OpenFlags};
use rustc_hash::FxHashMap;
use tokio::sync::mpsc;

use crate::Relations;
use crate::schema::{Column, table};

/// How many rows wait in a stream for the evaluation to take them.
const STREAM_BUFFER: usize = 1024;

/// How much of a relation one bound column keeps, to plan with: a guess, but one that puts
/// a clause with a constant before a scan.
const SELECTIVITY: usize = 64;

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

/// The strings a reader has looked up, both ways. A string's id never changes (`strings`
/// only grows), so what's known stays true; an id not found isn't remembered, as a later
/// write may add it.
#[derive(Default)]
struct Strings {
    text: FxHashMap<i64, Arc<str>>,
    id: FxHashMap<Arc<str>, i64>,
}

/// How many strings a reader remembers before it forgets them all and starts again.
const STRINGS_KEPT: usize = 1 << 20;

impl Strings {
    fn remember(&mut self, id: i64, text: Arc<str>) {
        if self.text.len() >= STRINGS_KEPT {
            self.text.clear();
            self.id.clear();
        }
        self.id.insert(Arc::clone(&text), id);
        self.text.insert(id, text);
    }
}

/// The database, as datafox reads it.
#[derive(Clone)]
pub struct Reader {
    pool: Arc<Pool>,
    relations: Relations,
    strings: Arc<Mutex<Strings>>,
}

impl Reader {
    pub(crate) fn new(pool: Arc<Pool>, relations: Relations) -> Self {
        Self {
            pool,
            relations,
            strings: Arc::default(),
        }
    }

    /// Whether the database has `relation`.
    #[must_use]
    pub fn has(&self, relation: &str) -> bool {
        self.columns(relation).is_some()
    }

    /// How many columns `relation` has, if the database has it.
    #[must_use]
    pub fn arity(&self, relation: &str) -> Option<usize> {
        self.columns(relation).map(|columns| columns.len())
    }

    fn columns(&self, relation: &str) -> Option<Vec<Column>> {
        self.relations
            .read()
            .unwrap_or_else(PoisonError::into_inner)
            .get(relation)
            .map(|relation| relation.columns.clone())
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
        let Some(columns) = self.columns(relation) else {
            return Ok(Vec::new());
        };
        let request = FactRequest::matching(relation, pattern.to_vec());
        let connection = self.pool.take().map_err(|err| storage_error(&err))?;
        let mut rows = Vec::new();
        let mut shapes = Shapes::default();
        let sql = shapes.sql(&request, &columns);
        let answered = answer(
            &connection,
            &self.strings,
            &request,
            sql,
            &columns,
            &mut |tuple| {
                rows.push(tuple);
                Flow::Continue
            },
        );
        self.pool.give(connection);
        answered?;
        Ok(rows)
    }

    /// Streams the rows of `requests` into `tx`, each with its request's index, on a
    /// blocking thread with a connection of its own.
    fn stream(
        &self,
        requests: Vec<FactRequest>,
        tx: mpsc::Sender<datafox::Result<(usize, FactTuple)>>,
    ) {
        let pool = Arc::clone(&self.pool);
        let strings = Arc::clone(&self.strings);
        let columns: HashMap<String, Vec<Column>> = {
            let relations = self
                .relations
                .read()
                .unwrap_or_else(PoisonError::into_inner);
            requests
                .iter()
                .filter_map(|request| {
                    relations
                        .get(&request.predicate)
                        .map(|relation| (request.predicate.clone(), relation.columns.clone()))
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
            // One read for the batch: SQLite looks at the file as each read starts, and a
            // query outside a transaction is a read of its own. It's rolled back (nothing
            // was written) when dropped, before the connection is given back.
            match connection.unchecked_transaction() {
                Ok(read) => answer_all(&read, &strings, &requests, &columns, &tx),
                Err(err) => {
                    let _ = tx.blocking_send(Err(storage_error(&err)));
                }
            }
            pool.give(connection);
        });
    }
}

/// Sends the rows of each of `requests` into `tx`, with its index, until the evaluation
/// stops listening or a query fails.
fn answer_all(
    connection: &Connection,
    strings: &Mutex<Strings>,
    requests: &[FactRequest],
    columns: &HashMap<String, Vec<Column>>,
    tx: &mpsc::Sender<datafox::Result<(usize, FactTuple)>>,
) {
    let mut shapes = Shapes::default();
    for (index, request) in requests.iter().enumerate() {
        // A relation the database doesn't have has no facts.
        let Some(columns) = columns.get(&request.predicate) else {
            continue;
        };
        let sql = shapes.sql(request, columns);
        let mut send = |tuple| match tx.blocking_send(Ok((index, tuple))) {
            Ok(()) => Flow::Continue,
            Err(_) => Flow::Stop,
        };
        match answer(connection, strings, request, sql, columns, &mut send) {
            Ok(Flow::Continue) => {}
            Ok(Flow::Stop) => break,
            Err(err) => {
                let _ = tx.blocking_send(Err(err));
                break;
            }
        }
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
    fn sql(&mut self, request: &FactRequest, columns: &[Column]) -> &str {
        let shape = Shape {
            predicate: request.predicate.clone(),
            bound: request
                .pattern
                .iter()
                .map(|v| !matches!(v, PatternValue::Any))
                .collect(),
            equal: request.hints.equality_groups.clone(),
            limit: limit(request),
        };
        let reuse = self.last.as_ref().is_some_and(|(last, _)| *last == shape);
        if !reuse {
            let sql = query(&shape, columns);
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

/// Whether `value` can be in a column holding `column`.
fn fits(value: &Value, column: Column) -> bool {
    matches!(
        (value, column),
        (Value::String(_), Column::Str) | (Value::Integer(_), Column::Int)
    )
}

/// The id of `text`, if the database has it.
fn string_id(
    connection: &Connection,
    strings: &Mutex<Strings>,
    text: &Arc<str>,
) -> datafox::Result<Option<i64>> {
    if let Some(&id) = lock(strings).id.get(text) {
        return Ok(Some(id));
    }
    let found: Option<i64> = connection
        .prepare_cached("SELECT id FROM strings WHERE text = ?1")
        .and_then(|mut select| {
            let mut rows = select.query([text.as_ref()])?;
            rows.next()?.map(|row| row.get(0)).transpose()
        })
        .map_err(|err| storage_error(&err))?;
    if let Some(id) = found {
        lock(strings).remember(id, Arc::clone(text));
    }
    Ok(found)
}

/// The text of the string `id`.
fn string_text(
    connection: &Connection,
    strings: &Mutex<Strings>,
    id: i64,
) -> datafox::Result<Arc<str>> {
    if let Some(text) = lock(strings).text.get(&id) {
        return Ok(Arc::clone(text));
    }
    let text: String = connection
        .prepare_cached("SELECT text FROM strings WHERE id = ?1")
        .and_then(|mut select| select.query_row([id], |row| row.get(0)))
        .map_err(|err| storage_error(&err))?;
    let text: Arc<str> = Arc::from(text);
    lock(strings).remember(id, Arc::clone(&text));
    Ok(text)
}

/// A row's values: its `numbers`, each string column's the text of a string id, those known
/// looked up under one lock.
fn values(
    connection: &Connection,
    strings: &Mutex<Strings>,
    numbers: &[i64],
    columns: &[Column],
) -> datafox::Result<FactTuple> {
    let known: Vec<Option<Value>> = {
        let strings = lock(strings);
        numbers
            .iter()
            .zip(columns)
            .map(|(&number, column)| match column {
                Column::Int => Some(Value::integer(number)),
                Column::Str => strings.text.get(&number).cloned().map(Value::String),
            })
            .collect()
    };
    known
        .into_iter()
        .zip(numbers)
        .map(|(value, &number)| match value {
            Some(value) => Ok(value),
            None => string_text(connection, strings, number).map(Value::String),
        })
        .collect()
}

fn lock(strings: &Mutex<Strings>) -> std::sync::MutexGuard<'_, Strings> {
    strings.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Hands the rows `request` asks for, by the query `sql`, to `sink`, until it says stop.
fn answer(
    connection: &Connection,
    strings: &Mutex<Strings>,
    request: &FactRequest,
    sql: &str,
    columns: &[Column],
    sink: &mut dyn FnMut(FactTuple) -> Flow,
) -> datafox::Result<Flow> {
    if request.pattern.len() != columns.len() {
        return Err(datafox::Error::ArityMismatch {
            predicate: request.predicate.clone(),
            expected: columns.len(),
            found: request.pattern.len(),
        });
    }
    let mut bound = Vec::new();
    for (value, column) in request.pattern.iter().zip(columns) {
        match value {
            // A string where integers are, or the reverse, matches nothing.
            PatternValue::Exact(value) if !fits(value, *column) => return Ok(Flow::Continue),
            PatternValue::Exact(Value::String(text)) => {
                match string_id(connection, strings, text)? {
                    Some(id) => bound.push(id),
                    // A string the database doesn't have is in no fact.
                    None => return Ok(Flow::Continue),
                }
            }
            PatternValue::Exact(Value::Integer(number)) => bound.push(*number),
            PatternValue::Any => {}
        }
    }
    let mut statement = connection
        .prepare_cached(sql)
        .map_err(|err| storage_error(&err))?;
    let mut rows = statement
        .query(rusqlite::params_from_iter(bound))
        .map_err(|err| storage_error(&err))?;
    let mut numbers = Vec::with_capacity(columns.len());
    while let Some(row) = rows.next().map_err(|err| storage_error(&err))? {
        numbers.clear();
        for i in 0..columns.len() {
            numbers.push(row.get::<_, i64>(i).map_err(|err| storage_error(&err))?);
        }
        if let Flow::Stop = sink(values(connection, strings, &numbers, columns)?) {
            return Ok(Flow::Stop);
        }
    }
    Ok(Flow::Continue)
}

/// The query of a shape of request: its bound columns are parameters, in order (a
/// string's by its id), and its rows are integers (a string column's, ids).
fn query(shape: &Shape, columns: &[Column]) -> String {
    let selected: Vec<String> = (0..columns.len()).map(|i| format!("r.c{i}")).collect();
    let mut conditions = Vec::new();
    let mut parameters = 0;
    for (i, bound) in shape.bound.iter().enumerate() {
        if *bound {
            parameters += 1;
            conditions.push(format!("r.c{i} = ?{parameters}"));
        }
    }
    // A variable that appears twice in the atom: its columns are equal.
    for group in &shape.equal {
        for pair in group.windows(2) {
            conditions.push(format!("r.c{} = r.c{}", pair[0], pair[1]));
        }
    }
    let mut sql = format!(
        "SELECT {} FROM {} r",
        selected.join(", "),
        table(&shape.predicate)
    );
    if !conditions.is_empty() {
        sql.push_str(" WHERE ");
        sql.push_str(&conditions.join(" AND "));
    }
    if let Some(limit) = shape.limit {
        let _ = write!(sql, " LIMIT {limit}");
    }
    sql
}

fn storage_error(err: &rusqlite::Error) -> datafox::Error {
    datafox::Error::InvalidProgram {
        message: format!("reading facts: {err}"),
    }
}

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
