//! TypeScript (RFD0004): a check over the fact database, kept up to date file by file,
//! answers what a check from nothing answers.

// The Rust project there isn't this test's.
#[allow(dead_code)]
mod common;

use std::path::Path;
use std::process::{Command, Output};

use common::{json, write};

fn semguard(root: &Path, home: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_semguard"))
        .args(["--root", root.to_str().unwrap()])
        .args(args)
        .env("SEMGUARD_HOME", home)
        .env("SEMGUARD_SERVER", "off")
        .output()
        .unwrap()
}

/// A TypeScript project whose `ui` and `data` directories import each other.
fn project() -> tempfile::TempDir {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    write(root, "package.json", "{ \"name\": \"demo\" }\n");
    write(
        root,
        "src/ui/button.ts",
        "import { load } from '../data/load';\nexport function Button() { return load(); }\n",
    );
    write(
        root,
        "src/data/load.ts",
        "import { Button } from '../ui/button';\nexport function load() { return Button; }\n",
    );
    write(
        root,
        "src/main.ts",
        "import { Button } from './ui/button';\nimport { missing } from './nowhere';\nButton();\nmissing();\n",
    );
    write(
        root,
        ".semguard/rules/no-directory-cycles.dl",
        "% Directories must not depend on each other in a cycle.\nscc(Parent, Scc, _), scc_member(Scc, Dir), symbol(Dir, directory, _)\n",
    );
    write(
        root,
        ".semguard/rules/unresolved-imports.dl",
        "% Relative imports resolve.\nts:unresolved(File, Specifier)\n",
    );
    write(
        root,
        ".semguard/rules/no-calls-into-ui.dl",
        "% Only `ui` calls into `ui`.\nref(From, To, call, File, Line), within(To, \"src/ui\"), !within(From, \"src/ui\")\n",
    );
    tmp
}

/// The violations of a check, each as its rule and bindings, sorted.
fn violations(output: &Output) -> Vec<String> {
    let report = json(output);
    let mut found: Vec<String> = report["violations"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| format!("{} {}", v["rule"].as_str().unwrap(), v["bindings"]))
        .collect();
    found.sort();
    found
}

/// The project's violations from its fact database, and from nothing: they must agree.
fn checked(root: &Path, home: &Path) -> (Vec<String>, serde_json::Value) {
    let warm = semguard(root, home, &["check", "--format", "json"]);
    let cold = semguard(root, home, &["check", "--no-cache", "--format", "json"]);
    let found = violations(&warm);
    assert_eq!(
        found,
        violations(&cold),
        "the database answers what a check from nothing does"
    );
    (found, json(&warm))
}

fn rules(found: &[String]) -> Vec<&str> {
    let mut rules: Vec<&str> = found.iter().map(|v| v.split(' ').next().unwrap()).collect();
    rules.sort_unstable();
    rules
}

#[test]
fn the_database_follows_every_change() {
    let tmp = project();
    let home = tempfile::tempdir().unwrap();
    let root = tmp.path();

    let (found, report) = checked(root, home.path());
    assert_eq!(
        rules(&found),
        // `load.ts` names `Button` but doesn't call it.
        [
            "no-calls-into-ui",
            "no-directory-cycles",
            "no-directory-cycles",
            "unresolved-imports"
        ],
        "{found:#?}"
    );
    // package.json is kept to see imports move, but isn't counted: as without the database.
    assert_eq!(report["files"]["computed"], 3, "three sources");
    assert_eq!(report["files"]["total"], 3);

    // Nothing changed: nothing is read again.
    let (_, report) = checked(root, home.path());
    assert_eq!(report["files"]["computed"], 0);

    // Breaking the cycle: one file extracted again.
    write(
        root,
        "src/data/load.ts",
        "export function load() { return 1; }\n",
    );
    let (found, report) = checked(root, home.path());
    assert_eq!(report["files"]["computed"], 1);
    assert!(
        !found.iter().any(|v| v.starts_with("no-directory-cycles")),
        "{found:#?}"
    );

    // The import that didn't resolve now does: `main.ts` is extracted again though it
    // didn't change.
    write(root, "src/nowhere.ts", "export function missing() {}\n");
    let (found, report) = checked(root, home.path());
    assert_eq!(report["files"]["computed"], 2, "the new file, and main.ts");
    assert_eq!(
        report["files"]["total"], 4,
        "main.ts counted once, as computed: {}",
        report["files"]
    );
    assert!(
        !found.iter().any(|v| v.starts_with("unresolved-imports")),
        "{found:#?}"
    );

    // A file removed is forgotten.
    std::fs::remove_file(root.join("src/ui/button.ts")).unwrap();
    let (found, _) = checked(root, home.path());
    assert!(
        !found.iter().any(|v| v.contains("src/ui/button.ts#")),
        "{found:#?}"
    );
}

