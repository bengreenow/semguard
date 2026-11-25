//! Each file's facts, from fixtures written to a temporary project.

use std::path::Path;

use anvil_graph::{FactSet, FactValue};
use anvil_ts::{Imports, extract};

fn project(files: &[(&str, &str)]) -> tempfile::TempDir {
    let tmp = tempfile::tempdir().unwrap();
    for (path, text) in files {
        let path = tmp.path().join(path);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }
    tmp
}

fn facts_of(root: &Path, path: &str) -> FactSet {
    let text = std::fs::read_to_string(root.join(path)).unwrap();
    extract(&Imports::new(root), None, path, &text)
}

fn rows(facts: &FactSet, relation: &str) -> Vec<String> {
    let mut rows: Vec<String> = facts
        .get(relation)
        .iter()
        .map(|row| {
            row.iter()
                .map(|value| match value {
                    FactValue::Str(text) => text.to_string(),
                    FactValue::Int(number) => number.to_string(),
                })
                .collect::<Vec<_>>()
                .join(" ")
        })
        .collect();
    rows.sort();
    rows
}

#[test]
fn declarations_are_symbols_of_their_file() {
    let tmp = project(&[(
        "src/ui/button.tsx",
        "export interface Props { label: string }\n\
         export type Size = 's' | 'm';\n\
         export enum Tone { Loud, Quiet }\n\
         const DEFAULT = 's';\n\
         export const render = (p: Props) => p.label;\n\
         export class Button {\n  size = DEFAULT;\n  click() { return render({ label: '' }); }\n  #secret() {}\n}\n\
         export default function () {}\n",
    )]);
    let facts = facts_of(tmp.path(), "src/ui/button.tsx");
    assert_eq!(
        rows(&facts, "symbol"),
        [
            "src/ui/button.tsx module button.tsx",
            "src/ui/button.tsx#Button class Button",
            "src/ui/button.tsx#Button.#secret method #secret",
            "src/ui/button.tsx#Button.click method click",
            "src/ui/button.tsx#Button.size field size",
            "src/ui/button.tsx#DEFAULT variable DEFAULT",
            "src/ui/button.tsx#Props interface Props",
            "src/ui/button.tsx#Size type Size",
            "src/ui/button.tsx#Tone enum Tone",
            "src/ui/button.tsx#default function default",
            "src/ui/button.tsx#render function render",
        ]
    );
    let within = rows(&facts, "within");
    for expected in [
        "src/ui/button.tsx#Button.click src/ui/button.tsx#Button",
        "src/ui/button.tsx#Button.click src/ui/button.tsx",
        "src/ui/button.tsx#Button.click src/ui",
        "src/ui/button.tsx#Button.click .",
        "src/ui/button.tsx src",
    ] {
        assert!(within.contains(&expected.to_owned()), "{expected}");
    }
    assert!(rows(&facts, "parent").contains(&"src/ui/button.tsx src/ui".to_owned()));
    assert!(
        rows(&facts, "defined_at")
            .contains(&"src/ui/button.tsx#Button.click src/ui/button.tsx 8".to_owned())
    );
}

#[test]
fn references_in_a_file_are_from_their_declaration() {
    let tmp = project(&[(
        "a.ts",
        "function helper(n: number) { return n; }\n\
         export function main() {\n  const x = helper(1);\n  console.log(x);\n  return new Map();\n}\n",
    )]);
    let refs = rows(&facts_of(tmp.path(), "a.ts"), "ref");
    assert_eq!(
        refs,
        [
            "a.ts#main Map call a.ts 5",
            "a.ts#main a.ts#helper call a.ts 3",
            "a.ts#main console value a.ts 4",
        ],
        "parameters and locals aren't references"
    );
}

