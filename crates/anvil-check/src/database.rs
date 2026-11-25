//! The facts rules read when some are in a fact database (RFD0004): those in memory
//! (Rust's, and what a check derives) and those in the database, as one datafox
//! [`Storage`]. A base revision's database answers its `base:` relations.

use anvil_store::Reader;
use async_trait::async_trait;
use datafox::{
    FactEstimate, FactRequest, FactRequestMode, FactStore, FactTuple, Storage, TaggedTupleStream,
    TupleStream, Value, finished_stream,
};

use crate::store::{BASE, FactIndex};

/// The project's facts in memory and in its databases.
pub struct Combined<'a> {
    pub memory: &'a FactIndex,
    pub now: Option<&'a Reader>,
    pub base: Option<&'a Reader>,
}

impl Combined<'_> {
    /// The database that has `predicate`, and its name there.
    fn database<'p>(&self, predicate: &'p str) -> Option<(&Reader, &'p str)> {
        match predicate.strip_prefix(BASE) {
            Some(relation) => self.base.map(|db| (db, relation)),
            None => self.now.map(|db| (db, predicate)),
        }
    }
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

/// `request`, for a relation by another name.
fn renamed(request: &FactRequest, relation: &str) -> FactRequest {
    let mut request = request.clone();
    relation.clone_into(&mut request.predicate);
    request
}

#[async_trait]
impl Storage for Combined<'_> {
    fn estimate_matches(&self, predicate: &str, pattern: &[Option<Value>]) -> Option<FactEstimate> {
        let memory = FactStore::estimate(self.memory, predicate, pattern).rows;
        let stored = self
            .database(predicate)
            .and_then(|(db, relation)| db.estimate_matches(relation, pattern))
            .map_or(0, |estimate| estimate.rows);
        Some(FactEstimate::upper_bound(memory + stored))
    }

    async fn get_facts(&self, request: FactRequest) -> datafox::Result<TupleStream> {
        let found = in_memory(self.memory, &request);
        let Some((db, relation)) = self.database(&request.predicate) else {
            return Ok(finished_stream(found.into_iter().map(Ok).collect()));
        };
        let mut stored = db.get_facts(renamed(&request, relation)).await?;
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
        let mut found = Vec::new();
        let mut now: (Vec<usize>, Vec<FactRequest>) = (Vec::new(), Vec::new());
        let mut base: (Vec<usize>, Vec<FactRequest>) = (Vec::new(), Vec::new());
        for (index, request) in requests.iter().enumerate() {
            found.extend(
                in_memory(self.memory, request)
                    .into_iter()
                    .map(|tuple| Ok((index, tuple))),
            );
            let group = if request.predicate.starts_with(BASE) {
                &mut base
            } else {
                &mut now
            };
            if let Some((_, relation)) = self.database(&request.predicate) {
                group.0.push(index);
                group.1.push(renamed(request, relation));
            }
        }
        let mut streams = Vec::new();
        for (db, (indexes, requests)) in [(self.now, now), (self.base, base)] {
            if let Some(db) = db
                && !requests.is_empty()
            {
                streams.push((db.get_facts_many(requests).await?, indexes));
            }
        }
        if streams.is_empty() {
            return Ok(finished_stream(found));
        }
        let (tx, rx) = tokio::sync::mpsc::channel(256);
        tokio::spawn(async move {
            for item in found {
                if tx.send(item).await.is_err() {
                    return;
                }
            }
            // Each database numbered its requests from 0: back to the batch's numbers.
            for (mut stream, indexes) in streams {
                while let Some(item) = stream.recv().await {
                    let item = item.map(|(at, tuple)| (indexes[at], tuple));
                    if tx.send(item).await.is_err() {
                        return;
                    }
                }
            }
        });
        Ok(rx)
    }
}
