//! One file's bytes to its [`FileSummary`], with `syn`.

use proc_macro2::{Delimiter, Span, TokenStream, TokenTree};
use rustc_hash::FxHashSet;
use syn::parse::Parser as _;
use syn::punctuated::Punctuated;
use syn::visit::{self, Visit};

use syn::spanned::Spanned;

use crate::body;
use crate::safety::{Floors, Statement, Unsafe};
use crate::summary::{
    FileSummary, Item, ItemIx, ItemKind, Literal, LiteralKind, MAX_LITERAL, MethodCall, Part,
    PathKind, PathRef, RustPath, Scope, SyntaxKind, SyntaxSite, Use, UseKind, Visibility,
};
use crate::syntax::{line, rust_path, squash};

/// Summarizes a file. Never fails: a file that isn't UTF-8 or doesn't parse is a summary
/// with only an [`FileSummary::error`].
#[must_use]
pub fn summarize(source: &[u8]) -> FileSummary {
    let Ok(text) = std::str::from_utf8(source) else {
        return FileSummary {
            error: Some("not UTF-8".to_owned()),
            ..FileSummary::default()
        };
    };
    match syn::parse_file(text) {
        Ok(file) => {
            let mut extractor = Extractor::new(text);
            extractor.visit_file(&file);
            let unsafe_code = std::mem::take(&mut extractor.unsafe_code);
            let mut summary = extractor.summary;
            byte_columns(text, &mut summary.method_calls);
            summary.comments = crate::comments::comments(text);
            crate::safety::leading_comments(&mut summary, text, &unsafe_code);
            summary.interface = Some(crate::resolve::interface(&summary));
            summary
        }
        Err(err) => {
            let at = err.span().start();
            let mut summary = FileSummary {
                error: Some(format!("{}:{}: {err}", at.line, at.column + 1)),
                ..FileSummary::default()
            };
            summary.interface = Some(crate::resolve::interface(&summary));
            summary
        }
    }
}

/// Makes each call's column, counted in characters as the parser does, a count of bytes, as
/// a type checker's index does.
fn byte_columns(text: &str, calls: &mut [MethodCall]) {
    let lines: Vec<&str> = text.lines().collect();
    for call in calls {
        let Some(line) = (call.line as usize)
            .checked_sub(1)
            .and_then(|index| lines.get(index))
        else {
            continue;
        };
        let bytes = line
            .char_indices()
            .nth(call.column as usize)
            .map_or(line.len(), |(at, _)| at);
        call.column = u32::try_from(bytes).unwrap_or(u32::MAX);
    }
}

struct Extractor<'t> {
    text: &'t str,
    summary: FileSummary,
    /// The items being visited, innermost last.
    scopes: Vec<ItemIx>,
    /// The names bound by patterns in each scope's function body (empty for other scopes),
    /// innermost last: a one-segment path naming one of them is a local, not an item.
    locals: Vec<FxHashSet<String>>,
    /// How many macro calls deep the visit is: their literals aren't recorded.
    in_macro: u32,
    /// The constructs being visited, innermost last: what one written in them is in.
    open: Vec<u32>,
    /// Each `unsafe` block and `unsafe impl`: the comments that lead it are its parts.
    unsafe_code: Vec<Unsafe>,
    /// The statement or item the expression being visited is part of, if any: the
    /// comments above it also lead an `unsafe` block in it.
    statement: Option<Statement>,
    /// How far up the comments that lead the `unsafe` code being visited may be.
    floors: Floors,
}

fn path_string(path: &syn::Path) -> String {
    rust_path(path).display()
}

/// The path of a type that names one (`Foo<T>`, `&Foo`, `(Foo)`), else `None`.
fn type_path(ty: &syn::Type) -> Option<&syn::Path> {
    match ty {
        syn::Type::Path(path) if path.qself.is_none() => Some(&path.path),
        syn::Type::Reference(reference) => type_path(&reference.elem),
        syn::Type::Paren(paren) => type_path(&paren.elem),
        syn::Type::Group(group) => type_path(&group.elem),
        _ => None,
    }
}

fn visibility(vis: &syn::Visibility) -> Visibility {
    match vis {
        syn::Visibility::Public(_) => Visibility::Public,
        syn::Visibility::Inherited => Visibility::Private,
        syn::Visibility::Restricted(restricted) => {
            let path = path_string(&restricted.path);
            match path.as_str() {
                "crate" => Visibility::Crate,
                "super" => Visibility::Super,
                "self" => Visibility::Private,
                _ => Visibility::In(path),
            }
        }
    }
}

/// Whether a `cfg` predicate only holds under test: `test`, or `all(...)` with `test` in it.
fn is_test_cfg(meta: &syn::Meta) -> bool {
    match meta {
        syn::Meta::Path(path) => path.is_ident("test"),
        syn::Meta::List(list) if list.path.is_ident("all") => list
            .parse_args_with(Punctuated::<syn::Meta, syn::Token![,]>::parse_terminated)
            .is_ok_and(|predicates| predicates.iter().any(is_test_cfg)),
        _ => false,
    }
}

struct Attributes {
    paths: Vec<String>,
    derives: Vec<String>,
    cfg_test: bool,
    module_path: Option<String>,
}

fn attributes(attrs: &[syn::Attribute]) -> Attributes {
    let mut found = Attributes {
        paths: Vec::new(),
        derives: Vec::new(),
        cfg_test: false,
        module_path: None,
    };
    for attr in attrs {
        let path = attr.path();
        found.paths.push(path_string(path));
        if path.is_ident("derive") {
            let _ = attr.parse_nested_meta(|meta| {
                found.derives.push(path_string(&meta.path));
                Ok(())
            });
        } else if path.is_ident("cfg") {
            found.cfg_test |= attr
                .parse_args::<syn::Meta>()
                .is_ok_and(|meta| is_test_cfg(&meta));
        } else if path.is_ident("path")
            && let syn::Meta::NameValue(value) = &attr.meta
            && let syn::Expr::Lit(syn::ExprLit {
                lit: syn::Lit::Str(lit),
                ..
            }) = &value.value
        {
            found.module_path = Some(lit.value());
        }
    }
    found
}

/// The names patterns bind in a function: its parameters, `let`s, closures and arms, but
/// not those of items nested in it (they can't see them).
#[derive(Default)]
struct Locals(FxHashSet<String>);

impl<'ast> Visit<'ast> for Locals {
    fn visit_pat_ident(&mut self, pat: &'ast syn::PatIdent) {
        self.0.insert(pat.ident.to_string());
        visit::visit_pat_ident(self, pat);
    }

    fn visit_item(&mut self, _: &'ast syn::Item) {}
}

fn locals(sig: &syn::Signature, body: Option<&syn::Block>) -> FxHashSet<String> {
    let mut locals = Locals::default();
    locals.visit_signature(sig);
    if let Some(body) = body {
        locals.visit_block(body);
    }
    locals.0
}

/// What [`Extractor::add_item`] records of an item, besides its attributes.
struct Declared<'a> {
    name: String,
    kind: ItemKind,
    visibility: &'a syn::Visibility,
    span: Span,
    is_unsafe: bool,
}