#[test]
fn query_and_facts_read_the_database() {
    let tmp = project();
    let home = tempfile::tempdir().unwrap();
    let output = semguard(
        tmp.path(),
        home.path(),
        &[
            "query",
            "--format",
            "json",
            "ts:import(\"src/main.ts\", Local, Target, _, _)",
        ],
    );
    let answers = json(&output);
    let mut targets: Vec<String> = answers
        .as_array()
        .unwrap()
        .iter()
        .map(|a| a["Target"].as_str().unwrap().to_owned())
        .collect();
    targets.sort();
    assert_eq!(targets, ["./nowhere", "src/ui/button.ts"]);

    let output = semguard(tmp.path(), home.path(), &["facts", "ts:export"]);
    let facts = String::from_utf8_lossy(&output.stdout);
    assert!(
        facts.contains("ts:export(\"src/data/load.ts\", \"load\", \"src/data/load.ts#load\")."),
        "{facts}"
    );
}

#[test]
fn a_rule_that_reads_syntax_checks_each_file_and_keeps_what_it_finds() {
    let tmp = project();
    let root = tmp.path();
    let home = tempfile::tempdir().unwrap();
    let (_, report) = checked(root, home.path());
    let files = report["files"]["computed"].as_u64().unwrap();

    write(
        root,
        ".semguard/rules/no-calls.dl",
        "% No calls.\nts:expr(_, _, call, Text, File, Line)\n",
    );
    let (found, report) = checked(root, home.path());
    let calls = |found: &[String]| found.iter().filter(|v| v.starts_with("no-calls ")).count();
    assert_eq!(calls(&found), 3, "Button(), load(), missing(): {found:?}");
    assert_eq!(
        report["files"]["computed"], 0,
        "checked, not extracted again: {report}"
    );

    // What the rule found is kept: from the database, a check finds it again, and
    // nothing's checked again.
    let (again, report) = checked(root, home.path());
    assert_eq!(again, found);
    assert_eq!(report["files"]["computed"], 0);
    assert!(
        report["rules_ms"]["files.no-calls"].as_f64().unwrap() < 1.0,
        "{report}"
    );

    // A changed file is checked again, alone.
    write(
        root,
        "src/main.ts",
        "import { Button } from './ui/button';\nButton();\n",
    );
    let (found, report) = checked(root, home.path());
    assert_eq!(calls(&found), 2, "missing() is gone: {found:?}");
    assert_eq!(report["files"]["computed"], 1, "{report}");

    // Without the rule, what it found is forgotten.
    std::fs::remove_file(root.join(".semguard/rules/no-calls.dl")).unwrap();
    let (found, report) = checked(root, home.path());
    assert_eq!(calls(&found), 0, "{found:?}");
    assert_eq!(report["files"]["computed"], 0, "{report}");
    assert!(files > 0);
}

