//! How deep each pack's library says control flow nests in a declaration (RFD0023): each
//! construct the pack counts is a level, an `else if` continues its `if`, and a
//! declaration's nesting stops at the declarations written in it.

// The Rust project there isn't this test's.
#[allow(dead_code)]
mod common;

use std::path::Path;
use std::process::Command;

use common::{json, write};

/// Each declaration of the project at `root` whose control flow nests, and how deep, as
/// the library's `relation` has it.
fn nesting(root: &Path, relation: &str) -> Vec<(String, i64)> {
    let home = tempfile::tempdir().unwrap();
    let query = format!("{relation}(F, D)");
    let output = Command::new(env!("CARGO_BIN_EXE_semguard"))
        .args(["--root", root.to_str().unwrap()])
        .args(["query", "--no-cache", "--format", "json", &query])
        .env("SEMGUARD_HOME", home.path())
        .env("SEMGUARD_SERVER", "off")
        .output()
        .unwrap();
    assert!(output.status.success(), "{output:?}");
    let mut found: Vec<(String, i64)> = json(&output)
        .as_array()
        .unwrap()
        .iter()
        .map(|row| {
            let declaration = row["F"].as_str().unwrap().to_owned();
            (declaration, row["D"].as_i64().unwrap())
        })
        .collect();
    found.sort();
    found
}

fn depths(expected: &[(&str, i64)]) -> Vec<(String, i64)> {
    expected
        .iter()
        .map(|&(declaration, depth)| (declaration.to_owned(), depth))
        .collect()
}

const GO: &str = r"package nest

func flat() int { return 1 }

func ifs(n int) int {
	if n > 0 {
		return 1
	}
	return 0
}

func elseIfs(n int) int {
	if n > 2 {
		return 3
	} else if n > 1 {
		return 2
	} else if n > 0 {
		if n == 1 {
			return 1
		}
	}
	return 0
}

func loops(ns []int, c chan int) int {
	for _, n := range ns {
		switch n {
		case 1:
			var v interface{} = n
			switch v.(type) {
			case int:
				select {
				case <-c:
					return n
				}
			}
		}
	}
	return 0
}

func closure(ns []int) func() int {
	if len(ns) > 0 {
		return func() int {
			if ns[0] > 0 {
				return 1
			}
			return 0
		}
	}
	return nil
}

var handler = func(n int) int {
	if n > 0 {
		return 1
	}
	return 0
}
";

#[test]
fn go_nests_a_level_at_each_if_for_switch_and_select_but_not_at_an_else_if() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    write(root, "semguard.toml", "[rules]\npacks = [\"go\"]\n");
    write(root, "go.mod", "module example.com/nest\n\ngo 1.22\n");
    write(root, "nest.go", GO);
    assert_eq!(
        nesting(root, "go_nesting"),
        depths(&[
            // A function literal nests in the function it's written in.
            ("nest.go#closure", 2),
            ("nest.go#elseIfs", 2),
            ("nest.go#handler", 1),
            ("nest.go#ifs", 1),
            // `for` > `switch` > type `switch` > `select`.
            ("nest.go#loops", 4),
        ])
    );
}

const JAVA: &str = r#"package app;

class Nest {
    static {
        if (true) { if (true) { } }
    }

    int flat() { return 1; }

    int ifs(int n) {
        if (n > 0) { return 1; }
        return 0;
    }

    int elseIfs(int n) {
        if (n > 2) {
            return 3;
        } else if (n > 1) {
            return 2;
        } else if (n > 0) {
            if (n == 1) { return 1; }
        }
        return 0;
    }

    int loops(int[] ns) {
        for (int i = 0; i < 1; i++) {
            for (int n : ns) {
                while (n > 0) {
                    do { n--; } while (n > 5);
                }
            }
        }
        return 0;
    }

    int tries(int n) {
        try {
            switch (n) {
                case 1:
                    try (java.io.StringReader r = new java.io.StringReader("")) { return 1; }
                default:
                    return 0;
            }
        } catch (Exception e) {
            return 0;
        }
    }

    Runnable lambda(int n) {
        if (n > 0) {
            return () -> { if (n > 1) { } };
        }
        return null;
    }

    Object anonymous(boolean b) {
        if (b) {
            return new Object() {
                @Override
                public String toString() {
                    if (true) { return ""; }
                    return "";
                }
            };
        }
        return null;
    }
}
"#;