impl<'t> Extractor<'t> {
    fn new(text: &'t str) -> Self {
        Self {
            text,
            summary: FileSummary::default(),
            scopes: Vec::new(),
            locals: Vec::new(),
            in_macro: 0,
            open: Vec::new(),
            unsafe_code: Vec::new(),
            statement: None,
            floors: Floors::default(),
        }
    }

    /// Visits what `visit` visits as part of `statement`, or of none.
    fn in_statement(&mut self, statement: Option<Statement>, visit: impl FnOnce(&mut Self)) {
        let outer = std::mem::replace(&mut self.statement, statement);
        visit(self);
        self.statement = outer;
    }

    /// Visits what `visit` visits under `floors`.
    fn floored(&mut self, floors: Floors, visit: impl FnOnce(&mut Self)) {
        let outer = std::mem::replace(&mut self.floors, floors);
        visit(self);
        self.floors = outer;
    }

    /// Visits the items of a module that starts at `starts`, or of a file.
    fn module_items(&mut self, items: &[syn::Item], starts: Option<Span>) {
        self.visit_items(items, Floors::module(starts));
    }

    /// Visits `items`, the first under `floors` and each other after the one before it.
    fn visit_items(&mut self, items: &[syn::Item], mut floors: Floors) {
        for item in items {
            self.floored(floors, |this| this.visit_item(item));
            floors = floors.after(item);
        }
    }

    fn scope(&self) -> Scope {
        self.scopes
            .last()
            .map_or(Scope::File, |&ix| Scope::Item(ix))
    }

    /// The construct `kind` written at `span`'s line, with its `parts`, in the innermost
    /// one being visited; its index.
    fn site(&mut self, kind: SyntaxKind, span: Span, parts: Vec<Part>) -> u32 {
        let ix = u32::try_from(self.summary.syntax.len()).expect("fewer than 2^32 constructs");
        self.summary.syntax.push(SyntaxSite {
            scope: self.scope(),
            kind,
            line: line(span),
            parts,
            outer: self.open.last().copied(),
        });
        ix
    }

    /// Visits what `visit` visits inside the construct `site`.
    fn within(&mut self, site: u32, visit: impl FnOnce(&mut Self)) {
        self.open.push(site);
        visit(self);
        self.open.pop();
    }

    /// `node`, written as the part `role` of a construct: of the kind `kind`, holding
    /// `children`.
    fn part(&self, role: &str, kind: &str, node: &impl Spanned, children: usize) -> Part {
        let span = node.span();
        let one_line = span.start().line == span.end().line;
        let text = if one_line {
            self.text
                .get(span.byte_range())
                .map_or_else(String::new, squash)
        } else {
            String::new()
        };
        Part {
            role: role.to_owned(),
            node: kind.to_owned(),
            text,
            children: u32::try_from(children).unwrap_or(u32::MAX),
        }
    }

    /// A pattern as the part `role`.
    fn pattern(&self, role: &str, pat: &syn::Pat) -> Part {
        let (kind, children) = pattern_kind(pat);
        self.part(role, kind, pat, children)
    }

    /// Whether the innermost item being visited is a function.
    fn in_function(&self) -> bool {
        self.scopes
            .last()
            .is_some_and(|&ix| self.summary.items[ix as usize].kind == ItemKind::Function)
    }

    fn add_item(&mut self, declared: Declared<'_>, attrs: &[syn::Attribute]) -> ItemIx {
        let ix = ItemIx::try_from(self.summary.items.len()).expect("fewer than 2^32 items");
        let attributes = attributes(attrs);
        let kind = match declared.kind {
            ItemKind::FileModule { path: None } => ItemKind::FileModule {
                path: attributes.module_path,
            },
            kind => kind,
        };
        self.summary.items.push(Item {
            name: declared.name,
            kind,
            scope: self.scope(),
            visibility: visibility(declared.visibility),
            line: line(declared.span),
            attributes: attributes.paths,
            derives: attributes.derives,
            cfg_test: attributes.cfg_test,
            is_unsafe: declared.is_unsafe,
        });
        ix
    }

    /// Runs `visit` inside item `ix`, with `locals` as the names its body binds.
    fn inside(&mut self, ix: ItemIx, locals: FxHashSet<String>, visit: impl FnOnce(&mut Self)) {
        self.scopes.push(ix);
        self.locals.push(locals);
        visit(self);
        self.locals.pop();
        self.scopes.pop();
    }

    fn function(&mut self, ix: ItemIx, sig: &syn::Signature, body: Option<&syn::Block>) {
        self.summary.functions.push(body::function(ix, sig, body));
        let floors = self.floors.within(sig.fn_token.span);
        self.floored(floors, |this| {
            this.inside(ix, locals(sig, body), |this| {
                this.visit_signature(sig);
                if let Some(body) = body {
                    this.visit_block(body);
                }
            });
        });
    }

    fn is_local(&self, path: &syn::Path) -> bool {
        path.leading_colon.is_none()
            && path.segments.len() == 1
            && self
                .locals
                .last()
                .is_some_and(|locals| locals.contains(&path.segments[0].ident.to_string()))
    }

    fn record(&mut self, path: &syn::Path, kind: PathKind) {
        if matches!(kind, PathKind::Call | PathKind::Value) && self.is_local(path) {
            return;
        }
        let Some(first) = path.segments.first() else {
            return;
        };
        self.summary.paths.push(PathRef {
            scope: self.scope(),
            path: rust_path(path),
            kind,
            line: line(first.ident.span()),
        });
    }

    fn visit_arguments(&mut self, path: &syn::Path) {
        for segment in &path.segments {
            self.visit_path_arguments(&segment.arguments);
        }
    }

    /// A path in an expression or a type, with its qualified self (`<T as Trait>::f`).
    fn qualified(&mut self, qself: Option<&syn::QSelf>, path: &syn::Path, kind: PathKind) {
        match qself {
            None => self.record(path, kind),
            Some(qself) => {
                self.visit_type(&qself.ty);
                if qself.position > 0 {
                    self.record(path, kind);
                }
            }
        }
        self.visit_arguments(path);
    }

    fn use_tree(
        &mut self,
        tree: &syn::UseTree,
        prefix: &mut Vec<String>,
        global: bool,
        vis: &Visibility,
    ) {
        let push = |this: &mut Self, segments: Vec<String>, kind: UseKind, span: Span| {
            this.summary.uses.push(Use {
                scope: this.scope(),
                path: RustPath { global, segments },
                kind,
                visibility: vis.clone(),
                line: line(span),
            });
        };
        match tree {
            syn::UseTree::Path(path) => {
                prefix.push(path.ident.to_string());
                self.use_tree(&path.tree, prefix, global, vis);
                prefix.pop();
            }
            syn::UseTree::Name(name) => {
                let (segments, alias) = self_or_named(prefix, &name.ident);
                if let Some(alias) = alias {
                    push(self, segments, UseKind::Named { alias }, name.ident.span());
                }
            }
            syn::UseTree::Rename(rename) => {
                let (segments, _) = self_or_named(prefix, &rename.ident);
                let alias = rename.rename.to_string();
                if alias != "_" {
                    push(
                        self,
                        segments,
                        UseKind::Named { alias },
                        rename.rename.span(),
                    );
                }
            }
            syn::UseTree::Glob(glob) => {
                let path = Part {
                    role: "path".to_owned(),
                    node: "path".to_owned(),
                    text: prefix.join("::"),
                    children: u32::try_from(prefix.len()).unwrap_or(u32::MAX),
                };
                self.site(SyntaxKind::GlobUse, glob.star_token.span, vec![path]);
                push(self, prefix.clone(), UseKind::Glob, glob.star_token.span);
            }
            syn::UseTree::Group(group) => {
                for tree in &group.items {
                    self.use_tree(tree, prefix, global, vis);
                }
            }
        }
    }

