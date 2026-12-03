//! Spock summaries and AST facts tested on real `.spock` specs.

#![cfg(feature = "spock")]
use semguard_graph::FactValue;
use semguard_lang::Frontend as _;
use semguard_langs::spock::Spock;

const SPEC: &str = r"// Mutual exclusion spec.
struct State {
    holder: Int,
}

impl State {
    fn init() -> Set<State> {
        { State { holder: 0 } }
    }

    action acquire(self) -> State {
        require self.holder == 0;
        State { holder: 1 }
    }

    fn ok(self) -> Bool {
        self.holder >= 0
    }
}

model small {
    init = State::init;
    next = State::acquire;
    invariants = [State::ok];
}
";

#[test]
fn summarizes_and_emits_spock_ast_facts() {
    let summary = Spock::summarize(SPEC);
    assert!(
        summary.decls.iter().any(|d| d.name == "State"),
        "decls={:?}",
        summary.decls
    );
    assert!(
        summary.decls.iter().any(|d| d.name == "acquire"),
        "decls={:?}",
        summary.decls
    );
    assert!(
        summary.decls.iter().any(|d| d.name == "small"),
        "decls={:?}",
        summary.decls
    );
    let facts = semguard_lang::file_facts::<Spock>("mutex.spock", SPEC);
    let has_model = facts.get("spock:node").iter().any(|row| {
        row.iter()
            .any(|v| matches!(v, FactValue::Str(s) if s.as_ref() == "model_item"))
    });
    assert!(has_model, "expected model_item in spock:node");
}
