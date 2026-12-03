// Stamps the universal rules into each language's pack (RFD0025): the bugs every language
// can write the same way, read from the fields its grammar names (`left`, `right`,
// `operator`, `condition`, `alternative`), so one rule serves every grammar that has
// them. A pack gets the rules its grammar can show; its fixture breaks each one.
//
//   node scripts/universal-rules.ts          every pack below
//   node scripts/universal-rules.ts go c     the packs named
import { mkdirSync, readdirSync, rmSync, writeFileSync } from "node:fs";
import { join } from "node:path";

type Rule =
  | "identical-operands"
  | "self-assignment"
  | "duplicate-condition"
  | "assignment-in-condition"
  | "invisible-unicode"
  | "hardcoded-secret";

// What every pack whose syntax has text and comments gets.
const text: Rule[] = ["invisible-unicode", "hardcoded-secret"];
// What a pack whose grammar names an operator's sides and an `if`'s parts gets.
const code: Rule[] = [...text, "identical-operands", "self-assignment", "duplicate-condition"];

// Each pack: its relations' prefix, and its rules.
const packs: Record<string, { prefix: string; rules: Rule[] }> = {
  asm: { prefix: "asm", rules: text },
  bash: { prefix: "bash", rules: [...text, "identical-operands", "duplicate-condition"] },
  c: { prefix: "c", rules: [...code, "assignment-in-condition"] },
  carbon: { prefix: "carbon", rules: text },
  clojure: { prefix: "clojure", rules: text },
  cpp: { prefix: "cpp", rules: [...code, "assignment-in-condition"] },
  crystal: { prefix: "crystal", rules: text },
  csharp: { prefix: "cs", rules: [...code, "assignment-in-condition"] },
  d: { prefix: "d", rules: text },
  dart: { prefix: "dart", rules: text },
  datalog: { prefix: "datalog", rules: text },
  elixir: { prefix: "elixir", rules: text },
  erlang: { prefix: "erlang", rules: [...text, "identical-operands"] },
  fortran: { prefix: "fortran", rules: [...text, "identical-operands", "self-assignment"] },
  fsharp: { prefix: "fsharp", rules: text },
  gdscript: { prefix: "gdscript", rules: text },
  gleam: { prefix: "gleam", rules: [...text, "identical-operands"] },
  go: { prefix: "go", rules: code },
  haskell: { prefix: "haskell", rules: text },
  java: { prefix: "java", rules: [...code, "assignment-in-condition"] },
  json: { prefix: "json", rules: text },
  julia: { prefix: "julia", rules: text },
  kotlin: { prefix: "kotlin", rules: [...text, "identical-operands", "self-assignment"] },
  lean: { prefix: "lean", rules: text },
  lua: { prefix: "lua", rules: [...text, "identical-operands"] },
  make: { prefix: "make", rules: text },
  mojo: { prefix: "mojo", rules: text },
  nix: { prefix: "nix", rules: [...text, "identical-operands", "duplicate-condition"] },
  objc: { prefix: "objc", rules: [...text, "self-assignment", "assignment-in-condition"] },
  ocaml: { prefix: "ocaml", rules: [...text, "identical-operands"] },
  odin: { prefix: "odin", rules: [...text, "identical-operands"] },
  perl: { prefix: "perl", rules: [...text, "identical-operands", "self-assignment"] },
  php: { prefix: "php", rules: [...code, "assignment-in-condition"] },
  prolog: { prefix: "prolog", rules: text },
  proto: { prefix: "proto", rules: text },
  python: { prefix: "py", rules: text },
  rescript: { prefix: "rescript", rules: [...text, "identical-operands"] },
  ruby: { prefix: "ruby", rules: code },
  rust: { prefix: "rust", rules: ["invisible-unicode"] },
  spock: { prefix: "spock", rules: ["invisible-unicode"] },
  sql: { prefix: "sql", rules: [...text, "identical-operands"] },
  swift: { prefix: "swift", rules: text },
  toml: { prefix: "toml", rules: text },
  verse: { prefix: "verse", rules: text },
  wasm: { prefix: "wasm", rules: ["invisible-unicode"] },
  yaml: { prefix: "yaml", rules: text },
  zig: { prefix: "zig", rules: [...text, "identical-operands"] },
  zsh: { prefix: "zsh", rules: text },
};