    /// Paths written in a macro call whose arguments aren't expressions: every `a::b` in its
    /// tokens.
    fn scan_tokens(&mut self, tokens: TokenStream) {
        let trees: Vec<TokenTree> = tokens.into_iter().collect();
        let mut i = 0;
        while i < trees.len() {
            match &trees[i] {
                TokenTree::Group(group) => self.scan_tokens(group.stream()),
                TokenTree::Ident(first) => {
                    let mut segments = vec![first.to_string()];
                    let mut j = i + 1;
                    while let (
                        Some(TokenTree::Punct(a)),
                        Some(TokenTree::Punct(b)),
                        Some(TokenTree::Ident(next)),
                    ) = (trees.get(j), trees.get(j + 1), trees.get(j + 2))
                    {
                        if a.as_char() != ':' || b.as_char() != ':' {
                            break;
                        }
                        segments.push(next.to_string());
                        j += 3;
                    }
                    if segments.len() > 1 {
                        self.summary.paths.push(PathRef {
                            scope: self.scope(),
                            path: RustPath {
                                global: false,
                                segments,
                            },
                            kind: PathKind::Value,
                            line: line(first.span()),
                        });
                        i = j;
                        continue;
                    }
                }
                _ => {}
            }
            i += 1;
        }
    }
}

/// What the call `mac` is written with, if its tokens are items of kind `T`: what `cfg_*!`
/// macros and their like pass on as they are.
fn written_as<T: syn::parse::Parse>(mac: &syn::Macro) -> Option<Vec<T>> {
    let items = many::<T>.parse2(mac.tokens.clone()).ok()?;
    (!items.is_empty()).then_some(items)
}

fn many<T: syn::parse::Parse>(input: syn::parse::ParseStream<'_>) -> syn::Result<Vec<T>> {
    let mut found = Vec::new();
    while !input.is_empty() {
        found.push(input.parse()?);
    }
    Ok(found)
}

/// `self` in a use tree names the prefix itself; any other name is appended to it.
/// The alias is `None` for a `self` with no prefix, which names nothing.
fn self_or_named(prefix: &[String], ident: &syn::Ident) -> (Vec<String>, Option<String>) {
    if ident == "self" {
        (prefix.to_vec(), prefix.last().cloned())
    } else {
        let mut segments = prefix.to_vec();
        segments.push(ident.to_string());
        (segments, Some(ident.to_string()))
    }
}

fn declared<'a>(
    name: &syn::Ident,
    kind: ItemKind,
    visibility: &'a syn::Visibility,
) -> Declared<'a> {
    Declared {
        name: name.to_string(),
        kind,
        visibility,
        span: name.span(),
        is_unsafe: false,
    }
}