#[test]
fn human_output_shows_each_finding_once_from_changed_and_cached_files() {
    let tmp = project();
    let root = tmp.path();
    let home = tempfile::tempdir().unwrap();
    write(
        root,
        ".semguard/rules/no-calls.dl",
        "% No calls.\nts:expr(_, _, call, Text, File, Line)\n",
    );

    let assert_calls = |flags: &[&str], count| {
        let mut args = vec!["check"];
        args.extend_from_slice(flags);
        let output = semguard(root, home.path(), &args);
        assert_eq!(output.status.code(), Some(1), "{output:?}");
        let text = String::from_utf8(output.stdout).unwrap();
        assert_eq!(text.matches("error[no-calls]:").count(), count, "{text}");
    };
    assert_calls(&["--no-cache"], 3);
    assert_calls(&[], 3);
    assert_calls(&[], 3);
    write(root, "src/main.ts", "export function run() {}\n");
    assert_calls(&[], 1);
}

#[test]
fn a_file_s_syntax_is_never_kept_but_can_be_asked_for() {
    let tmp = project();
    let root = tmp.path();
    let home = tempfile::tempdir().unwrap();
    write(
        root,
        ".semguard/rules/no-calls.dl",
        "% No calls.\nts:expr(_, _, call, Text, File, Line)\n",
    );
    checked(root, home.path());

    let facts = semguard(root, home.path(), &["facts"]);
    let facts = String::from_utf8_lossy(&facts.stdout);
    assert!(facts.contains("ts:import("), "{facts}");
    assert!(
        !facts.contains("ts:expr("),
        "a file's syntax isn't kept: {facts}"
    );
    let asked = semguard(root, home.path(), &["facts", "ts:expr"]);
    assert!(!asked.status.success());
    assert!(
        String::from_utf8_lossy(&asked.stderr).contains("--file"),
        "{asked:?}"
    );

    let one = semguard(
        root,
        home.path(),
        &["facts", "--file", "src/main.ts", "ts:expr"],
    );
    assert!(one.status.success(), "{one:?}");
    let one = String::from_utf8_lossy(&one.stdout);
    assert_eq!(
        one.lines().filter(|l| l.contains("call")).count(),
        2,
        "{one}"
    );
    assert!(one.lines().all(|l| l.starts_with("ts:expr(")), "{one}");

    // A query that reads syntax is answered file by file.
    let query = semguard(
        root,
        home.path(),
        &[
            "query",
            "--format",
            "json",
            "ts:expr(_, _, call, Text, File, _)",
        ],
    );
    assert!(query.status.success(), "{query:?}");
    let answers = json(&query);
    assert_eq!(answers.as_array().unwrap().len(), 3, "{answers}");
}

#[test]
fn a_rule_reads_one_file_or_the_project_not_both() {
    let tmp = project();
    let root = tmp.path();
    let home = tempfile::tempdir().unwrap();
    write(
        root,
        ".semguard/rules/called-often.dl",
        "% Calls to what's used a lot.\nts:expr(_, _, call, Text, File, _), fan_in(File, N), N > 10\n",
    );
    let output = semguard(root, home.path(), &["check"]);
    assert_eq!(output.status.code(), Some(2), "{output:?}");
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("fan_in"), "{stderr}");
}

/// A project of Python and TypeScript: the rules read Python's facts in memory and
/// TypeScript's in the database, together, whichever holds more of them.
#[test]
fn a_rule_reads_the_facts_in_memory_and_the_database_together() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    write(root, "package.json", "{ \"name\": \"demo\" }\n");
    write(
        root,
        "web/app.ts",
        "export function start() { return 1; }\n",
    );
    write(root, "pyproject.toml", "[project]\nname = \"demo\"\n");
    for module in ["one", "two", "three"] {
        write(
            root,
            &format!("demo/{module}.py"),
            "def a():\n    return 1\n\ndef b():\n    return a()\n\nclass C:\n    def d(self):\n        return b()\n",
        );
    }
    write(
        root,
        ".semguard/rules/functions.dl",
        "% Every function, wherever it's defined.\nsymbol(S, function, _), defined_at(S, File, Line)\n",
    );
    let home = tempfile::tempdir().unwrap();
    let (found, _) = checked(root, home.path());
    let files: std::collections::BTreeSet<&str> = found
        .iter()
        .filter_map(|v| v.split("\"File\":\"").nth(1)?.split('"').next())
        .collect();
    assert_eq!(
        files.into_iter().collect::<Vec<_>>(),
        ["demo/one.py", "demo/three.py", "demo/two.py", "web/app.ts"],
        "{found:#?}"
    );
}

