//! `anvil` on small Swift and C# projects: their languages detected, their names resolved
//! across files, and rules that read one file at a time kept with each file.

// The Rust project there isn't this test's.
#[allow(dead_code)]
mod common;

use std::path::Path;
use std::process::{Command, Output};

use common::{json, write};

/// `anvil` with `args`, checking in its own process.
fn anvil(root: &Path, home: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_anvil"))
        .args(["--root", root.to_str().unwrap()])
        .args(args)
        .env("ANVIL_HOME", home)
        .env("ANVIL_SERVER", "off")
        .output()
        .unwrap()
}

/// Where `rule` is broken, as `file:line`, the same with the cache and without.
fn found(root: &Path, home: &Path, rule: &str) -> Vec<String> {
    let of = |output: &Output| {
        let mut found: Vec<String> = json(output)["violations"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|v| v["rule"] == rule)
            .map(|v| format!("{}:{}", v["file"].as_str().unwrap(), v["line"]))
            .collect();
        found.sort();
        found
    };
    let cached = of(&anvil(root, home, &["check", "--format", "json"]));
    let fresh = of(&anvil(
        root,
        home,
        &["check", "--no-cache", "--format", "json"],
    ));
    assert_eq!(cached, fresh);
    cached
}

/// A `SwiftPM` package: `App` imports `Models`, which extends `User` in a second file.
fn swift_package() -> tempfile::TempDir {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    write(root, "Package.swift", "// swift-tools-version:5.9\n");
    write(
        root,
        "Sources/Models/User.swift",
        "public struct User {\n    public let name: String\n}\n",
    );
    write(
        root,
        "Sources/Models/User+Greeting.swift",
        "extension User {\n    public func greeting() -> String { \"Hi, \\(name)\" }\n}\n",
    );
    write(
        root,
        "Sources/App/main.swift",
        "import Models\n\nlet user = User(name: \"ada\")\nprint(user.greeting())\nlet n = Int(\"3\")!\n",
    );
    tmp
}

#[test]
fn swift_names_resolve_across_files_and_modules() {
    let tmp = swift_package();
    let root = tmp.path();
    let home = tempfile::tempdir().unwrap();
    write(
        root,
        ".anvil/rules/models-alone.dl",
        "% The app's code is the app's.\nref(From, To, _, File, Line), within(From, \"swift:Sources/App\"), within(To, \"swift:Sources/Models\")\n",
    );
    write(
        root,
        ".anvil/rules/no-print.dl",
        "% Log through the logger.\nref(_, \"print\", call, File, Line)\n",
    );
    assert_eq!(
        found(root, home.path(), "models-alone"),
        [
            "Sources/App/main.swift:1",
            "Sources/App/main.swift:3",
            "Sources/App/main.swift:4"
        ]
    );
    assert_eq!(
        found(root, home.path(), "no-print"),
        ["Sources/App/main.swift:4"]
    );

    let query = anvil(
        root,
        home.path(),
        &[
            "query",
            "--format",
            "json",
            "ref(F, T, method, _, _), symbol(T, method, \"greeting\")",
        ],
    );
    assert!(query.status.success(), "{query:?}");
    assert_eq!(
        json(&query),
        serde_json::json!([{
            "F": "Sources/App/main.swift",
            "T": "Sources/Models/User+Greeting.swift#User.greeting"
        }])
    );
}