impl<'ast> Visit<'ast> for Extractor<'_> {
    fn visit_file(&mut self, file: &'ast syn::File) {
        for attr in &file.attrs {
            self.visit_attribute(attr);
        }
        self.module_items(&file.items, None);
    }

    fn visit_block(&mut self, block: &'ast syn::Block) {
        let floors = self.floors.block(block.brace_token.span.open());
        self.floored(floors, |this| visit::visit_block(this, block));
    }

    fn visit_item_mod(&mut self, item: &'ast syn::ItemMod) {
        let kind = if item.content.is_some() {
            ItemKind::InlineModule
        } else {
            ItemKind::FileModule { path: None }
        };
        let ix = self.add_item(declared(&item.ident, kind, &item.vis), &item.attrs);
        if let Some((_, items)) = &item.content {
            self.inside(ix, FxHashSet::default(), |this| {
                this.module_items(items, Some(item.mod_token.span));
            });
        }
    }

    fn visit_item_fn(&mut self, item: &'ast syn::ItemFn) {
        let mut declared = declared(&item.sig.ident, ItemKind::Function, &item.vis);
        declared.is_unsafe = item.sig.unsafety.is_some();
        let ix = self.add_item(declared, &item.attrs);
        self.function(ix, &item.sig, Some(&item.block));
    }

    fn visit_item_struct(&mut self, item: &'ast syn::ItemStruct) {
        let ix = self.add_item(
            declared(&item.ident, ItemKind::Struct, &item.vis),
            &item.attrs,
        );
        self.summary.fields.extend(body::fields(ix, &item.fields));
        self.inside(ix, FxHashSet::default(), |this| {
            this.visit_generics(&item.generics);
            this.visit_fields(&item.fields);
        });
    }

    fn visit_item_union(&mut self, item: &'ast syn::ItemUnion) {
        let ix = self.add_item(
            declared(&item.ident, ItemKind::Union, &item.vis),
            &item.attrs,
        );
        self.summary
            .fields
            .extend(body::fields(ix, &item.fields.named));
        self.inside(ix, FxHashSet::default(), |this| {
            this.visit_generics(&item.generics);
            this.visit_fields_named(&item.fields);
        });
    }

    fn visit_item_enum(&mut self, item: &'ast syn::ItemEnum) {
        let ix = self.add_item(
            declared(&item.ident, ItemKind::Enum, &item.vis),
            &item.attrs,
        );
        self.inside(ix, FxHashSet::default(), |this| {
            this.visit_generics(&item.generics);
            for variant in &item.variants {
                let variant_ix = this.add_item(
                    declared(&variant.ident, ItemKind::Variant, &item.vis),
                    &variant.attrs,
                );
                this.summary
                    .fields
                    .extend(body::fields(variant_ix, &variant.fields));
                this.inside(variant_ix, FxHashSet::default(), |this| {
                    this.visit_fields(&variant.fields);
                    if let Some((_, discriminant)) = &variant.discriminant {
                        this.visit_expr(discriminant);
                    }
                });
            }
        });
    }

    fn visit_item_trait(&mut self, item: &'ast syn::ItemTrait) {
        let mut trait_declared = declared(&item.ident, ItemKind::Trait, &item.vis);
        trait_declared.is_unsafe = item.unsafety.is_some();
        let ix = self.add_item(trait_declared, &item.attrs);
        self.inside(ix, FxHashSet::default(), |this| {
            this.visit_generics(&item.generics);
            for bound in &item.supertraits {
                this.visit_type_param_bound(bound);
            }
            let floors = this.floors.within(item.trait_token.span);
            this.floored(floors, |this| {
                for trait_item in &item.items {
                    this.trait_item(trait_item, &item.vis);
                }
            });
        });
    }

    fn visit_item_trait_alias(&mut self, item: &'ast syn::ItemTraitAlias) {
        let ix = self.add_item(
            declared(&item.ident, ItemKind::Trait, &item.vis),
            &item.attrs,
        );
        self.inside(ix, FxHashSet::default(), |this| {
            this.visit_generics(&item.generics);
            for bound in &item.bounds {
                this.visit_type_param_bound(bound);
            }
        });
    }

    fn visit_item_impl(&mut self, item: &'ast syn::ItemImpl) {
        let self_path = type_path(&item.self_ty);
        let trait_path = item.trait_.as_ref().map(|(_, path, _)| path);
        let declared = Declared {
            name: String::new(),
            kind: ItemKind::Impl {
                self_type: self_path.map(rust_path),
                trait_: trait_path.map(rust_path),
            },
            visibility: &syn::Visibility::Inherited,
            span: item.impl_token.span,
            is_unsafe: item.unsafety.is_some(),
        };
        let ix = self.add_item(declared, &item.attrs);
        if let Some(token) = item.unsafety {
            let of = self.part("of", "impl", &token, 0);
            self.scopes.push(ix);
            let site = self.site(SyntaxKind::Unsafe, token.span, vec![of]);
            self.scopes.pop();
            self.unsafe_code
                .push(Unsafe::item(site, token.span, &item.attrs, self.floors));
        }
        self.inside(ix, FxHashSet::default(), |this| {
            this.visit_generics(&item.generics);
            if let Some(path) = trait_path {
                this.record(path, PathKind::Impl);
                this.visit_arguments(path);
            }
            match self_path {
                Some(path) => {
                    this.record(path, PathKind::Impl);
                    this.visit_arguments(path);
                }
                None => this.visit_type(&item.self_ty),
            }
            let floors = this.floors.within(item.impl_token.span);
            this.floored(floors, |this| {
                for impl_item in &item.items {
                    this.impl_item(impl_item);
                }
            });
        });
    }

    fn visit_item_type(&mut self, item: &'ast syn::ItemType) {
        let ix = self.add_item(
            declared(&item.ident, ItemKind::Type, &item.vis),
            &item.attrs,
        );
        self.inside(ix, FxHashSet::default(), |this| {
            this.visit_generics(&item.generics);
            this.visit_type(&item.ty);
        });
    }

    fn visit_item_const(&mut self, item: &'ast syn::ItemConst) {
        let ix = self.add_item(
            declared(&item.ident, ItemKind::Const, &item.vis),
            &item.attrs,
        );
        let statement = Statement::of_item(&item.attrs, item.const_token.span);
        self.inside(ix, FxHashSet::default(), |this| {
            this.visit_type(&item.ty);
            this.in_statement(Some(statement), |this| this.visit_expr(&item.expr));
        });
    }

    fn visit_item_static(&mut self, item: &'ast syn::ItemStatic) {
        let ix = self.add_item(
            declared(&item.ident, ItemKind::Static, &item.vis),
            &item.attrs,
        );
        if let syn::StaticMutability::Mut(token) = &item.mutability {
            self.inside(ix, FxHashSet::default(), |this| {
                this.site(SyntaxKind::StaticMut, token.span, Vec::new());
            });
        }
        let statement = Statement::of_item(&item.attrs, item.static_token.span);
        self.inside(ix, FxHashSet::default(), |this| {
            this.visit_type(&item.ty);
            this.in_statement(Some(statement), |this| this.visit_expr(&item.expr));
        });
    }

    fn visit_item_macro(&mut self, item: &'ast syn::ItemMacro) {
        match &item.ident {
            Some(name) => {
                let ix = self.add_item(
                    declared(name, ItemKind::Macro, &syn::Visibility::Inherited),
                    &item.attrs,
                );
                let floors = Floors::macro_rules(item.mac.path.span());
                self.inside(ix, FxHashSet::default(), |this| {
                    this.unsafe_in_transcribers(item.mac.tokens.clone(), floors);
                });
            }
            None => {
                if let Some(items) = written_as::<syn::Item>(&item.mac) {
                    self.record(&item.mac.path, PathKind::Macro);
                    self.visit_items(&items, self.floors);
                } else {
                    self.visit_macro(&item.mac);
                }
            }
        }
    }

    fn visit_item_use(&mut self, item: &'ast syn::ItemUse) {
        if self.in_function() {
            self.site(SyntaxKind::LocalUse, item.use_token.span, Vec::new());
        }
        let vis = visibility(&item.vis);
        self.use_tree(
            &item.tree,
            &mut Vec::new(),
            item.leading_colon.is_some(),
            &vis,
        );
    }

    fn visit_item_extern_crate(&mut self, item: &'ast syn::ItemExternCrate) {
        if item.ident == "self" {
            return;
        }
        let alias = item
            .rename
            .as_ref()
            .map_or(&item.ident, |(_, rename)| rename)
            .to_string();
        self.summary.uses.push(Use {
            scope: self.scope(),
            path: RustPath {
                global: true,
                segments: vec![item.ident.to_string()],
            },
            kind: UseKind::Named { alias },
            visibility: visibility(&item.vis),
            line: line(item.ident.span()),
        });
    }

    fn visit_item_foreign_mod(&mut self, item: &'ast syn::ItemForeignMod) {
        for foreign in &item.items {
            match foreign {
                syn::ForeignItem::Fn(function) => {
                    let mut declared =
                        declared(&function.sig.ident, ItemKind::Function, &function.vis);
                    declared.is_unsafe = true;
                    let ix = self.add_item(declared, &function.attrs);
                    self.function(ix, &function.sig, None);
                }
                syn::ForeignItem::Static(stat) => {
                    let ix = self.add_item(
                        declared(&stat.ident, ItemKind::Static, &stat.vis),
                        &stat.attrs,
                    );
                    self.inside(ix, FxHashSet::default(), |this| this.visit_type(&stat.ty));
                }
                syn::ForeignItem::Type(ty) => {
                    self.add_item(declared(&ty.ident, ItemKind::Type, &ty.vis), &ty.attrs);
                }
                syn::ForeignItem::Macro(mac) => self.visit_macro(&mac.mac),
                _ => {}
            }
        }
    }

    fn visit_expr_call(&mut self, call: &'ast syn::ExprCall) {
        match &*call.func {
            syn::Expr::Path(path) => {
                self.qualified(path.qself.as_ref(), &path.path, PathKind::Call);
            }
            func => self.visit_expr(func),
        }
        for arg in &call.args {
            self.visit_expr(arg);
        }
    }

    fn visit_expr_path(&mut self, path: &'ast syn::ExprPath) {
        self.qualified(path.qself.as_ref(), &path.path, PathKind::Value);
    }

    fn visit_expr_struct(&mut self, expr: &'ast syn::ExprStruct) {
        self.qualified(expr.qself.as_ref(), &expr.path, PathKind::Value);
        for field in &expr.fields {
            // A field isn't an expression: clippy reads above what's in it, not above its
            // statement.
            self.in_statement(Statement::of_expr(&field.expr), |this| {
                this.visit_expr(&field.expr);
            });
        }
        if let Some(rest) = &expr.rest {
            let base = self.part("base", expr_kind(rest), &**rest, 0);
            self.site(
                SyntaxKind::StructBase,
                expr.brace_token.span.open(),
                vec![base],
            );
            self.visit_expr(rest);
        }
    }

    fn visit_expr_match(&mut self, expr: &'ast syn::ExprMatch) {
        let site = self.site(SyntaxKind::Match, expr.match_token.span, Vec::new());
        self.within(site, |this| {
            this.visit_expr(&expr.expr);
            for arm in &expr.arms {
                let mut parts = vec![this.pattern("pattern", &arm.pat)];
                if let syn::Pat::Reference(reference) = &arm.pat {
                    parts.push(this.pattern("deref", dereferenced(&reference.pat)));
                }
                if let Some((_, guard)) = &arm.guard {
                    parts.push(this.part("guard", expr_kind(guard), &**guard, 0));
                }
                let mut literals = Vec::new();
                literals_of(&arm.pat, &mut literals);
                for literal in literals {
                    parts.push(this.pattern("literal", literal));
                }
                let arm_site = this.site(SyntaxKind::MatchArm, arm.pat.span(), parts);
                this.within(arm_site, |this| this.visit_arm(arm));
            }
        });
    }

    fn visit_pat_ident(&mut self, pat: &'ast syn::PatIdent) {
        if let Some(by_ref) = &pat.by_ref {
            let binding = self.part("binding", "ident", pat, 0);
            self.site(SyntaxKind::RefBinding, by_ref.span, vec![binding]);
        }
        visit::visit_pat_ident(self, pat);
    }

    fn visit_pat_struct(&mut self, pat: &'ast syn::PatStruct) {
        if let Some(rest) = &pat.rest {
            self.site(
                SyntaxKind::RestPattern,
                rest.dot2_token.spans[0],
                Vec::new(),
            );
        }
        self.qualified(pat.qself.as_ref(), &pat.path, PathKind::Value);
        for field in &pat.fields {
            self.visit_pat(&field.pat);
        }
    }

    fn visit_pat_tuple_struct(&mut self, pat: &'ast syn::PatTupleStruct) {
        self.qualified(pat.qself.as_ref(), &pat.path, PathKind::Value);
        for elem in &pat.elems {
            self.visit_pat(elem);
        }
    }

    fn visit_type_path(&mut self, ty: &'ast syn::TypePath) {
        self.qualified(ty.qself.as_ref(), &ty.path, PathKind::Type);
    }

    fn visit_trait_bound(&mut self, bound: &'ast syn::TraitBound) {
        self.record(&bound.path, PathKind::Type);
        self.visit_arguments(&bound.path);
    }

    fn visit_expr_method_call(&mut self, call: &'ast syn::ExprMethodCall) {
        let start = call.method.span().start();
        self.summary.method_calls.push(MethodCall {
            scope: self.scope(),
            name: call.method.to_string(),
            line: line(call.method.span()),
            // In characters until `byte_columns` makes it bytes.
            column: u32::try_from(start.column).unwrap_or(u32::MAX),
        });
        self.visit_expr(&call.receiver);
        if let Some(turbofish) = &call.turbofish {
            self.visit_angle_bracketed_generic_arguments(turbofish);
        }
        for arg in &call.args {
            self.visit_expr(arg);
        }
    }

    fn visit_expr_unsafe(&mut self, expr: &'ast syn::ExprUnsafe) {
        self.summary.unsafe_blocks.push(self.scope());
        let of = self.part("of", "block", &expr.block, expr.block.stmts.len());
        let site = self.site(SyntaxKind::Unsafe, expr.unsafe_token.span, vec![of]);
        self.unsafe_code
            .push(Unsafe::block(site, expr, self.statement, self.floors));
        self.within(site, |this| visit::visit_expr_unsafe(this, expr));
    }

    fn visit_lit(&mut self, lit: &'ast syn::Lit) {
        if self.in_macro > 0 {
            return;
        }
        let (kind, text) = match lit {
            syn::Lit::Str(text) => (LiteralKind::Str, text.value()),
            syn::Lit::Int(int) => (LiteralKind::Int, int.base10_digits().to_owned()),
            syn::Lit::Float(float) => (LiteralKind::Float, float.base10_digits().to_owned()),
            _ => return,
        };
        if kind == LiteralKind::Str && text.chars().count() > MAX_LITERAL {
            return;
        }
        self.summary.literals.push(Literal {
            scope: self.scope(),
            kind,
            text,
            line: line(lit.span()),
        });
    }

    fn visit_macro(&mut self, mac: &'ast syn::Macro) {
        let site = self.site(SyntaxKind::Macro, mac.bang_token.span, Vec::new());
        self.in_macro += 1;
        self.within(site, |this| {
            this.in_statement(None, |this| this.macro_arguments(mac));
        });
        self.in_macro -= 1;
    }

    fn visit_expr(&mut self, expr: &'ast syn::Expr) {
        match expr {
            syn::Expr::If(expr) => self.if_expr(expr),
            syn::Expr::Block(expr) => self.block_expr(expr, None),
            syn::Expr::Closure(expr) => self.closure(expr),
            syn::Expr::Loop(expr) => self.opened(SyntaxKind::Loop, expr.loop_token.span, |this| {
                visit::visit_expr_loop(this, expr);
            }),
            syn::Expr::While(expr) => {
                self.opened(SyntaxKind::While, expr.while_token.span, |this| {
                    visit::visit_expr_while(this, expr);
                });
            }
            syn::Expr::ForLoop(expr) => self.opened(SyntaxKind::For, expr.for_token.span, |this| {
                visit::visit_expr_for_loop(this, expr);
            }),
            syn::Expr::Async(expr) => {
                self.opened(SyntaxKind::Async, expr.async_token.span, |this| {
                    visit::visit_expr_async(this, expr);
                });
            }
            expr => visit::visit_expr(self, expr),
        }
    }

    fn visit_stmt(&mut self, stmt: &'ast syn::Stmt) {
        let statement = match stmt {
            syn::Stmt::Local(local) => Some(Statement::of_let(local)),
            syn::Stmt::Expr(expr, _) => Statement::of_expr(expr),
            syn::Stmt::Item(_) | syn::Stmt::Macro(_) => None,
        };
        self.in_statement(statement, |this| visit::visit_stmt(this, stmt));
    }

    fn visit_arm(&mut self, arm: &'ast syn::Arm) {
        for attr in &arm.attrs {
            self.visit_attribute(attr);
        }
        self.in_statement(None, |this| this.visit_pat(&arm.pat));
        if let Some((_, guard)) = &arm.guard {
            self.in_statement(Statement::of_expr(guard), |this| this.visit_expr(guard));
        }
        self.in_statement(Statement::of_expr(&arm.body), |this| {
            this.body(&arm.body, SyntaxKind::MatchArm);
        });
    }

    fn visit_expr_assign(&mut self, expr: &'ast syn::ExprAssign) {
        let statement = Statement::of_assignment(expr);
        self.in_statement(Some(statement), |this| visit::visit_expr_assign(this, expr));
    }

    fn visit_type(&mut self, ty: &'ast syn::Type) {
        self.in_statement(None, |this| visit::visit_type(this, ty));
    }
}