// A file of tests, or of their data: a rule about what ships leaves it alone.
const tests = `(^|/)(tests?|spec|specs|__tests__|testdata|fixtures?)/|_test[.]|[.]test[.]|_spec[.]|[.]spec[.]|Tests?[.][a-z]+$`;

const sides = `% The two sides of a binary node, as its grammar names them.
sides(B, X, Y) :- L:parent(X, B, "left", _), L:parent(Y, B, "right", _).
sides(B, X, Y) :- L:parent(X, B, "lhs", _), L:parent(Y, B, "rhs", _).`;

const rules: Record<Rule, string> = {
  "identical-operands": `% The same code on both sides of a comparison, or of a logical or arithmetic operator.
%
% \`a.x == a.x\`, \`n - n\`, \`ok && ok\`: the result is fixed, so one side is a slip for what
% was meant. lintbook's eq-op; staticcheck SA4000, Clippy eq_op, Error Prone SelfEquals
% (RFD0025). A bare name compared with itself (\`x != x\`) is left alone, as it's how a NaN
% is told apart, and so is a side that calls something, which may answer differently each
% time (\`rand() - rand()\`). An assignment or binding isn't an operator here, though it
% may be written \`=\` (SQL's and OCaml's \`=\` compares). Tests are left alone: they compare a value with itself on
% purpose.
fixed("=="). fixed("!="). fixed("==="). fixed("!=="). fixed("<"). fixed(">"). fixed("<=").
fixed(">="). fixed("&&"). fixed("||"). fixed("and"). fixed("or"). fixed("-"). fixed("/").
fixed("%"). fixed("~="). fixed("/="). fixed("=:="). fixed("=/="). fixed("<>"). fixed("xor").
fixed("andalso"). fixed("orelse"). fixed(".eq."). fixed(".ne."). fixed(".and."). fixed(".or.").
fixed("-eq"). fixed("-ne"). fixed("-lt"). fixed("-gt"). fixed("=").
% Comparisons a NaN answers differently, of a value with itself.
nan_check("=="). nan_check("!="). nan_check("==="). nan_check("!=="). nan_check("~=").
nan_check("/="). nan_check("<>"). nan_check(".eq."). nan_check(".ne.").
${sides}
operator(B, Op) :- L:parent(O, B, "operator", _), L:text(O, Op).
operator(B, Op) :- L:parent(_, B, "lhs", _), L:parent(O, B, "", 1), L:text(O, Op).
same(B, X, Op) :-
  sides(B, X, Y),
  L:shape(X, Shape),
  L:shape(Y, Shape),
  operator(B, Op),
  fixed(Op),
  L:node(B, Kind, _, _, _),
  !matchesRegex(Kind, "assign|let|binding|declaration|definition|match_expr").
bare(X) :- L:node(X, Kind, _, _, 0), matchesRegex(Kind, "identifier|name|variable").
within_side(X, X) :- same(_, X, _).
within_side(X, C) :- within_side(X, P), L:parent(C, P, _, _).
% A call with its arguments: Ruby's \`o.total\` is a call too, but reads an attribute.
calls(X) :-
  within_side(X, C),
  L:node(C, Kind, _, _, _),
  matchesRegex(Kind, "call|invocation|application|apply"),
  L:parent(A, C, _, _),
  L:node(A, ArgKind, _, _, _),
  matchesRegex(ArgKind, "argument|arguments|args").
found(File, Line) :-
  L:file(File),
  !matchesRegex(File, "${tests}"),
  same(B, X, Op),
  !calls(X),
  L:node(B, _, Line, _, _),
  !nan_bare(X, Op).
nan_bare(X, Op) :- bare(X), nan_check(Op).
found(File, Line)
`,
  "self-assignment": `% A name or field assigned to itself: \`x = x\`, \`self.total = self.total\`.
%
% It changes nothing, so it's a slip for another name (\`this.x = x\`). lintbook's
% self-assignment; staticcheck SA4018, ESLint no-self-assign, clang -Wself-assign
% (RFD0025). Compound assignments (\`x += x\`) are left alone: they change the value.
${sides}
compound(A) :- L:parent(O, A, "operator", _), L:text(O, Op), Op != "=".
assignment(A) :-
  L:node(A, Kind, _, _, _),
  matchesRegex(Kind, "assign"),
  !matchesRegex(Kind, "augmented|operator_assignment|compound"),
  !compound(A).
found(File, Line) :-
  L:file(File),
  assignment(A),
  sides(A, X, Y),
  L:shape(X, Shape),
  L:shape(Y, Shape),
  L:node(A, _, Line, _, _).
found(File, Line)
`,
  "duplicate-condition": `% An \`if\`, \`else if\` chain that tests the same condition twice.
%
% The second branch can never run: the first one took every case it would. lintbook's
% ifs-same-cond; Clippy ifs_same_cond, clang-tidy bugprone-branch-clone (RFD0025). An \`if\`
% with an initializer (Go's \`if x := f(); x > 0\`) is left alone: its condition reads
% something new each time.
condition(I, C) :- L:parent(C, I, "condition", _), !L:parent(_, I, "initializer", _).
% The branch after \`I\` in its chain: its \`alternative\`, the \`if\` an \`else\` holds, or an
% \`elif\` it holds.
next(I, J) :- condition(I, _), L:parent(J, I, "alternative", _), condition(J, _).
next(I, J) :- condition(I, _), L:parent(A, I, "alternative", _), L:parent(J, A, _, _), condition(J, _).
% An \`elif\` whose grammar doesn't name its condition (Bash's) has it after the keyword.
condition(J, C) :-
  L:node(J, Kind, _, _, _),
  matchesRegex(Kind, "^(elif|elsif|else_if|elseif)"),
  !L:parent(_, J, "condition", _),
  L:parent(C, J, "", 1).
next(I, J) :-
  condition(I, _),
  L:parent(J, I, _, _),
  L:node(J, Kind, _, _, _),
  matchesRegex(Kind, "^(elif|elsif|else_if|elseif)"),
  condition(J, _).
member(I, I) :- condition(I, _).
member(R, J) :- member(R, I), next(I, J).
tested(R, J, Shape) :- member(R, J), condition(J, C), L:shape(C, Shape).
found(File, Line) :-
  L:file(File),
  tested(R, I, Shape),
  tested(R, J, Shape),
  I < J,
  L:node(J, _, Line, _, _).
found(File, Line)
`,
  "assignment-in-condition": `% An assignment written as an \`if\`'s condition: \`if (x = y)\`.
%
% It's \`==\` with one \`=\` missing: the branch is taken whenever \`y\` is true, and \`x\` is
% overwritten. An assignment wrapped in a second pair of parentheses, \`if ((x = next()))\`,
% says it's on purpose, as clang's -Wparentheses and RuboCop's
% Lint/AssignmentInCondition read it (RFD0025).
plain(A) :-
  L:node(A, Kind, _, _, _),
  matchesRegex(Kind, "^assignment"),
  !compound(A).
compound(A) :- L:parent(O, A, "operator", _), L:text(O, Op), Op != "=".
found(File, Line) :-
  L:file(File),
  L:node(I, Kind, Line, _, _),
  matchesRegex(Kind, "^if"),
  L:parent(C, I, "condition", _),
  L:parent(A, C, _, _),
  plain(A).
found(File, Line) :-
  L:file(File),
  L:node(I, Kind, Line, _, _),
  matchesRegex(Kind, "^if"),
  L:parent(A, I, "condition", _),
  plain(A).
found(File, Line)
`,
  "invisible-unicode": `% A bidirectional control or zero-width character in code, a string or a comment.
%
% The code then reads differently from how it runs: Trojan Source, CVE-2021-42574. lintbook's
% invisible-characters; rustc's text_direction_codepoint, Ruff PLE2502 (RFD0025). The
% joiners (U+200C, U+200D) are left alone: scripts and emoji are written with them.
written(File, Line, T) :- L:file(File), L:node(I, _, Line, _, 0), L:text(I, T).
written(File, Line, T) :- L:file(File), L:text_line(_, Line, T).
written(File, Line, T) :- L:comment(_, _, T, File, Line).
found(File, Line) :-
  written(File, Line, T),
  matchesRegex(T, "[\\x{202A}-\\x{202E}\\x{2066}-\\x{2069}\\x{200B}\\x{2060}\\x{FEFF}]").
found(File, Line)
`,
  "hardcoded-secret": `% A credential written into the code: a key in a format its issuer gives it.
%
% Code is read, copied and pushed where keys mustn't be; an agent pasting one in is the
% costliest slip it makes. Only the issuers' own prefixes are matched (AWS's \`AKIA\`,
% GitHub's \`ghp_\`, a PEM private key's header), never a guess at what looks random, so
% the rule doesn't cry wolf (RFD0025). Tests, and AWS's documented \`EXAMPLE\` keys, are
% left alone.
written(File, Line, T) :- L:file(File), L:node(I, _, Line, _, 0), L:text(I, T).
written(File, Line, T) :- L:file(File), L:text_line(_, Line, T).
written(File, Line, T) :- L:comment(_, _, T, File, Line).
key(File, Line, T) :- written(File, Line, T), !matchesRegex(File, "${tests}").
found(File, Line) :- key(File, Line, T), matchesRegex(T, "-----BEGIN ([A-Z]+ )?PRIVATE KEY-----").
found(File, Line) :-
  key(File, Line, T),
  matchesRegex(T, "(^|[^A-Z0-9])(AKIA|ASIA)[0-9A-Z]{16}([^A-Z0-9]|$)"),
  !matchesRegex(T, "EXAMPLE").
found(File, Line) :- key(File, Line, T), matchesRegex(T, "gh[pousr]_[A-Za-z0-9]{36}|github_pat_[A-Za-z0-9_]{60,}").
found(File, Line) :- key(File, Line, T), matchesRegex(T, "sk-(proj|ant)-[A-Za-z0-9_-]{20,}|xox[abprs]-[0-9A-Za-z-]{10,}").
found(File, Line) :- key(File, Line, T), matchesRegex(T, "[sr]k_live_[0-9A-Za-z]{20,}|AIza[0-9A-Za-z_-]{35}").
found(File, Line)
`,
};

const names = process.argv.slice(2);
// Packs whose frontend doesn't emit \`L:text_line\` (it isn't tree-sitter's): their
// rules read text and comments only.
const noLines = new Set(["rust", "python", "datalog", "spock"]);

for (const [pack, { prefix, rules: wanted }] of Object.entries(packs)) {
  if (names.length && !names.includes(pack)) continue;
  const dir = join("packs", pack, "rules");
  mkdirSync(dir, { recursive: true });
  for (const old of readdirSync(dir).filter((f) => f.startsWith("universal-"))) rmSync(join(dir, old));
  for (const rule of wanted) {
    let source = rules[rule];
    if (noLines.has(pack)) source = source.replace(/^written\(File, Line, T\) :- L:file\(File\), L:text_line.*\n/m, "");
    writeFileSync(join(dir, `universal-${rule}.dl`), source.replaceAll("L:", `${prefix}:`));
  }
  console.log(`${pack}: ${wanted.join(", ")}`);
}