#[test]
fn imports_name_what_another_file_declares_without_reading_it() {
    let tmp = project(&[
        (
            "tsconfig.json",
            r#"{ "compilerOptions": { "baseUrl": ".", "paths": { "@/*": ["src/*"] } } }"#,
        ),
        (
            "src/lib/math.ts",
            "export const add = (a: number, b: number) => a + b;\n",
        ),
        (
            "src/lib/index.ts",
            "export { add as plus } from './math';\nexport * from './math';\n",
        ),
        (
            "src/app.ts",
            "import { add } from './lib/math';\n\
             import * as lib from '@/lib/index';\n\
             import type { Thing } from './missing';\n\
             import React from 'react';\n\
             import './side';\n\
             export function run(t: Thing) { return add(1, lib.plus(2, 3)) && React; }\n\
             export async function lazy() { return import('./lib/math'); }\n",
        ),
        ("src/side.ts", "\n"),
    ]);
    let facts = facts_of(tmp.path(), "src/app.ts");
    assert_eq!(
        rows(&facts, "ts:import"),
        [
            "src/app.ts  src/lib/math.ts *",
            "src/app.ts  src/side.ts *",
            "src/app.ts React react default",
            "src/app.ts Thing ./missing Thing",
            "src/app.ts add src/lib/math.ts add",
            "src/app.ts lib src/lib/index.ts *",
        ]
    );
    let refs = rows(&facts, "ref");
    for expected in [
        "src/app.ts src/lib/math.ts#add use src/app.ts 1",
        "src/app.ts#run src/lib/math.ts#add call src/app.ts 6",
        // A namespace's member is the file's export of that name.
        "src/app.ts#run src/lib/index.ts#plus value src/app.ts 6",
        "src/app.ts#run react#default value src/app.ts 6",
        "src/app.ts#run ./missing#Thing type src/app.ts 6",
        "src/app.ts src/side.ts use src/app.ts 5",
        "src/app.ts src/lib/math.ts use src/app.ts 7",
    ] {
        assert!(
            refs.contains(&expected.to_owned()),
            "{expected} in {refs:#?}"
        );
    }
    assert_eq!(rows(&facts, "ts:unresolved"), ["src/app.ts ./missing"]);
    // References into the project lift to `src`'s children, once each; an unresolved
    // import isn't the project's, so lifts to nothing.
    assert_eq!(
        rows(&facts, "dep"),
        ["src src/app.ts src/lib", "src src/app.ts src/side.ts"]
    );
}

#[test]
fn a_js_specifier_names_a_declaration_file() {
    let tmp = project(&[
        ("src/api.d.ts", "export declare function f(): void;\n"),
        ("test/a.ts", "import { f } from '../src/api.js';\nf();\n"),
    ]);
    let facts = facts_of(tmp.path(), "test/a.ts");
    assert_eq!(
        rows(&facts, "ts:resolved"),
        ["test/a.ts ../src/api.js src/api.d.ts"]
    );
}

#[test]
fn an_export_under_another_name_is_a_symbol_referring_to_what_it_exports() {
    let tmp = project(&[
        ("src/lib/math.ts", "export const add = 1;\n"),
        (
            "src/lib/index.ts",
            "const local = 2;\nexport { local as two };\nexport { add as plus } from './math';\nexport * from './math';\n",
        ),
    ]);
    let facts = facts_of(tmp.path(), "src/lib/index.ts");
    assert_eq!(
        rows(&facts, "ts:export"),
        ["src/lib/index.ts two src/lib/index.ts#local"]
    );
    assert_eq!(
        rows(&facts, "ts:reexport"),
        [
            "src/lib/index.ts * src/lib/math.ts *",
            "src/lib/index.ts plus src/lib/math.ts add",
        ]
    );
    let refs = rows(&facts, "ref");
    assert!(refs.contains(
        &"src/lib/index.ts#two src/lib/index.ts#local use src/lib/index.ts 2".to_owned()
    ));
    assert!(
        refs.contains(
            &"src/lib/index.ts#plus src/lib/math.ts#add use src/lib/index.ts 3".to_owned()
        )
    );
    assert!(refs.contains(&"src/lib/index.ts src/lib/math.ts use src/lib/index.ts 4".to_owned()));
    let symbols = rows(&facts, "symbol");
    assert!(symbols.contains(&"src/lib/index.ts#plus export plus".to_owned()));
}

#[test]
fn a_file_that_doesn_t_parse_keeps_its_errors() {
    let tmp = project(&[("bad.ts", "export function (\n")]);
    let facts = facts_of(tmp.path(), "bad.ts");
    assert_eq!(
        rows(&facts, "ts:parse_error"),
        [
            "bad.ts 1 Expected function name",
            "bad.ts 2 Expected `)` but found `EOF`"
        ]
    );
    assert_eq!(
        rows(&facts, "symbol"),
        ["bad.ts module bad.ts"],
        "nothing but the file"
    );
}

#[test]
fn an_overloaded_member_is_one_symbol() {
    let tmp = project(&[(
        "a.d.ts",
        "export declare class C {\n  run(a: string): void;\n  run(a: number): void;\n}\n",
    )]);
    let facts = facts_of(tmp.path(), "a.d.ts");
    assert_eq!(
        rows(&facts, "symbol"),
        [
            "a.d.ts module a.d.ts",
            "a.d.ts#C class C",
            "a.d.ts#C.run method run"
        ]
    );
    let within = rows(&facts, "within");
    let mut unique = within.clone();
    unique.dedup();
    assert_eq!(within, unique, "each fact once");
}

#[test]
fn method_calls_are_by_name() {
    let tmp = project(&[(
        "a.ts",
        "export function f(xs: number[]) {\n  return xs.map(String).join(',');\n}\n",
    )]);
    assert_eq!(
        rows(&facts_of(tmp.path(), "a.ts"), "ts:method_call"),
        ["a.ts#f join a.ts 2", "a.ts#f map a.ts 2"]
    );
}