#[test]
fn a_rule_that_reads_swifts_syntax_checks_each_file_and_keeps_what_it_finds() {
    let tmp = swift_package();
    let root = tmp.path();
    let home = tempfile::tempdir().unwrap();
    write(
        root,
        ".anvil/rules/no-force.dl",
        "% No force unwraps.\nswift:syntax(_, force_unwrap, File, Line)\n",
    );
    assert_eq!(
        found(root, home.path(), "no-force"),
        ["Sources/App/main.swift:5"]
    );
    write(
        root,
        "Sources/Models/User.swift",
        "public struct User {\n    public let name: String\n    var first: Character { name.first! }\n}\n",
    );
    assert_eq!(
        found(root, home.path(), "no-force"),
        ["Sources/App/main.swift:5", "Sources/Models/User.swift:3"]
    );

    let checked = json(&anvil(root, home.path(), &["check", "--format", "json"]));
    assert_eq!(
        checked["files"]["computed"], 0,
        "nothing is summarized again: {checked}"
    );

    let facts = anvil(
        root,
        home.path(),
        &[
            "facts",
            "--file",
            "Sources/Models/User.swift",
            "swift:syntax",
        ],
    );
    let facts = String::from_utf8_lossy(&facts.stdout);
    assert!(
        facts.contains("swift:syntax(\"Sources/Models/User.swift#User.first\", \"force_unwrap\", \"Sources/Models/User.swift\", 3)."),
        "{facts}"
    );

    write(
        root,
        ".anvil/rules/mixed.dl",
        "% Mixed.\nswift:syntax(S, _, File, Line), ref(S, _, _, File, Line)\n",
    );
    let mixed = anvil(root, home.path(), &["check"]);
    assert!(
        String::from_utf8_lossy(&mixed.stderr).contains("which is the project's"),
        "{mixed:?}"
    );
}

/// A solution of two projects: a service in one uses a record and an interface in the
/// other through a `using`.
fn csharp_solution() -> tempfile::TempDir {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    write(root, "App.sln", "\n");
    write(root, "src/Models/Models.csproj", "<Project />\n");
    write(
        root,
        "src/Models/User.cs",
        "namespace App.Models;\n\npublic record User(string Email);\n\npublic interface IStore\n{\n    Task SaveAsync(User user);\n}\n",
    );
    write(root, "src/Services/Services.csproj", "<Project />\n");
    write(
        root,
        "src/Services/UserService.cs",
        "using App.Models;\nusing M = App.Models;\n\nnamespace App.Services;\n\npublic sealed class UserService(IStore store)\n{\n    // Saves the user\n    public async void Save(M.User user)\n    {\n        try { await store.SaveAsync(user); }\n        catch { }\n        Console.WriteLine(user.Email);\n    }\n}\n",
    );
    tmp
}

#[test]
fn csharp_names_resolve_through_namespaces_usings_and_aliases() {
    let tmp = csharp_solution();
    let root = tmp.path();
    let home = tempfile::tempdir().unwrap();
    write(
        root,
        ".anvil/rules/uses.dl",
        "% What the services use of the models.\nref(From, To, Kind, File, Line), within(From, \"cs:src/Services\"), within(To, \"cs:src/Models\")\n",
    );
    write(
        root,
        ".anvil/rules/console.dl",
        "% Log through ILogger.\nref(_, \"Console.WriteLine\", call, File, Line)\n",
    );
    let checked = json(&anvil(root, home.path(), &["check", "--format", "json"]));
    let mut uses: Vec<String> = checked["violations"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|v| v["rule"] == "uses")
        .map(|v| {
            let b = &v["bindings"];
            format!(
                "{} {} {}",
                v["line"],
                b["Kind"].as_str().unwrap(),
                b["To"].as_str().unwrap()
            )
        })
        .collect();
    uses.sort();
    assert_eq!(
        uses,
        [
            "11 method src/Models/User.cs#IStore.SaveAsync",
            "6 type src/Models/User.cs#IStore",
            "9 type src/Models/User.cs#User"
        ]
    );
    assert_eq!(
        found(root, home.path(), "console"),
        ["src/Services/UserService.cs:13"]
    );
}

#[test]
fn a_rule_that_reads_csharps_syntax_checks_each_file() {
    let tmp = csharp_solution();
    let root = tmp.path();
    let home = tempfile::tempdir().unwrap();
    write(
        root,
        ".anvil/rules/async-void.dl",
        "% Return a Task.\ncs:syntax(_, async_void, File, Line)\n",
    );
    write(
        root,
        ".anvil/rules/swallowed.dl",
        "% Don't swallow exceptions.\ncs:syntax(_, empty_catch, File, Line)\n",
    );
    write(
        root,
        ".anvil/rules/narration.dl",
        "% Say why.\ncs:comment(C, _, Text, File, Line), startsWith(Text, \"Saves\")\n",
    );
    assert_eq!(
        found(root, home.path(), "async-void"),
        ["src/Services/UserService.cs:9"]
    );
    assert_eq!(
        found(root, home.path(), "swallowed"),
        ["src/Services/UserService.cs:12"]
    );
    assert_eq!(
        found(root, home.path(), "narration"),
        ["src/Services/UserService.cs:8"]
    );
}

