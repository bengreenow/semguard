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
    let output = Command::new(env!("CARGO_BIN_EXE_anvil"))
        .args(["--root", root.to_str().unwrap()])
        .args(["query", "--no-cache", "--format", "json", &query])
        .env("ANVIL_HOME", home.path())
        .env("ANVIL_SERVER", "off")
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
    write(root, "anvil.toml", "[rules]\npacks = [\"go\"]\n");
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
    write(root, "anvil.toml", "[rules]\npacks = [\"java\"]\n");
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
