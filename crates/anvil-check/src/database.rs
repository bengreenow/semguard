//! The facts rules read when some are in a fact database (RFD0004): those in memory
//! (Rust's, and what a check derives) and those in the database, as one datafox
//! [`Storage`].

use anvil_store::Reader;
use async_trait::async_trait;
use datafox::{
    FactEstimate, FactRequest, FactRequestMode, FactStore, FactTuple, Storage, TaggedTupleStream,
    TupleStream, Value, finished_stream,
};

use crate::store::FactIndex;

/// The project's facts in memory and in its database.
pub struct Combined<'a> {
    pub memory: &'a FactIndex,
    pub db: Option<&'a Reader>,
}

/// The tuples in memory a request asks for.
fn in_memory(memory: &FactIndex, request: &FactRequest) -> Vec<FactTuple> {
    let pattern = request.pattern_options();
    let equal = |tuple: &FactTuple| {
        request.hints.equality_groups.iter().all(|group| {
            group
                .windows(2)
                .all(|pair| tuple.get(pair[0]) == tuple.get(pair[1]))
        })
    };
    let limit = match request.mode {
        FactRequestMode::Tuples => request.hints.limit,
        FactRequestMode::Exists => Some(1),
    };
    memory
        .scan(&request.predicate, &pattern)
        .filter(|tuple| equal(tuple))
        .take(limit.unwrap_or(usize::MAX))
        .cloned()
        .collect()
}

#[async_trait]
impl Storage for Combined<'_> {
    fn estimate_matches(&self, predicate: &str, pattern: &[Option<Value>]) -> Option<FactEstimate> {
        let memory = FactStore::estimate(self.memory, predicate, pattern).rows;
        let stored = self
            .db
            .and_then(|db| db.estimate_matches(predicate, pattern))
            .map_or(0, |estimate| estimate.rows);
        Some(FactEstimate::upper_bound(memory + stored))
    }

    async fn get_facts(&self, request: FactRequest) -> datafox::Result<TupleStream> {
        let found = in_memory(self.memory, &request);
        let Some(db) = self.db else {
            return Ok(finished_stream(found.into_iter().map(Ok).collect()));
        };
        let mut stored = db.get_facts(request).await?;
        if found.is_empty() {
            return Ok(stored);
        }
        let (tx, rx) = tokio::sync::mpsc::channel(256);
        tokio::spawn(async move {
            for tuple in found {
                if tx.send(Ok(tuple)).await.is_err() {
                    return;
                }
            }
            while let Some(tuple) = stored.recv().await {
                if tx.send(tuple).await.is_err() {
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
        let found: Vec<_> = requests
            .iter()
            .enumerate()
            .flat_map(|(index, request)| {
                in_memory(self.memory, request)
                    .into_iter()
                    .map(move |tuple| Ok((index, tuple)))
            })
            .collect();
        let Some(db) = self.db else {
            return Ok(finished_stream(found));
        };
        let mut stored = db.get_facts_many(requests).await?;
        let (tx, rx) = tokio::sync::mpsc::channel(256);
        tokio::spawn(async move {
            for item in found {
                if tx.send(item).await.is_err() {
                    return;
                }
            }
            while let Some(item) = stored.recv().await {
                if tx.send(item).await.is_err() {
                    return;
                }
            }
        });
        Ok(rx)
    }
}
