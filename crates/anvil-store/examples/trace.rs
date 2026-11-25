//! Runs a query over a fact database and counts what each relation was asked for, by
//! which columns were bound: `cargo run --release -p anvil-store --example trace -- <db> <query>`.

use std::collections::BTreeMap;
use std::sync::Mutex;
use std::time::Instant;

use anvil_store::{FactDb, Reader};
use async_trait::async_trait;
use datafox::{
    DatafoxClient, DatafoxConfig, FactEstimate, FactRequest, Storage, TaggedTupleStream,
    TupleStream, Value, parse_query,
};

struct Counting {
    reader: Reader,
    asked: Mutex<BTreeMap<String, (usize, usize)>>,
}

impl Counting {
    fn count(&self, request: &FactRequest) {
        let shape: String = request
            .pattern_options()
            .iter()
            .map(|v| if v.is_some() { 'b' } else { '_' })
            .collect();
        let key = format!("{}({shape}) {:?}", request.predicate, request.mode);
        self.asked
            .lock()
            .expect("the counts")
            .entry(key)
            .or_default()
            .0 += 1;
    }
}

#[async_trait]
impl Storage for Counting {
    fn estimate_matches(&self, predicate: &str, pattern: &[Option<Value>]) -> Option<FactEstimate> {
        let estimate = self.reader.estimate_matches(predicate, pattern);
        eprintln!(
            "estimate {predicate} {:?} = {:?}",
            pattern.iter().map(Option::is_some).collect::<Vec<_>>(),
            estimate.map(|e| e.rows)
        );
        estimate
    }

    async fn get_facts(&self, request: FactRequest) -> datafox::Result<TupleStream> {
        self.count(&request);
        self.reader.get_facts(request).await
    }

    async fn get_facts_many(
        &self,
        requests: Vec<FactRequest>,
    ) -> datafox::Result<TaggedTupleStream> {
        for request in &requests {
            self.count(request);
        }
        let key = format!("batches of {}", requests.len().min(256));
        self.asked
            .lock()
            .expect("the counts")
            .entry(key)
            .or_default()
            .1 += 1;
        self.reader.get_facts_many(requests).await
    }
}

fn main() {
    let mut args = std::env::args().skip(1);
    let db = FactDb::open(std::path::Path::new(&args.next().expect("a database")))
        .expect("the database opens");
    let query = parse_query(&args.next().expect("a query")).expect("the query parses");
    let storage = Counting {
        reader: db.reader(),
        asked: Mutex::default(),
    };
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .expect("a runtime");
    let started = Instant::now();
    let mut answers = 0;
    runtime.block_on(async {
        let client = DatafoxClient::new(DatafoxConfig::new(&storage)).expect("a client");
        client
            .stream(&query, &mut |_| {
                answers += 1;
                Ok(())
            })
            .await
            .expect("the query runs");
    });
    println!(
        "answers={answers} took_ms={}",
        started.elapsed().as_millis()
    );
    for (key, (requests, batches)) in storage.asked.lock().expect("the counts").iter() {
        println!("{requests:>9} {batches:>6}  {key}");
    }
}