impl Extractor<'_> {
    /// Visits what `visit` visits inside a construct of `kind`, written at `span`.
    fn opened(&mut self, kind: SyntaxKind, span: Span, visit: impl FnOnce(&mut Self)) {
        let site = self.site(kind, span, Vec::new());
        self.within(site, visit);
    }

    /// An `if`: its condition, then its branches, each a block.
    fn if_expr(&mut self, expr: &syn::ExprIf) {
        for attr in &expr.attrs {
            self.visit_attribute(attr);
        }
        self.visit_expr(&expr.cond);
        let then = expr.then_branch.brace_token.span.open();
        self.opened(SyntaxKind::Block, then, |this| {
            this.visit_block(&expr.then_branch);
        });
        if let Some((_, branch)) = &expr.else_branch {
            self.visit_expr(branch);
        }
    }

    /// A closure: its parameters and its body.
    fn closure(&mut self, expr: &syn::ExprClosure) {
        self.opened(SyntaxKind::Closure, expr.or1_token.span, |this| {
            for attr in &expr.attrs {
                this.visit_attribute(attr);
            }
            if let Some(lifetimes) = &expr.lifetimes {
                this.visit_bound_lifetimes(lifetimes);
            }
            for input in &expr.inputs {
                this.visit_pat(input);
            }
            this.visit_return_type(&expr.output);
            this.body(&expr.body, SyntaxKind::Closure);
        });
    }

    /// `body`, written as the body of a construct of kind `of`: a block there is that
    /// construct's.
    fn body(&mut self, body: &syn::Expr, of: SyntaxKind) {
        match body {
            syn::Expr::Block(block) => self.block_expr(block, Some(of)),
            body => self.visit_expr(body),
        }
    }

    /// The block `expr`, and what's written in it; the body of a construct of kind `of`,
    /// if it's one.
    fn block_expr(&mut self, expr: &syn::ExprBlock, of: Option<SyntaxKind>) {
        let mut parts = Vec::new();
        if let Some(label) = &expr.label {
            parts.push(self.part("label", "label", &label.name, 0));
        }
        if let Some(of) = of {
            parts.push(Part {
                role: "body_of".to_owned(),
                node: of.as_str().to_owned(),
                text: String::new(),
                children: 0,
            });
        }
        let site = self.site(SyntaxKind::Block, expr.block.brace_token.span.open(), parts);
        self.within(site, |this| visit::visit_expr_block(this, expr));
    }

    /// The `unsafe` code in what a `macro_rules!` written as `tokens` expands to: in each
    /// group after a `=>`.
    fn unsafe_in_transcribers(&mut self, tokens: TokenStream, floors: Floors) {
        let trees: Vec<TokenTree> = tokens.into_iter().collect();
        for (at, tree) in trees.iter().enumerate().skip(2) {
            let arrow = matches!(
                (&trees[at - 2], &trees[at - 1]),
                (TokenTree::Punct(eq), TokenTree::Punct(gt)) if eq.as_char() == '=' && gt.as_char() == '>'
            );
            if let (true, TokenTree::Group(transcriber)) = (arrow, tree) {
                self.unsafe_in_tokens(transcriber.stream(), floors);
            }
        }
    }

    /// Each `unsafe` block and `unsafe impl` written in `tokens`, which aren't parsed.
    fn unsafe_in_tokens(&mut self, tokens: TokenStream, floors: Floors) {
        let trees: Vec<TokenTree> = tokens.into_iter().collect();
        for (at, tree) in trees.iter().enumerate() {
            let brace = match (tree, trees.get(at + 1)) {
                (TokenTree::Group(group), _) => {
                    self.unsafe_in_tokens(group.stream(), floors);
                    continue;
                }
                (TokenTree::Ident(token), Some(TokenTree::Group(block)))
                    if token == "unsafe" && block.delimiter() == Delimiter::Brace =>
                {
                    Some(block)
                }
                (TokenTree::Ident(token), Some(TokenTree::Ident(next)))
                    if token == "unsafe" && next == "impl" =>
                {
                    None
                }
                _ => continue,
            };
            let of = match brace {
                Some(block) => self.part("of", "block", block, 0),
                None => self.part("of", "impl", tree, 0),
            };
            let site = self.site(SyntaxKind::Unsafe, tree.span(), vec![of]);
            let opens = brace.map(proc_macro2::Group::span_open);
            self.unsafe_code
                .push(Unsafe::in_tokens(site, tree.span(), opens, floors));
        }
    }

    fn macro_arguments(&mut self, mac: &syn::Macro) {
        self.record(&mac.path, PathKind::Macro);
        let parsed =
            Punctuated::<syn::Expr, syn::Token![,]>::parse_terminated.parse2(mac.tokens.clone());
        if let Ok(args) = parsed {
            for arg in &args {
                self.visit_expr(arg);
            }
        } else {
            self.scan_tokens(mac.tokens.clone());
            self.unsafe_in_tokens(mac.tokens.clone(), self.floors);
        }
    }
}