#[test]
fn vue_single_file_components_are_discovered_resolved_and_focused() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    write(root, "package.json", "{ \"name\": \"vue-demo\" }\n");
    write(
        root,
        "src/data/api.ts",
        "export function fetchUser() { return 1; }\n",
    );
    write(
        root,
        "src/ui/Badge.vue",
        "<template><span class=\"badge\" /></template>\n",
    );
    write(
        root,
        "src/ui/Profile.vue",
        "<template>\n  <Badge />\n</template>\n\n\
         <script lang=\"ts\">\n\
         export interface ProfileProps { id: number }\n\
         </script>\n\n\
         <script setup lang=\"ts\">\n\
         import { fetchUser } from '../data/api';\n\
         import Badge from './Badge.vue';\n\
         const user = fetchUser();\n\
         </script>\n",
    );
    write(
        root,
        "src/main.ts",
        "import Profile from './ui/Profile.vue';\nexport const root = Profile;\n",
    );
    write(
        root,
        ".semguard/rules/no-ui-to-data.dl",
        "% UI files must not import from data.\n\
         ts:import(File, _, Target, _, Line), within(File, \"src/ui\"), within(Target, \"src/data\")\n",
    );
    write(
        root,
        ".semguard/rules/no-fetch-calls.dl",
        "% Do not call fetchUser directly.\n\
         ts:expr(E, _, call, \"fetchUser\", File, Line)\n",
    );

    let home = tempfile::tempdir().unwrap();
    let (found, report) = checked(root, home.path());
    assert_eq!(report["files"]["total"], 4, "two .ts and two .vue files");
    assert_eq!(
        rules(&found),
        ["no-fetch-calls", "no-ui-to-data"],
        "{found:#?}"
    );

    let violations = report["violations"].as_array().unwrap();
    let import_hit = violations
        .iter()
        .find(|v| v["rule"] == "no-ui-to-data")
        .unwrap();
    assert_eq!(import_hit["file"], "src/ui/Profile.vue");
    assert_eq!(import_hit["line"], 10);

    let call_hit = violations
        .iter()
        .find(|v| v["rule"] == "no-fetch-calls")
        .unwrap();
    assert_eq!(call_hit["file"], "src/ui/Profile.vue");
    assert_eq!(call_hit["line"], 12);
    assert_eq!(call_hit["span"]["start"]["line"], 12);
    assert_eq!(call_hit["span"]["snippet"], "fetchUser()");

    // A .ts file importing a .vue file resolves to that .vue file with no parse errors.
    let output = semguard(
        root,
        home.path(),
        &[
            "query",
            "--format",
            "json",
            "ts:import(\"src/main.ts\", _, Target, _, Line)",
        ],
    );
    let answers = json(&output);
    assert_eq!(answers.as_array().unwrap().len(), 1, "{answers}");
    assert_eq!(answers[0]["Target"], "src/ui/Profile.vue");
    assert_eq!(answers[0]["Line"], 1);
}