#[test]
fn java_nests_a_level_at_each_if_loop_switch_and_try_but_not_at_an_else_if() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    write(root, "semguard.toml", "[rules]\npacks = [\"java\"]\n");
    write(root, "pom.xml", "<project></project>\n");
    write(root, "src/Nest.java", JAVA);
    assert_eq!(
        nesting(root, "java_nesting"),
        depths(&[
            ("src/Nest.java#Nest.anonymous", 1),
            // A method of a class written in another is its own: the `if` around the
            // class is its method's, not this one's.
            ("src/Nest.java#Nest.anonymous.toString", 1),
            ("src/Nest.java#Nest.elseIfs", 2),
            ("src/Nest.java#Nest.ifs", 1),
            // A lambda nests in the method it's written in.
            ("src/Nest.java#Nest.lambda", 2),
            // `for` > enhanced `for` > `while` > `do`.
            ("src/Nest.java#Nest.loops", 4),
            // `try` > `switch` > `try` with resources; a `catch` is its `try`'s.
            ("src/Nest.java#Nest.tries", 3),
            // A type's initializer isn't measured: `Nest` has none.
        ])
    );
}

const SWIFT: &str = r#"func flat() -> Int { 1 }

func ifs(_ n: Int) -> Int {
    if n > 0 { return 1 }
    return 0
}

func elseIfs(_ n: Int) -> Int {
    if n > 2 {
        return 3
    } else if n > 1 {
        return 2
    } else if n > 0 {
        if n == 1 { return 1 }
    }
    return 0
}

func loops(_ ns: [Int]) -> Int {
    for n in ns {
        var m = n
        while m > 0 {
            repeat {
                m -= 1
            } while m > 5
        }
    }
    return 0
}

func branches(_ n: Int?) throws -> Int {
    guard let n = n else { return 0 }
    switch n {
    case 1:
        do {
            try check(n)
        } catch {
            if n > 0 { return 1 }
        }
    default:
        return 0
    }
    return 0
}

func check(_ n: Int) throws {}

func guards(_ n: Int?, _ verbose: Bool) -> Int {
    guard let n = n else {
        if verbose { print("none") }
        return 0
    }
    return n
}

func closures(_ ns: [Int]) -> [Int] {
    ns.map { n in
        if n > 0 { return n }
        return 0
    }
}

func outer(_ n: Int) -> Int {
    if n > 0 {
        func inner() -> Int {
            if n > 1 { return 1 }
            return 0
        }
        return inner()
    }
    return 0
}
"#;

/// Top-level code, which isn't a declaration's.
const SWIFT_MAIN: &str = r#"if CommandLine.arguments.count > 1 {
    if CommandLine.arguments[1] == "-v" {
        print(outer(1))
    }
}
"#;

#[test]
fn swift_nests_a_level_at_each_if_guard_loop_switch_do_and_closure_but_not_at_an_else_if() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    write(root, "semguard.toml", "[rules]\npacks = [\"swift\"]\n");
    write(root, "Package.swift", "// swift-tools-version:5.9\n");
    write(root, "Sources/App/Nest.swift", SWIFT);
    write(root, "Sources/App/main.swift", SWIFT_MAIN);
    assert_eq!(
        nesting(root, "swift_nesting"),
        depths(&[
            // `switch` > `do` > the `if` in its `catch`; the `guard` is a level of its own.
            ("Sources/App/Nest.swift#branches", 3),
            // A closure is a level.
            ("Sources/App/Nest.swift#closures", 2),
            ("Sources/App/Nest.swift#elseIfs", 2),
            // A `guard` is a level: the `if` in its `else` is two deep.
            ("Sources/App/Nest.swift#guards", 2),
            ("Sources/App/Nest.swift#ifs", 1),
            // `for` > `while` > `repeat`.
            ("Sources/App/Nest.swift#loops", 3),
            // A function written in another is its own.
            ("Sources/App/Nest.swift#outer", 1),
            ("Sources/App/Nest.swift#outer.inner", 1),
            // `main.swift`'s top-level code isn't measured.
        ])
    );
}

const CSHARP: &str = r"using System;

class Nest
{
    int Flat() => 1;

    int Ifs(int n)
    {
        if (n > 0) { return 1; }
        return 0;
    }

