//! Phase 4: the `rust:*` facts of what was resolved, each relation written only if it's
//! wanted.

use std::sync::Arc;

use anvil_graph::{Atoms, FactValue, SymbolIx, SymbolKind};
use rustc_hash::{FxHashMap, FxHashSet};

use super::{Builder, Origin, Target, TraitImpl, ns_of};
use crate::summary::{Forward, Function, ItemKind, PathKind};

impl<'a> Builder<'a> {
    pub(super) fn item_facts(&mut self) {
        if !self.wanted.any(&ITEM_RELATIONS) {
            return;
        }
        let symbols: Vec<(SymbolIx, Origin)> = {
            let mut symbols: Vec<_> = self
                .origins
                .iter()
                .map(|(&ix, &origin)| (ix, origin))
                .collect();
            symbols.sort_unstable_by_key(|(ix, _)| *ix);
            symbols
        };
        let test_only = self.test_only();
        let mut unsafe_scopes: FxHashSet<SymbolIx> = FxHashSet::default();
        for instance in 0..self.tree.instances.len() {
            for &scope in &self.summary(instance).unsafe_blocks {
                if let Some(symbol) = self.scope_symbol(instance, scope) {
                    unsafe_scopes.insert(symbol);
                }
            }
        }
        for (ix, origin) in symbols {
            let id: FactValue = Arc::clone(&self.graph.symbol(ix).id).into();
            // A crate has no item.
            let Some(item_ix) = origin.item else { continue };
            let item = self.item(origin.instance, item_ix);
            if test_only.contains(&ix) {
                self.fact("rust:test_only", || vec![id.clone()]);
            }
            if item.is_unsafe || unsafe_scopes.contains(&ix) {
                self.fact("rust:unsafe", || vec![id.clone()]);
            }
            if !matches!(item.kind, ItemKind::Impl { .. }) {
                self.fact("rust:visibility", || {
                    vec![id.clone(), item.visibility.as_fact().as_str().into()]
                });
            }
            for attribute in &item.attributes {
                self.fact("rust:attribute", || {
                    vec![id.clone(), attribute.as_str().into()]
                });
            }
            for derive in &item.derives {
                self.fact("rust:derive", || vec![id.clone(), derive.as_str().into()]);
            }
        }
        for file in &self.tree.files {
            if let Some(error) = &file.summary.error {
                self.fact("rust:parse_error", || {
                    vec![Arc::clone(&file.name).into(), error.as_str().into()]
                });
            }
        }
    }

    /// What functions, fields and literals are: sizes, signatures, bodies' shapes, and what
    /// a function passes its parameters on to.
    pub(super) fn body_facts(&mut self) {
        let functions = self.wanted.any(&FUNCTION_RELATIONS);
        let fields = self.wanted.wants("rust:field");
        let literals = self.wanted.wants("rust:literal");
        let mut atoms = Atoms::default();
        for instance in 0..self.tree.instances.len() {
            let summary = self.summary(instance);
            for function in &summary.functions {
                if let Some(symbol) = self.item_symbols[instance][function.item as usize] {
                    if functions {
                        self.function_facts(symbol, function, &mut atoms);
                    } else {
                        self.forwards(symbol, function);
                    }
                }
            }
            let fields = if fields { &summary.fields[..] } else { &[] };
            for field in fields {
                let Some(symbol) = self.item_symbols[instance][field.item as usize] else {
                    continue;
                };
                self.facts.insert(
                    "rust:field",
                    vec![
                        Arc::clone(&self.graph.symbol(symbol).id).into(),
                        field.index.into(),
                        atoms.get(&field.name),
                        atoms.get(&field.ty),
                    ],
                );
            }
            let file = self.file(instance);
            let literals = if literals { &summary.literals[..] } else { &[] };
            for literal in literals {
                let Some(symbol) = self.scope_symbol(instance, literal.scope) else {
                    continue;
                };
                self.facts.insert(
                    "rust:literal",
                    vec![
                        Arc::clone(&self.graph.symbol(symbol).id).into(),
                        literal.kind.as_str().into(),
                        atoms.get(&literal.text),
                        Arc::clone(&file).into(),
                        literal.line.into(),
                    ],
                );
            }
        }
    }

    fn function_facts(&mut self, symbol: SymbolIx, function: &'a Function, atoms: &mut Atoms<'a>) {
        let id: FactValue = Arc::clone(&self.graph.symbol(symbol).id).into();
        let count = u32::try_from(function.params.len()).unwrap_or(u32::MAX);
        self.fact("rust:lines", || vec![id.clone(), function.lines.into()]);
        self.fact("rust:code_lines", || {
            vec![id.clone(), function.code_lines.into()]
        });
        self.fact("rust:params", || vec![id.clone(), count.into()]);
        if self.wanted.wants("rust:param") {
            for (index, param) in (0u32..).zip(&function.params) {
                let row = vec![
                    id.clone(),
                    index.into(),
                    atoms.get(&param.name),
                    atoms.get(&param.ty),
                ];
                self.facts.insert("rust:param", row);
            }
        }
        if self.wanted.wants("rust:returns") {
            let row = vec![id.clone(), atoms.get(&function.returns)];
            self.facts.insert("rust:returns", row);
        }
        let Some(body) = &function.body else { return };
        self.fact("rust:nesting", || vec![id.clone(), body.nesting.into()]);
        self.fact("rust:body_hash", || {
            vec![id.clone(), body.hash.as_str().into()]
        });
        if self.wanted.wants("rust:body_shape") {
            let row = vec![id.clone(), atoms.get(&body.shape)];
            self.facts.insert("rust:body_shape", row);
        }
        if let Some(to) = self.forwards(symbol, function) {
            self.fact("rust:forwards", || vec![id.clone(), to.into()]);
        }
        if let Some(Forward::Method(name)) = &body.forwards
            && self.wanted.wants("rust:delegates")
        {
            let row = vec![id, atoms.get(name)];
            self.facts.insert("rust:delegates", row);
        }
    }