impl Extractor<'_> {
    fn trait_item(&mut self, item: &syn::TraitItem, vis: &syn::Visibility) {
        match item {
            syn::TraitItem::Fn(function) => {
                let mut declared = declared(&function.sig.ident, ItemKind::Function, vis);
                declared.is_unsafe = function.sig.unsafety.is_some();
                let ix = self.add_item(declared, &function.attrs);
                self.function(ix, &function.sig, function.default.as_ref());
            }
            syn::TraitItem::Const(constant) => {
                let ix = self.add_item(
                    declared(&constant.ident, ItemKind::Const, vis),
                    &constant.attrs,
                );
                let statement = Statement::of_item(&constant.attrs, constant.const_token.span);
                self.inside(ix, FxHashSet::default(), |this| {
                    this.visit_type(&constant.ty);
                    if let Some((_, default)) = &constant.default {
                        this.in_statement(Some(statement), |this| this.visit_expr(default));
                    }
                });
            }
            syn::TraitItem::Type(ty) => {
                let ix = self.add_item(declared(&ty.ident, ItemKind::Type, vis), &ty.attrs);
                self.inside(ix, FxHashSet::default(), |this| {
                    for bound in &ty.bounds {
                        this.visit_type_param_bound(bound);
                    }
                    if let Some((_, default)) = &ty.default {
                        this.visit_type(default);
                    }
                });
            }
            syn::TraitItem::Macro(mac) => {
                if let Some(items) = written_as::<syn::TraitItem>(&mac.mac) {
                    self.record(&mac.mac.path, PathKind::Macro);
                    for item in &items {
                        self.trait_item(item, vis);
                    }
                } else {
                    self.visit_macro(&mac.mac);
                }
            }
            _ => {}
        }
    }

    fn impl_item(&mut self, item: &syn::ImplItem) {
        match item {
            syn::ImplItem::Fn(function) => {
                let mut declared = declared(&function.sig.ident, ItemKind::Function, &function.vis);
                declared.is_unsafe = function.sig.unsafety.is_some();
                let ix = self.add_item(declared, &function.attrs);
                self.function(ix, &function.sig, Some(&function.block));
            }
            syn::ImplItem::Const(constant) => {
                let ix = self.add_item(
                    declared(&constant.ident, ItemKind::Const, &constant.vis),
                    &constant.attrs,
                );
                let statement = Statement::of_item(&constant.attrs, constant.const_token.span);
                self.inside(ix, FxHashSet::default(), |this| {
                    this.visit_type(&constant.ty);
                    this.in_statement(Some(statement), |this| this.visit_expr(&constant.expr));
                });
            }
            syn::ImplItem::Type(ty) => {
                let ix = self.add_item(declared(&ty.ident, ItemKind::Type, &ty.vis), &ty.attrs);
                self.inside(ix, FxHashSet::default(), |this| this.visit_type(&ty.ty));
            }
            syn::ImplItem::Macro(mac) => {
                if let Some(items) = written_as::<syn::ImplItem>(&mac.mac) {
                    self.record(&mac.mac.path, PathKind::Macro);
                    for item in &items {
                        self.impl_item(item);
                    }
                } else {
                    self.visit_macro(&mac.mac);
                }
            }
            _ => {}
        }
    }
}