    int ElseIfs(int n)
    {
        if (n > 2) { return 3; }
        else if (n > 1) { return 2; }
        else if (n > 0) { if (n == 1) { return 1; } }
        return 0;
    }

    int Loops(int[] ns)
    {
        for (var i = 0; i < 1; i++)
        {
            foreach (var n in ns)
            {
                var m = n;
                while (m > 0)
                {
                    do { m--; } while (m > 5);
                }
            }
        }
        return 0;
    }

    int Branches(int n, object o)
    {
        try
        {
            switch (n)
            {
                case 1:
                    lock (o)
                    {
                        using (var d = new System.IO.MemoryStream())
                        {
                            return n switch { 1 => 1, _ => 0 };
                        }
                    }
            }
        }
        catch (Exception)
        {
            return 0;
        }
        return 0;
    }

    Func<int, int> Lambdas(int n)
    {
        if (n > 0)
        {
            return m => { if (m > 0) { return 1; } return 0; };
        }
        Func<int, int> f = delegate (int m) { return m; };
        return f;
    }

    Func<int, int> Delegates()
    {
        return delegate (int m) { if (m > 0) { return 1; } return 0; };
    }

    int Outer(int n)
    {
        if (n > 0)
        {
            int Inner() { if (n > 1) { return 1; } return 0; }
            return Inner();
        }
        return 0;
    }
}
";

/// Top-level statements, which aren't a declaration's.
const CSHARP_PROGRAM: &str = r#"if (args.Length > 1)
{
    if (args[1] == "-v")
    {
        Console.WriteLine("v");
    }
}
"#;

#[test]
fn csharp_nests_a_level_at_each_if_loop_switch_try_lock_using_and_lambda_but_not_at_an_else_if() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    write(root, "semguard.toml", "[rules]\npacks = [\"csharp\"]\n");
    write(root, "App.sln", "\n");
    write(root, "App.csproj", "<Project />\n");
    write(root, "Nest.cs", CSHARP);
    write(root, "Program.cs", CSHARP_PROGRAM);
    assert_eq!(
        nesting(root, "csharp_nesting"),
        depths(&[
            // `try` > `switch` > `lock` > `using` > a `switch` expression; a `catch` is its
            // `try`'s.
            ("Nest.cs#Nest.Branches", 5),
            ("Nest.cs#Nest.Delegates", 2),
            ("Nest.cs#Nest.ElseIfs", 2),
            ("Nest.cs#Nest.Ifs", 1),
            // A lambda and an anonymous method are levels.
            ("Nest.cs#Nest.Lambdas", 3),
            // `for` > `foreach` > `while` > `do`.
            ("Nest.cs#Nest.Loops", 4),
            // A local function is its own.
            ("Nest.cs#Nest.Outer", 1),
            ("Nest.cs#Nest.Outer.Inner", 1),
            // `Program.cs`'s top-level statements aren't measured.
        ])
    );
}

const PYTHON: &str = r#"import contextlib


def flat():
    return 1


def ifs(n):
    if n > 0:
        return 1
    return 0


def elifs(n):
    if n > 2:
        return 3
    elif n > 1:
        return 2
    elif n > 0:
        if n == 1:
            return 1
    return 0


def loops(ns):
    for n in ns:
        while n > 0:
            with contextlib.suppress(ValueError):
                n -= 1
    return 0


def branches(n):
    try:
        match n:
            case 1:
                if n:
                    return 1
    except ValueError:
        if n:
            return 0
    return 0


def closures(ns):
    if ns:
        def inner(n):
            if n:
                return 1
            return 0
        return [inner(n) for n in ns if n]
    return lambda n: n if n else 0


class Box:
    if True:
        if True:
            size = 1

    def method(self, n):
        for i in range(n):
            pass


if __name__ == "__main__":
    if True:
        print(flat())
"#;

#[test]
fn python_nests_a_level_at_each_if_loop_with_match_and_try() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    write(root, "semguard.toml", "[rules]\npacks = [\"python\"]\n");
    write(root, "pyproject.toml", "[project]\nname = \"nest\"\n");
    write(root, "nest.py", PYTHON);
    assert_eq!(
        nesting(root, "py_nesting"),
        depths(&[
            // A class's own code isn't measured; its methods' is.
            ("nest.py#Box.method", 1),
            // `try` > `match` > `if`; an `except` is its `try`'s.
            ("nest.py#branches", 3),
            // A comprehension and a lambda aren't levels, and a function written in
            // another is its own.
            ("nest.py#closures", 1),
            ("nest.py#closures.inner", 1),
            // `elif`s are their `if`'s.
            ("nest.py#elifs", 2),
            ("nest.py#ifs", 1),
            // `for` > `while` > `with`.
            ("nest.py#loops", 3),
            // The module's own code isn't measured.
        ])
    );
}