fn vue_template_project() -> tempfile::TempDir {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    write(root, "package.json", "{ \"name\": \"vue-templates\" }\n");
    write(
        root,
        "src/ui/UsedCard.vue",
        "<template><div /></template>\n",
    );
    write(
        root,
        "src/ui/UnusedCard.vue",
        "<template><div /></template>\n",
    );
    write(
        root,
        "src/ui/Page.vue",
        "<template>\n\
           <Tabs>\n\
             <TabPanel>\n\
               <UsedCard />\n\
             </TabPanel>\n\
           </Tabs>\n\
           <TabPanel />\n\
           <ul>\n\
             <li v-for=\"a in xs\" :key=\"a\">{{ a }}</li>\n\
             <li v-for=\"b in ys\">{{ b }}</li>\n\
           </ul>\n\
           <button>Save</button>\n\
         </template>\n\n\
         <script setup lang=\"ts\">\n\
         import UsedCard from './UsedCard.vue';\n\
         import UnusedCard from './UnusedCard.vue';\n\
         const xs = [1];\n\
         const ys = [2];\n\
         </script>\n",
    );
    write(
        root,
        ".semguard/rules/unused-vue-component-import.dl",
        "% Imported .vue component must be rendered in the template.\n\
         ts:import(File, Local, Target, default, Line), matchesRegex(Target, \"[.]vue$\"), !vue:tag(File, Local, _)\n",
    );
    write(
        root,
        ".semguard/rules/v-for-requires-key.dl",
        "% Elements with v-for must bind :key.\n\
         has_v_for(Tag) :-\n\
           vue:parent(Dir, Tag), vue:node(Dir, \"directive_attribute\", _, _, _),\n\
           vue:parent(Name, Dir), vue:node(Name, \"directive_name\", _, _, _), vue:text(Name, \"v-for\").\n\
         has_key(Tag) :-\n\
           vue:parent(Dir, Tag), vue:node(Dir, \"directive_attribute\", _, _, _),\n\
           vue:parent(Sigil, Dir), vue:node(Sigil, \":\", _, _, _),\n\
           vue:parent(Val, Dir), vue:node(Val, \"directive_value\", _, _, _), vue:text(Val, \"key\").\n\
         ts:file(File), vue:node(Tag, \"start_tag\", Line, _, _), has_v_for(Tag), !has_key(Tag)\n",
    );
    write(
        root,
        ".semguard/rules/tabpanel-inside-tabs.dl",
        "% TabPanel must be rendered inside Tabs.\n\
         ancestor(Child, Anc) :- vue:parent(Child, Anc).\n\
         ancestor(Child, Anc) :- vue:parent(Child, Mid), ancestor(Mid, Anc).\n\
         el_tag(El, Name) :-\n\
           vue:parent(Tag, El), vue:parent(N, Tag), vue:node(N, \"tag_name\", _, _, _), vue:text(N, Name).\n\
         in_tabs(El) :- ancestor(El, Anc), el_tag(Anc, \"Tabs\").\n\
         ts:file(File), vue:node(El, \"element\", Line, _, _), el_tag(El, \"TabPanel\"), !in_tabs(El)\n",
    );
    write(
        root,
        ".semguard/rules/no-raw-button.dl",
        "% Use the design-system button instead of raw <button>.\n\
         vue:tag(File, \"button\", Line)\n",
    );
    tmp
}

#[test]
fn vue_template_rules_check_directives_nesting_and_unused_component_imports() {
    let tmp = vue_template_project();
    let home = tempfile::tempdir().unwrap();
    let (found, report) = checked(tmp.path(), home.path());
    assert_eq!(
        rules(&found),
        [
            "no-raw-button",
            "tabpanel-inside-tabs",
            "unused-vue-component-import",
            "v-for-requires-key",
        ],
        "{found:#?}"
    );

    let violations = report["violations"].as_array().unwrap();

    let unused = violations
        .iter()
        .find(|v| v["rule"] == "unused-vue-component-import")
        .unwrap();
    assert_eq!(unused["file"], "src/ui/Page.vue");
    assert_eq!(unused["line"], 17);

    let v_for = violations
        .iter()
        .find(|v| v["rule"] == "v-for-requires-key")
        .unwrap();
    assert_eq!(v_for["file"], "src/ui/Page.vue");
    assert_eq!(v_for["line"], 10);
    assert_eq!(v_for["span"]["start"]["line"], 10);
    assert_eq!(v_for["span"]["snippet"], "<li v-for=\"b in ys\">");

    let panel = violations
        .iter()
        .find(|v| v["rule"] == "tabpanel-inside-tabs")
        .unwrap();
    assert_eq!(panel["file"], "src/ui/Page.vue");
    assert_eq!(panel["line"], 7);
    assert_eq!(panel["span"]["snippet"], "<TabPanel />");

    let raw_btn = violations
        .iter()
        .find(|v| v["rule"] == "no-raw-button")
        .unwrap();
    assert_eq!(raw_btn["file"], "src/ui/Page.vue");
    assert_eq!(raw_btn["line"], 12);
}