    /// What `function`'s body only calls, if it's a path: resolved whether or not
    /// `rust:forwards` is wanted, as resolving it may name an external symbol, and the
    /// graph is the same whatever is wanted.
    fn forwards(&mut self, symbol: SymbolIx, function: &Function) -> Option<Arc<str>> {
        let Some(Forward::Call(path)) = function.body.as_ref()?.forwards.as_ref() else {
            return None;
        };
        let to = match self.resolve_path(symbol, path, ns_of(PathKind::Call))? {
            Target::Symbol(to) => to,
            Target::External(segments) => self.graph.external(&segments),
        };
        Some(Arc::clone(&self.graph.symbol(to).id))
    }

    /// Adds the row `row` makes to `relation`, if it's wanted.
    fn fact(&mut self, relation: &'static str, row: impl FnOnce() -> Vec<FactValue>) {
        if self.wanted.wants(relation) {
            self.facts.insert(relation, row());
        }
    }

    /// Rust's constructs and their parts (`rust:syntax`, `rust:syntax_part`,
    /// `rust:syntax_in`).
    pub(super) fn syntax_facts(&mut self) {
        if !self
            .wanted
            .any(&["rust:syntax", "rust:syntax_part", "rust:syntax_in"])
        {
            return;
        }
        for instance in 0..self.tree.instances.len() {
            let summary = self.summary(instance);
            let file = self.file(instance);
            let id = |n: usize| -> FactValue { FactValue::Str(format!("{file}~s{n}").into()) };
            for (n, site) in summary.syntax.iter().enumerate() {
                let Some(symbol) = self.scope_symbol(instance, site.scope) else {
                    continue;
                };
                let scope: FactValue = Arc::clone(&self.graph.symbol(symbol).id).into();
                self.fact("rust:syntax", || {
                    vec![
                        id(n),
                        scope,
                        site.kind.as_str().into(),
                        Arc::clone(&file).into(),
                        site.line.into(),
                    ]
                });
                for part in &site.parts {
                    self.fact("rust:syntax_part", || {
                        vec![
                            id(n),
                            part.role.as_str().into(),
                            part.node.as_str().into(),
                            part.text.as_str().into(),
                            part.children.into(),
                        ]
                    });
                }
                if let Some(outer) = site.outer {
                    self.fact("rust:syntax_in", || vec![id(n), id(outer as usize)]);
                }
            }
        }
    }

    pub(super) fn impl_facts(&mut self) {
        if !self
            .wanted
            .any(&["rust:trait_impl", "rust:inherent_impl", "rust:impl_count"])
        {
            return;
        }
        let mut counts: FxHashMap<SymbolIx, usize> = FxHashMap::default();
        for (ix, symbol) in self.graph.symbols() {
            if symbol.kind == SymbolKind::Trait {
                counts.insert(ix, 0);
            }
        }
        let trait_impls = std::mem::take(&mut self.trait_impls);
        for TraitImpl {
            symbol,
            self_type,
            trait_,
        } in &trait_impls
        {
            if let Target::Symbol(trait_symbol) = trait_ {
                *counts.entry(*trait_symbol).or_default() += 1;
            }
            let row = vec![
                Arc::clone(&self.graph.symbol(*symbol).id).into(),
                self.target_id(self_type).as_str().into(),
                self.target_id(trait_).as_str().into(),
            ];
            self.fact("rust:trait_impl", || row);
        }
        let inherent = std::mem::take(&mut self.inherent_impls);
        for (impl_, ty) in &inherent {
            let row = vec![
                Arc::clone(&self.graph.symbol(*impl_).id).into(),
                self.target_id(ty).as_str().into(),
            ];
            self.fact("rust:inherent_impl", || row);
        }
        let mut counts: Vec<(SymbolIx, usize)> = counts.into_iter().collect();
        counts.sort_unstable();
        for (trait_, count) in counts {
            let row = vec![
                Arc::clone(&self.graph.symbol(trait_).id).into(),
                count.into(),
            ];
            self.fact("rust:impl_count", || row);
        }
    }
}

/// The relations [`Builder::item_facts`] writes.
const ITEM_RELATIONS: [&str; 6] = [
    "rust:test_only",
    "rust:unsafe",
    "rust:visibility",
    "rust:attribute",
    "rust:derive",
    "rust:parse_error",
];

/// The relations [`Builder::function_facts`] writes.
const FUNCTION_RELATIONS: [&str; 10] = [
    "rust:lines",
    "rust:code_lines",
    "rust:params",
    "rust:param",
    "rust:returns",
    "rust:nesting",
    "rust:body_hash",
    "rust:body_shape",
    "rust:forwards",
    "rust:delegates",
];