/// Whether `pat` is, or holds, a literal: `"a"`, `1..=9`, `'a' | 'b'`, `(0, _)`.
/// The literals `pat` holds, also inside a variant's fields (`Some(b'/')`,
/// `Token { kind: '!', .. }`), a tuple's, a slice's, and an or-pattern's cases.
fn literals_of<'p>(pat: &'p syn::Pat, found: &mut Vec<&'p syn::Pat>) {
    match pat {
        syn::Pat::Lit(_) | syn::Pat::Range(_) => found.push(pat),
        syn::Pat::Or(or) => or.cases.iter().for_each(|p| literals_of(p, found)),
        syn::Pat::Paren(paren) => literals_of(&paren.pat, found),
        syn::Pat::Reference(reference) => literals_of(&reference.pat, found),
        syn::Pat::Tuple(tuple) => tuple.elems.iter().for_each(|p| literals_of(p, found)),
        syn::Pat::Slice(slice) => slice.elems.iter().for_each(|p| literals_of(p, found)),
        syn::Pat::TupleStruct(tuple) => tuple.elems.iter().for_each(|p| literals_of(p, found)),
        syn::Pat::Struct(fields) => fields
            .fields
            .iter()
            .for_each(|field| literals_of(&field.pat, found)),
        syn::Pat::Ident(ident) => {
            if let Some((_, subpat)) = &ident.subpat {
                literals_of(subpat, found);
            }
        }
        _ => {}
    }
}

/// What a `&` pattern refers to, past every `&`.
fn dereferenced(pat: &syn::Pat) -> &syn::Pat {
    match pat {
        syn::Pat::Reference(reference) => dereferenced(&reference.pat),
        pat => pat,
    }
}

/// A pattern's kind, and how many subpatterns it holds.
fn pattern_kind(pat: &syn::Pat) -> (&'static str, usize) {
    match pat {
        syn::Pat::Wild(_) => ("wild", 0),
        syn::Pat::Ident(ident) => ("ident", usize::from(ident.subpat.is_some())),
        syn::Pat::Lit(_) => ("lit", 0),
        syn::Pat::Range(_) => ("range", 0),
        syn::Pat::Path(_) => ("path", 0),
        syn::Pat::Tuple(tuple) => ("tuple", tuple.elems.len()),
        syn::Pat::TupleStruct(tuple) => ("tuple_struct", tuple.elems.len()),
        syn::Pat::Struct(fields) => ("struct", fields.fields.len()),
        syn::Pat::Slice(slice) => ("slice", slice.elems.len()),
        syn::Pat::Or(or) => ("or", or.cases.len()),
        syn::Pat::Reference(_) => ("reference", 1),
        syn::Pat::Paren(_) => ("paren", 1),
        syn::Pat::Rest(_) => ("rest", 0),
        syn::Pat::Macro(_) => ("macro", 0),
        syn::Pat::Type(_) => ("type", 1),
        syn::Pat::Const(_) => ("const", 0),
        _ => ("other", 0),
    }
}