const RUST: &str = r"pub fn flat() -> u8 {
    1
}

pub fn ifs(n: u8) -> u8 {
    if n > 0 {
        return 1;
    }
    0
}

pub fn else_ifs(n: u8) -> u8 {
    if n > 2 {
        3
    } else if n > 1 {
        if n > 1 { 2 } else { 1 }
    } else {
        0
    }
}

pub fn condition(xs: &[u8]) -> u8 {
    if xs.iter().any(|x| *x > 0) { 1 } else { 0 }
}

pub fn scrutinee(xs: &[u8]) -> usize {
    match xs.iter().position(|x| *x == 0) {
        Some(at) => at,
        None => 0,
    }
}

pub fn arms(n: u8) -> u8 {
    match n {
        0 => {
            if n == 0 { 1 } else { 2 }
        }
        _ => 0,
    }
}

pub fn guards(n: u8, xs: &[u8]) -> u8 {
    match n {
        m if xs.iter().any(|x| *x == m) => 1,
        _ => 0,
    }
}

pub fn labeled(n: u8) -> u8 {
    match n {
        0 => 'found: {
            break 'found 1;
        }
        _ => 0,
    }
}

pub fn loops(n: u8) {
    loop {
        while n > 0 {
            for i in 0..n {
                if i > 0 {
                    return;
                }
            }
        }
    }
}

pub fn closures(n: u8) -> u8 {
    let pick = |x: u8| {
        if x > 0 { x } else { 0 }
    };
    pick(n)
}

pub fn blocks(n: u8) -> u8 {
    let x = {
        unsafe {
            let _later = async { 1 };
            n
        }
    };
    x
}

pub fn macros(xs: &[u8]) {
    assert!(xs.iter().all(|x| {
        if *x > 0 { true } else { false }
    }));
    if xs.is_empty() {
        return;
    }
}

pub fn outer(n: u8) -> u8 {
    if n > 0 {
        fn inner(n: u8) -> u8 {
            if n > 1 { 2 } else { 1 }
        }
        inner(n)
    } else {
        0
    }
}

pub static TABLE: std::sync::LazyLock<u8> = std::sync::LazyLock::new(|| {
    if true { 1 } else { 0 }
});

pub struct Thing;

impl Thing {
    pub fn method(&self) {
        for _ in 0..1 {}
    }
}
";

#[test]
fn rust_nests_a_level_at_each_block_branch_arm_loop_closure_and_unsafe_or_async_block() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    write(root, "semguard.toml", "[rules]\npacks = [\"rust\"]\n");
    write(
        root,
        "Cargo.toml",
        "[package]\nname = \"nest\"\nversion = \"0.1.0\"\nedition = \"2024\"\n",
    );
    write(root, "src/lib.rs", RUST);
    assert_eq!(
        nesting(root, "rust_nesting"),
        depths(&[
            ("nest::Thing::method", 1),
            // An arm's block is the arm's.
            ("nest::arms", 2),
            // A block > `unsafe` > `async`.
            ("nest::blocks", 3),
            // A closure's block is the closure's.
            ("nest::closures", 2),
            // An `if`'s condition is outside its branches.
            ("nest::condition", 1),
            // An `else if`'s branches are as deep as its `if`'s.
            ("nest::else_ifs", 2),
            // An arm's guard is in the arm.
            ("nest::guards", 2),
            ("nest::ifs", 1),
            // A labeled block is a level, even as an arm's body.
            ("nest::labeled", 2),
            // `loop` > `while` > `for` > `if`.
            ("nest::loops", 4),
            // What a macro call's arguments hold isn't counted.
            ("nest::macros", 1),
            // A function written in another is its own.
            ("nest::outer", 1),
            ("nest::outer::inner", 1),
            // A `match`'s scrutinee is outside its arms.
            ("nest::scrutinee", 1),
            // A static's initializer isn't measured.
        ])
    );
}