#[test]
fn languages_named_in_anvil_toml_are_read_where_none_is_detected() {
    let tmp = csharp_solution();
    let root = tmp.path();
    std::fs::remove_file(root.join("App.sln")).unwrap();
    let home = tempfile::tempdir().unwrap();
    write(
        root,
        ".anvil/rules/async-void.dl",
        "% Return a Task.\ncs:syntax(_, async_void, File, Line)\n",
    );
    assert_eq!(found(root, home.path(), "async-void"), Vec::<String>::new());
    write(root, "anvil.toml", "[project]\nlanguages = [\"csharp\"]\n");
    assert_eq!(
        found(root, home.path(), "async-void"),
        ["src/Services/UserService.cs:9"]
    );
}

/// The rules `examples/<pack>` has, copied into `root`'s `.anvil/rules`, by name.
fn copy_pack(root: &Path, pack: &str) -> Vec<String> {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../examples")
        .join(pack)
        .join("rules");
    let mut names = Vec::new();
    for entry in std::fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        let name = path.file_stem().unwrap().to_str().unwrap().to_owned();
        let text = std::fs::read_to_string(&path).unwrap();
        write(root, &format!(".anvil/rules/{name}.dl"), &text);
        names.push(name);
    }
    names.sort();
    names
}

/// The rules that found something in `root`.
fn rules_found(root: &Path, home: &Path) -> Vec<String> {
    let output = anvil(root, home, &["check", "--format", "json"]);
    let mut rules: Vec<String> = json(&output)["violations"]
        .as_array()
        .unwrap_or_else(|| panic!("{output:?}"))
        .iter()
        .map(|v| v["rule"].as_str().unwrap().to_owned())
        .collect();
    rules.sort();
    rules.dedup();
    rules
}

const DEEP: &str = "if a { if b { if c { if d { if e { go() } } } } }";

#[test]
fn every_rule_of_the_swift_pack_finds_what_it_says() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    let home = tempfile::tempdir().unwrap();
    let rules = copy_pack(root, "swift");
    write(root, "Package.swift", "// swift-tools-version:5.9\n");
    write(
        root,
        "Sources/App/App.swift",
        &format!(
            "// TODO: fix later\nfunc run() throws {{\n    // This used to call the old API\n    let x = Int(\"3\")!\n    print(x)\n    do {{ try go() }} catch {{}}\n    // A legacy shim.\n    {DEEP}\n}}\n"
        ),
    );
    assert_eq!(rules_found(root, home.path()), rules);
}

#[test]
fn every_rule_of_the_csharp_pack_finds_what_it_says() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    let home = tempfile::tempdir().unwrap();
    let rules = copy_pack(root, "csharp");
    write(root, "App.sln", "\n");
    write(root, "src/App/App.csproj", "<Project />\n");
    write(
        root,
        "src/App/Service.cs",
        &format!(
            "// TODO: fix later\npublic class Service\n{{\n    // This used to call the old API\n    public async void Fire() {{ var r = Load().Result; try {{ Go(); }} catch {{ }} Console.WriteLine(r); }}\n#pragma warning disable CS1591\n    // A legacy shim.\n    void Deep() {{ {} }}\n}}\n",
            DEEP.replace("if a", "if (a)")
                .replace("if b", "if (b)")
                .replace("if c", "if (c)")
                .replace("if d", "if (d)")
                .replace("if e", "if (e)")
                .replace("go()", "Go();")
        ),
    );
    assert_eq!(rules_found(root, home.path()), rules);
}