/// An expression's kind: `call`, `path`, `method_call`.
fn expr_kind(expr: &syn::Expr) -> &'static str {
    match expr {
        syn::Expr::Call(_) => "call",
        syn::Expr::MethodCall(_) => "method_call",
        syn::Expr::Path(_) => "path",
        syn::Expr::Field(_) => "field",
        syn::Expr::Struct(_) => "struct",
        syn::Expr::Macro(_) => "macro",
        syn::Expr::Lit(_) => "lit",
        syn::Expr::Binary(_) => "binary",
        syn::Expr::Unary(_) => "unary",
        syn::Expr::Reference(_) => "reference",
        syn::Expr::Paren(_) => "paren",
        syn::Expr::Let(_) => "let",
        _ => "other",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn summary(source: &str) -> FileSummary {
        let summary = summarize(source.as_bytes());
        assert_eq!(summary.error, None);
        summary
    }

    fn paths(summary: &FileSummary) -> Vec<(String, PathKind)> {
        summary
            .paths
            .iter()
            .map(|path| (path.path.display(), path.kind))
            .collect()
    }

    #[test]
    fn items_nest_in_their_scopes() {
        let s = summary(
            "mod a { pub struct S; impl S { fn new() -> Self { S } } }\n#[cfg(test)]\nmod tests;",
        );
        let items: Vec<(&str, Scope)> = s
            .items
            .iter()
            .map(|item| (item.name.as_str(), item.scope))
            .collect();
        assert_eq!(
            items,
            [
                ("a", Scope::File),
                ("S", Scope::Item(0)),
                ("", Scope::Item(0)),
                ("new", Scope::Item(2)),
                ("tests", Scope::File),
            ]
        );
        assert!(s.items[4].cfg_test);
        assert_eq!(s.items[1].visibility, Visibility::Public);
        assert_eq!(s.items[4].line, 3);
    }

    /// Each construct as `kind@line role=node:text/children ... in <outer>`.
    fn syntax(source: &str) -> Vec<String> {
        summary(source)
            .syntax
            .iter()
            .map(|site| {
                let parts: Vec<String> = site
                    .parts
                    .iter()
                    .map(|p| format!(" {}={}:{}/{}", p.role, p.node, p.text, p.children))
                    .collect();
                let outer = site.outer.map_or_else(String::new, |o| format!(" in {o}"));
                format!(
                    "{}@{}{}{outer}",
                    site.kind.as_str(),
                    site.line,
                    parts.concat()
                )
            })
            .collect()
    }

    #[test]
    fn a_match_arm_has_its_pattern_guard_and_literals_in_its_match() {
        let found = syntax(
            "fn f(o: Ordering, n: u8) {\n\
             match o { Ordering::Less => {}, _ => {} }\n\
             match n { 0 | 1 if n > 0 => {}, other => {} }\n\
             match &[n][..] { &[a] => {}, ref all => {} }\n\
             match o { Some(b'/') => {}, Greater => {} }\n\
             }",
        );
        assert_eq!(
            found,
            [
                "match@2",
                "match_arm@2 pattern=path:Ordering::Less/0 in 0",
                // An arm's block, as each arm's here, is its body.
                "block@2 body_of=match_arm:/0 in 1",
                "match_arm@2 pattern=wild:_/0 in 0",
                "block@2 body_of=match_arm:/0 in 3",
                "match@3",
                "match_arm@3 pattern=or:0 | 1/2 guard=binary:n > 0/0 literal=lit:0/0 literal=lit:1/0 in 5",
                "block@3 body_of=match_arm:/0 in 6",
                "match_arm@3 pattern=ident:other/0 in 5",
                "block@3 body_of=match_arm:/0 in 8",
                "match@4",
                "match_arm@4 pattern=reference:&[a]/1 deref=slice:[a]/1 in 10",
                "block@4 body_of=match_arm:/0 in 11",
                "match_arm@4 pattern=ident:ref all/0 in 10",
                "ref_binding@4 binding=ident:ref all/0 in 13",
                "block@4 body_of=match_arm:/0 in 13",
                "match@5",
                "match_arm@5 pattern=tuple_struct:Some(b'/')/1 literal=lit:b'/'/0 in 16",
                "block@5 body_of=match_arm:/0 in 17",
                "match_arm@5 pattern=ident:Greater/0 in 16",
                "block@5 body_of=match_arm:/0 in 19",
            ]
        );
    }

    #[test]
    fn unsafe_has_the_comments_right_above_its_line_and_opening_it() {
        let found = syntax(
            "fn f() {\n\
             // SAFETY: the pointer is\n\
             // valid for the call.\n\
             let a = unsafe { g() };\n\
             // Something else.\n\
             \n\
             let b = unsafe { g() };\n\
             let c = unsafe { g() }; // SAFETY: as above.\n\
             let d = unsafe {\n\
             // SAFETY: as above.\n\
             g()\n\
             };\n\
             }",
        );
        assert_eq!(
            found,
            [
                "unsafe@4 of=block:{ g() }/1 comment=comment:valid for the call./0 comment=comment:SAFETY: the pointer is/0",
                "unsafe@7 of=block:{ g() }/1 comment=comment:Something else./0",
                "unsafe@8 of=block:{ g() }/1",
                "unsafe@9 of=block:/1 trailing=comment:SAFETY: as above./0 opening=comment:SAFETY: as above./0",
            ]
        );
    }

    #[test]
    fn a_glob_use_has_its_path() {
        let found = syntax("use a::*;\nuse rayon::prelude::*;\nuse b::{c::*, prelude::*};");
        assert_eq!(
            found,
            [
                "glob_use@1 path=path:a/1",
                "glob_use@2 path=path:rayon::prelude/2",
                "glob_use@3 path=path:b::c/2",
                "glob_use@3 path=path:b::prelude/2",
            ]
        );
    }

    #[test]
    fn use_trees_are_flattened() {
        let s = summary("pub use crate::a::{b, c::d as e, f::*, self};\nuse ::std::env;");
        let uses: Vec<(String, UseKind)> = s
            .uses
            .iter()
            .map(|u| (u.path.display(), u.kind.clone()))
            .collect();
        let named = |alias: &str| UseKind::Named {
            alias: alias.to_owned(),
        };
        assert_eq!(
            uses,
            [
                ("crate::a::b".to_owned(), named("b")),
                ("crate::a::c::d".to_owned(), named("e")),
                ("crate::a::f".to_owned(), UseKind::Glob),
                ("crate::a".to_owned(), named("a")),
                ("::std::env".to_owned(), named("env")),
            ]
        );
    }

    #[test]
    fn paths_carry_their_kind_and_locals_are_left_out() {
        let s = summary(
            "fn f(x: u8) -> Out { let y = helper(x); g::h(y); Thing::new(); std::env::var(\"A\"); y.go(); Out }",
        );
        assert_eq!(
            paths(&s),
            [
                ("u8".to_owned(), PathKind::Type),
                ("Out".to_owned(), PathKind::Type),
                ("helper".to_owned(), PathKind::Call),
                ("g::h".to_owned(), PathKind::Call),
                ("Thing::new".to_owned(), PathKind::Call),
                ("std::env::var".to_owned(), PathKind::Call),
                ("Out".to_owned(), PathKind::Value),
            ]
        );
        assert_eq!(s.method_calls[0].name, "go");
    }

    #[test]
    fn a_method_call_s_column_counts_bytes() {
        let s = summary("fn f() {\n    let n = \"é\".len() + x.len();\n}\n");
        let columns: Vec<u32> = s.method_calls.iter().map(|call| call.column).collect();
        // The first `len` is the 17th character and, after `é`'s two bytes, the 18th byte.
        assert_eq!(columns, [17, 27]);
    }

    #[test]
    fn macro_arguments_are_visited() {
        let s = summary(
            "fn f() { println!(\"{}\", a::b()); tracing::info!(field = %c::d(), \"msg\"); }",
        );
        assert_eq!(
            paths(&s),
            [
                ("println".to_owned(), PathKind::Macro),
                ("a::b".to_owned(), PathKind::Call),
                ("tracing::info".to_owned(), PathKind::Macro),
                ("c::d".to_owned(), PathKind::Value),
            ]
        );
    }

    #[test]
    fn impls_record_their_trait_and_self_type() {
        let s = summary("impl<T: Bound> fmt::Display for &Wrapper<T> {}");
        match &s.items[0].kind {
            ItemKind::Impl { self_type, trait_ } => {
                assert_eq!(
                    self_type.as_ref().map(RustPath::display).as_deref(),
                    Some("Wrapper")
                );
                assert_eq!(
                    trait_.as_ref().map(RustPath::display).as_deref(),
                    Some("fmt::Display")
                );
            }
            other => panic!("not an impl: {other:?}"),
        }
        assert_eq!(
            paths(&s),
            [
                ("Bound".to_owned(), PathKind::Type),
                ("fmt::Display".to_owned(), PathKind::Impl),
                ("Wrapper".to_owned(), PathKind::Impl),
                ("T".to_owned(), PathKind::Type),
            ]
        );
    }

    #[test]
    fn attributes_derives_and_unsafety_are_kept() {
        let s = summary(
            "#[derive(Debug, serde::Serialize)]\nstruct S;\n#[test]\nfn t() {}\n#[cfg(all(test, unix))]\nfn u() { unsafe {} }\n#[cfg(not(test))]\nfn v() {}",
        );
        assert_eq!(s.items[0].derives, ["Debug", "serde::Serialize"]);
        assert_eq!(s.items[1].attributes, ["test"]);
        assert!(s.items[2].cfg_test);
        assert!(!s.items[3].cfg_test);
        assert_eq!(s.unsafe_blocks, [Scope::Item(2)]);
    }

    #[test]
    fn a_file_that_does_not_parse_is_an_error() {
        let s = summarize(b"fn (");
        assert!(s.error.is_some());
        assert_eq!(s.items.len(), 0);
    }
}
