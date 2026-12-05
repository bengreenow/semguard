/**
 * Curated interactive examples for all 50 languages supported by semguard.
 * Every language maps to its lazy-loaded WASM bundle under `/wasm/<bundle>.wasm.gz`.
 */

export const BUNDLE_FOR_LANG = {
  rust: 'core',
  typescript: 'core',
  python: 'core',
  swift: 'core',
  csharp: 'core',
  spock: 'core',
  datalog: 'core',
  verse: 'core',
  carbon: 'core',
  crystal: 'core',
  pony: 'core',
  wasm: 'core',

  c: 'systems',
  cpp: 'systems',
  go: 'systems',
  java: 'systems',
  kotlin: 'systems',
  zig: 'systems',
  odin: 'systems',
  proto: 'systems',
  toml: 'systems',
  yaml: 'systems',
  json: 'systems',

  asm: 'native',
  d: 'native',
  fortran: 'native',
  objc: 'native',
  make: 'native',

  clojure: 'polyglot',
  dart: 'polyglot',
  fsharp: 'polyglot',
  mojo: 'polyglot',
  perl: 'polyglot',

  gdscript: 'scripting',
  php: 'scripting',
  ruby: 'scripting',
  bash: 'scripting',
  zsh: 'scripting',
  lua: 'scripting',
  julia: 'scripting',
  nix: 'scripting',

  ocaml: 'functional',
  erlang: 'functional',
  elixir: 'functional',
  haskell: 'functional',
  gleam: 'functional',
  rescript: 'functional',
  prolog: 'functional',

  sql: 'sql',
  lean: 'lean',
};

/** @type {Array<{ id: string, name: string, group: string, examples: Array<{ id: string, title: string, blurb: string, files: Record<string, string>, entry: string }> }>} */
export const PLAYGROUND_LANGUAGES = [
  {
    id: 'rust',
    name: 'Rust',
    group: 'Core',
    examples: [
      {
        id: 'order-cancellation',
        title: 'Domain rule: order cancellation',
        blurb: 'The endpoint bypasses the check for shipped orders. Call orders::cancel instead of writing the status directly.',
        entry: 'src/api.rs',
        files: {
          'Cargo.toml': `[package]\nname = "shop"\nversion = "0.1.0"\nedition = "2024"\n`,
          'semguard.toml': `[rules]\npacks = []\n`,
          'src/lib.rs': `pub mod api;\npub mod orders;\npub mod store;\n`,
          'src/store.rs': `#[derive(Clone, Copy, PartialEq, Eq)]\npub enum Status { Open, Shipped, Cancelled }\n\npub fn set_status(current: &mut Status, next: Status) {\n    *current = next;\n}\n`,
          'src/orders.rs': `use crate::store::Status;\n\npub fn cancel(current: &mut Status) {\n    if *current == Status::Open {\n        crate::store::set_status(current, Status::Cancelled);\n    }\n}\n`,
          'src/api.rs': `use crate::store::Status;\n\npub fn cancel_order(current: &mut Status) {\n    crate::store::set_status(current, Status::Cancelled);\n}\n`,
          '.semguard/rules/order-status.dl': `% Only the orders module may call set_status.\n%\n% Call orders::cancel instead: it checks whether the order can still be cancelled.\nref(From, "shop::store::set_status", call, File, Line), !within(From, "shop::orders")\n`,
        },
      },
      {
        id: 'style-guide',
        title: 'From AGENTS.md: environment reads',
        blurb: 'Two modules read PORT. Change checkout to call crate::config::port() and check again.',
        entry: 'src/checkout.rs',
        files: {
          'AGENTS.md': `## Configuration\n\nOnly config calls std::env::var. Other modules use the accessor in config.\n`,
          'Cargo.toml': `[package]\nname = "shop"\nversion = "0.1.0"\nedition = "2024"\n`,
          'semguard.toml': `[rules]\npacks = []\n`,
          'src/lib.rs': `pub mod checkout;\npub mod config;\n`,
          'src/config.rs': `pub fn port() -> Option<String> {\n    std::env::var("PORT").ok()\n}\n`,
          'src/checkout.rs': `pub fn requested_port() -> Option<String> {\n    std::env::var("PORT").ok()\n}\n`,
          '.semguard/rules/env-chokepoint.dl': `% Only config calls std::env::var.\n%\n% AGENTS.md, Configuration: use the accessor in config instead.\nref(From, "std::env::var", _, File, Line), !within(From, "shop::config")\n`,
        },
      },
      {
        id: 'env-and-cycles',
        title: 'Custom rule + module cycle',
        blurb: 'Multi-file Rust crate with an env-chokepoint Datalog rule, an import cycle, and unwrap in library code.',
        entry: 'src/lib.rs',
        files: {
          'semguard.toml': `[rules]\npacks = ["rust", "structure"]\n`,
          'Cargo.toml': `[package]\nname = "shop"\nversion = "0.1.0"\nedition = "2024"\n`,
          'src/lib.rs': `pub mod config;\npub mod orders;\npub mod billing;\n\n// TODO: fix later\npub fn checkout(raw: Option<i64>) -> i64 {\n    let _key = std::env::var("STRIPE_KEY");\n    raw.unwrap()\n}\n`,
          'src/config.rs': `pub fn stripe_key() -> Option<String> {\n    std::env::var("STRIPE_KEY").ok()\n}\n`,
          'src/orders.rs': `pub fn total(cents: i64) -> i64 {\n    crate::billing::apply_tax(cents)\n}\n`,
          'src/billing.rs': `pub fn apply_tax(cents: i64) -> i64 {\n    if cents == 0 { return 0; }\n    crate::orders::total(cents - 1)\n}\n`,
          '.semguard/rules/env-chokepoint.dl': `% Only config reads environment variables.\n%\n% semguard-ignore: reason\n% Reading std::env::var from arbitrary modules makes tests flaky and hides config.\nref(From, To, _, File, Line),\n  startsWith(To, "std::env::"),\n  !startsWith(From, "shop::config::")\n`,
        },
      },
      {
        id: 'anti-slop',
        title: 'Anti-slop & safety checks',
        blurb: 'Catches undocumented unsafe, panics in library code, glob imports, wildcard match arms, and change narration.',
        entry: 'src/lib.rs',
        files: {
          'semguard.toml': `[rules]\npacks = ["rust"]\n`,
          'Cargo.toml': `[package]\nname = "shop"\nversion = "0.1.0"\nedition = "2024"\n`,
          'src/lib.rs': `use std::collections::*;\n\npub enum Status { Open, Paid, Cancelled }\n\n// This used to return a String\npub fn label(s: Status) -> &'static str {\n    match s {\n        Status::Open => "open",\n        _ => "other",\n    }\n}\n\npub fn raw_ptr(p: *const u8) -> u8 {\n    unsafe { *p }\n}\n\npub fn parse(s: &str) -> Result<i64, String> {\n    if s.is_empty() {\n        panic!("empty input");\n    }\n    s.parse().map_err(|e: std::num::ParseIntError| e.to_string())\n}\n`,
        },
      },
      {
        id: 'clean',
        title: 'Clean crate (0 violations)',
        blurb: 'A clean Rust module that passes every rule — try introducing .unwrap() or a comment banner.',
        entry: 'src/lib.rs',
        files: {
          'semguard.toml': `[rules]\npacks = ["rust", "structure"]\n`,
          'Cargo.toml': `[package]\nname = "shop"\nversion = "0.1.0"\nedition = "2024"\n`,
          'src/lib.rs': `#[derive(Debug, Clone, Copy, PartialEq, Eq)]\npub struct Cents(pub i64);\n\n#[derive(Debug, Clone, Copy, PartialEq, Eq)]\npub enum Status {\n    Open,\n    Paid,\n}\n\npub fn label(status: Status) -> &'static str {\n    match status {\n        Status::Open => "open",\n        Status::Paid => "paid",\n    }\n}\n`,
        },
      },
    ],
  },
  {
    id: 'typescript',
    name: 'TypeScript',
    group: 'Core',
    examples: [
      {
        id: 'anti-slop',
        title: 'TypeScript anti-slop',
        blurb: 'Catches explicit any, unsafe as casts, empty catch blocks, console.log, and focused tests.',
        entry: 'src/order.ts',
        files: {
          'semguard.toml': `[rules]\npacks = ["typescript"]\n`,
          'package.json': `{\n  "name": "shop"\n}\n`,
          'src/order.ts': `// ============ ORDERS ============\n// TODO: fix later\nexport function charge(payload: any): number {\n  try {\n    const total = payload.amount as number;\n    console.log("charging", total);\n    return total!;\n  } catch {}\n  return 0;\n}\n`,
          'src/order.test.ts': `declare const it: { only(name: string, fn: () => void): void };\nit.only("charges order", () => {});\n`,
        },
      },
      {
        id: 'cycles-and-layers',
        title: 'Import cycle + custom boundary rule',
        blurb: 'Multi-file TypeScript project catching a module cycle and keeping process.env out of handlers.',
        entry: 'src/handlers/checkout.ts',
        files: {
          'semguard.toml': `[rules]\npacks = ["typescript", "structure"]\n`,
          'package.json': `{\n  "name": "shop"\n}\n`,
          'src/handlers/checkout.ts': `import { recordMetric } from '../metrics';\n\nexport function handleCheckout(amount: number): number {\n  const key = process.env.STRIPE_KEY;\n  recordMetric(amount);\n  return key ? amount : 0;\n}\n`,
          'src/metrics.ts': `import { handleCheckout } from './handlers/checkout';\n\nexport function recordMetric(n: number): number {\n  return n > 0 ? n : handleCheckout(1);\n}\n`,
          '.semguard/rules/handlers-no-env.dl': `% Handlers must read config instead of process.env directly.\nts:expr(E, _, member, env, File, Line),\n  ts:operand(E, 0, Obj),\n  ts:expr(Obj, _, name, process, _, _),\n  matchesRegex(File, "^src/handlers/")\n`,
        },
      },
      {
        id: 'clean',
        title: 'Clean TypeScript (0 violations)',
        blurb: 'Typed, cycle-free TypeScript that passes every check.',
        entry: 'src/pricing.ts',
        files: {
          'semguard.toml': `[rules]\npacks = ["typescript", "structure"]\n`,
          'package.json': `{\n  "name": "shop"\n}\n`,
          'src/pricing.ts': `export interface LineItem {\n  readonly cents: number;\n  readonly qty: number;\n}\n\nexport function subtotal(items: readonly LineItem[]): number {\n  return items.reduce((acc, item) => acc + item.cents * item.qty, 0);\n}\n`,
        },
      },
    ],
  },
  {
    id: 'python',
    name: 'Python',
    group: 'Core',
    examples: [
      {
        id: 'defects',
        title: 'Mutable defaults & silent excepts',
        blurb: 'Catches mutable default args, bare/swallowed excepts, leftover print/breakpoint, and star imports.',
        entry: 'src/orders.py',
        files: {
          'semguard.toml': `[rules]\npacks = ["python"]\n`,
          'pyproject.toml': `[project]\nname = "shop"\n`,
          'src/orders.py': `from math import *\n\n# TODO: fix later\ndef collect(item, bucket=[]):\n    print("debug:", item)\n    try:\n        bucket.append(item)\n    except:\n        pass\n    return bucket\n`,
        },
      },
      {
        id: 'cycle',
        title: 'Cross-module import cycle',
        blurb: 'Catches circular imports across Python modules with structure/no-module-cycles.',
        entry: 'src/billing.py',
        files: {
          'semguard.toml': `[rules]\npacks = ["python", "structure"]\n`,
          'pyproject.toml': `[project]\nname = "shop"\n`,
          'src/__init__.py': ``,
          'src/billing.py': `from . import orders\n\ndef tax(amount: int) -> int:\n    return orders.subtotal(amount) // 10\n`,
          'src/orders.py': `from . import billing\n\ndef subtotal(amount: int) -> int:\n    return amount + billing.tax(amount)\n`,
        },
      },
      {
        id: 'clean',
        title: 'Clean Python (0 violations)',
        blurb: 'Typed Python with explicit error handling and zero warnings.',
        entry: 'src/money.py',
        files: {
          'semguard.toml': `[rules]\npacks = ["python"]\n`,
          'pyproject.toml': `[project]\nname = "shop"\n`,
          'src/money.py': `from dataclasses import dataclass\n\n\n@dataclass(frozen=True)\nclass Money:\n    cents: int\n\n    def add(self, other: "Money") -> "Money":\n        return Money(self.cents + other.cents)\n`,
        },
      },
    ],
  },
  {
    id: 'swift',
    name: 'Swift',
    group: 'Core',
    examples: [
      {
        id: 'safety',
        title: 'Force unwraps & SwiftUI pitfalls',
        blurb: 'Catches force unwrap (!), force try (try!), force cast (as!), @unchecked Sendable, and empty catch.',
        entry: 'Sources/App/Order.swift',
        files: {
          'semguard.toml': `[rules]\npacks = ["swift"]\n`,
          'Package.swift': `// swift-tools-version: 5.9\n`,
          'Sources/App/Order.swift': `// TODO: fix later\nfinal class Cache: @unchecked Sendable {\n    func load(raw: Any, input: String?) -> Int {\n        let text = input!\n        let count = raw as! Int\n        do {\n            let _ = try! parse(text)\n        } catch {}\n        return count\n    }\n    func parse(_ s: String) throws -> Int { s.count }\n}\n`,
        },
      },
      {
        id: 'clean',
        title: 'Clean Swift (0 violations)',
        blurb: 'Safe value-type Swift with zero warnings.',
        entry: 'Sources/App/Money.swift',
        files: {
          'semguard.toml': `[rules]\npacks = ["swift"]\n`,
          'Package.swift': `// swift-tools-version: 5.9\n`,
          'Sources/App/Money.swift': `struct Money: Sendable, Equatable {\n    let cents: Int\n    func adding(_ other: Money) -> Money {\n        Money(cents: cents + other.cents)\n    }\n}\n`,
        },
      },
    ],
  },
  {
    id: 'csharp',
    name: 'C#',
    group: 'Core',
    examples: [
      {
        id: 'async-and-exceptions',
        title: 'async void, .Result & swallowed exceptions',
        blurb: 'Catches async void, sync-over-async (.Result), empty catch, throw ex;, and null-forgiving !.',
        entry: 'OrderService.cs',
        files: {
          'semguard.toml': `[rules]\npacks = ["csharp"]\n`,
          'Shop.csproj': `<Project Sdk="Microsoft.NET.Sdk"></Project>\n`,
          'OrderService.cs': `using System;\nusing System.Threading.Tasks;\n\npublic class OrderService\n{\n    // TODO: fix later\n    public async void Process(Task<string> work)\n    {\n        var data = work.Result;\n        try\n        {\n            if (data == null) return;\n        }\n        catch (Exception ex)\n        {\n            throw ex;\n        }\n    }\n}\n`,
        },
      },
      {
        id: 'clean',
        title: 'Clean C# (0 violations)',
        blurb: 'Async-safe C# using pattern matching `is null`.',
        entry: 'Money.cs',
        files: {
          'semguard.toml': `[rules]\npacks = ["csharp"]\n`,
          'Shop.csproj': `<Project Sdk="Microsoft.NET.Sdk"></Project>\n`,
          'Money.cs': `public sealed record Money(long Cents)\n{\n    public bool IsZero => Cents == 0;\n}\n`,
        },
      },
    ],
  },
  {
    id: 'go',
    name: 'Go',
    group: 'Systems',
    examples: [
      {
        id: 'defects',
        title: 'panic, empty err check & context.TODO',
        blurb: 'Catches panic in library code, swallowed if err != nil {}, fmt.Println, and context.TODO().',
        entry: 'orders/order.go',
        files: {
          'semguard.toml': `[rules]\npacks = ["go"]\n`,
          'go.mod': `module acme/shop\n\ngo 1.23\n`,
          'orders/order.go': `package orders\n\nimport (\n\t"context"\n\t"errors"\n\t"fmt"\n)\n\n// TODO: fix later\nfunc Charge(amount int) int {\n\tctx := context.TODO()\n\tfmt.Println("charging", ctx, amount)\n\tif err := validate(amount); err != nil {\n\t}\n\tif amount < 0 {\n\t\tpanic("negative amount")\n\t}\n\treturn amount\n}\n\nfunc validate(n int) error {\n\tif n == 0 {\n\t\treturn errors.New("zero")\n\t}\n\treturn nil\n}\n`,
        },
      },
      {
        id: 'clean',
        title: 'Clean Go (0 violations)',
        blurb: 'Idiomatic Go returning explicit errors.',
        entry: 'orders/order.go',
        files: {
          'semguard.toml': `[rules]\npacks = ["go"]\n`,
          'go.mod': `module acme/shop\n\ngo 1.23\n`,
          'orders/order.go': `package orders\n\nimport "errors"\n\nvar ErrInvalidAmount = errors.New("amount must be positive")\n\nfunc Charge(amount int) (int, error) {\n\tif amount <= 0 {\n\t\treturn 0, ErrInvalidAmount\n\t}\n\treturn amount, nil\n}\n`,
        },
      },
    ],
  },
  {
    id: 'java',
    name: 'Java',
    group: 'Systems',
    examples: [
      {
        id: 'defects',
        title: 'Empty catch, System.out & @SuppressWarnings("all")',
        blurb: 'Catches empty catch, catching Exception/Throwable, System.out, printStackTrace, and broad suppressions.',
        entry: 'src/main/java/com/acme/OrderService.java',
        files: {
          'semguard.toml': `[rules]\npacks = ["java"]\n`,
          'pom.xml': `<project></project>\n`,
          'src/main/java/com/acme/OrderService.java': `package com.acme;\n\npublic class OrderService {\n    @SuppressWarnings("all")\n    public void charge(int amount) throws Exception {\n        System.out.println("charge=" + amount);\n        try {\n            if (amount < 0) throw new IllegalArgumentException();\n        } catch (Exception e) {\n        }\n    }\n}\n`,
        },
      },
      {
        id: 'clean',
        title: 'Clean Java (0 violations)',
        blurb: 'Clean value class with explicit validation.',
        entry: 'src/main/java/com/acme/Money.java',
        files: {
          'semguard.toml': `[rules]\npacks = ["java"]\n`,
          'pom.xml': `<project></project>\n`,
          'src/main/java/com/acme/Money.java': `package com.acme;\n\npublic record Money(long cents) {\n    public Money add(Money other) {\n        return new Money(this.cents + other.cents);\n    }\n}\n`,
        },
      },
    ],
  },
  {
    id: 'kotlin',
    name: 'Kotlin',
    group: 'Systems',
    examples: [
      {
        id: 'defects',
        title: '!! assertions, empty catch & println',
        blurb: 'Catches not-null assertions (!!), catching Throwable, empty catch, println, and @Suppress("ALL").',
        entry: 'src/main/kotlin/com/acme/OrderService.kt',
        files: {
          'semguard.toml': `[rules]\npacks = ["kotlin"]\n`,
          'build.gradle.kts': `plugins {}\n`,
          'src/main/kotlin/com/acme/OrderService.kt': `package com.acme\n\n@Suppress("ALL")\nfun charge(raw: String?): Int {\n    println("charging")\n    try {\n        return raw!!.toInt()\n    } catch (e: Throwable) {\n    }\n    return 0\n}\n`,
        },
      },
      {
        id: 'clean',
        title: 'Clean Kotlin (0 violations)',
        blurb: 'Null-safe Kotlin without escape hatches.',
        entry: 'src/main/kotlin/com/acme/Money.kt',
        files: {
          'semguard.toml': `[rules]\npacks = ["kotlin"]\n`,
          'build.gradle.kts': `plugins {}\n`,
          'src/main/kotlin/com/acme/Money.kt': `package com.acme\n\ndata class Money(val cents: Long) {\n    operator fun plus(other: Money) = Money(cents + other.cents)\n}\n`,
        },
      },
    ],
  },
  {
    id: 'zig',
    name: 'Zig',
    group: 'Systems',
    examples: [
      {
        id: 'defects',
        title: '@panic, unreachable & std.debug.print',
        blurb: 'Catches @panic, unreachable, std.debug.print in libraries, empty catch {}, and @cImport.',
        entry: 'src/order.zig',
        files: {
          'semguard.toml': `[rules]\npacks = ["zig"]\n`,
          'build.zig': `const std = @import("std");\npub fn build(b: *std.Build) void { _ = b; }\n`,
          'src/order.zig': `const std = @import("std");\nconst c = @cImport({});\n\n// TODO: fix later\npub fn charge(amount: i64) !i64 {\n    std.debug.print("amount={d}\\n", .{amount});\n    _ = maybeFail() catch {};\n    if (amount < 0) @panic("negative");\n    if (amount == 9999) unreachable;\n    return amount;\n}\n\nfn maybeFail() !void { return error.Oops; }\n`,
        },
      },
      {
        id: 'clean',
        title: 'Clean Zig (0 violations)',
        blurb: 'Error-returning Zig with zero warnings.',
        entry: 'src/money.zig',
        files: {
          'semguard.toml': `[rules]\npacks = ["zig"]\n`,
          'build.zig': `const std = @import("std");\npub fn build(b: *std.Build) void { _ = b; }\n`,
          'src/money.zig': `pub const Money = struct {\n    cents: i64,\n    pub fn add(self: Money, other: Money) Money {\n        return .{ .cents = self.cents + other.cents };\n    }\n};\n`,
        },
      },
    ],
  },
  {
    id: 'odin',
    name: 'Odin',
    group: 'Systems',
    examples: [
      {
        id: 'defects',
        title: 'panic, transmute, using & fmt.println',
        blurb: 'Catches panic, transmute, using scope pollution, and fmt.println in library code.',
        entry: 'order.odin',
        files: {
          'semguard.toml': `[rules]\npacks = ["odin"]\n`,
          'order.odin': `package shop\n\nimport "core:fmt"\n\nOrder :: struct { total: int }\n\ncharge :: proc(o: ^Order) -> int {\n    using o\n    fmt.println(total)\n    raw := transmute(u64)total\n    if total < 0 {\n        panic("negative")\n    }\n    return int(raw)\n}\n`,
        },
      },
      {
        id: 'clean',
        title: 'Clean Odin (0 violations)',
        blurb: 'Explicit Odin returning `(int, bool)`.',
        entry: 'money.odin',
        files: {
          'semguard.toml': `[rules]\npacks = ["odin"]\n`,
          'money.odin': `package shop\n\nMoney :: struct { cents: int }\n\nadd :: proc(a, b: Money) -> Money {\n    return Money{cents = a.cents + b.cents}\n}\n`,
        },
      },
    ],
  },
  {
    id: 'php',
    name: 'PHP',
    group: 'Scripting',
    examples: [
      {
        id: 'defects',
        title: 'eval, @ suppression, var_dump & global',
        blurb: 'Catches eval, @ error suppression, empty catch, global, goto, var_dump, and exit in libraries.',
        entry: 'src/OrderService.php',
        files: {
          'semguard.toml': `[rules]\npacks = ["php"]\n`,
          'composer.json': `{"name": "acme/shop"}\n`,
          'src/OrderService.php': `<?php\nnamespace Acme\\Shop;\n\nclass OrderService {\n    public function charge(string $expr): void {\n        global $db;\n        var_dump($expr);\n        $res = @eval($expr);\n        try {\n            if (!$res) exit(1);\n        } catch (\\Throwable $e) {\n        }\n    }\n}\n`,
        },
      },
      {
        id: 'clean',
        title: 'Clean PHP (0 violations)',
        blurb: 'Typed PHP 8.3 class with zero warnings.',
        entry: 'src/Money.php',
        files: {
          'semguard.toml': `[rules]\npacks = ["php"]\n`,
          'composer.json': `{"name": "acme/shop"}\n`,
          'src/Money.php': `<?php\nnamespace Acme\\Shop;\n\nfinal class Money {\n    public function __construct(public readonly int $cents) {}\n    public function add(self $other): self {\n        return new self($this->cents + $other->cents);\n    }\n}\n`,
        },
      },
    ],
  },
  {
    id: 'ruby',
    name: 'Ruby',
    group: 'Scripting',
    examples: [
      {
        id: 'defects',
        title: 'eval, bare rescue, $global & puts',
        blurb: 'Catches eval, bare inline rescue, empty rescue blocks, $globals, and debug output.',
        entry: 'lib/order.rb',
        files: {
          'semguard.toml': `[rules]\npacks = ["ruby"]\n`,
          'Gemfile': `source "https://rubygems.org"\n`,
          'lib/order.rb': `$counter = 0\n\nclass Order\n  def charge(code)\n    puts code\n    eval(code) rescue nil\n    begin\n      $counter += 1\n    rescue StandardError\n    end\n  end\nend\n`,
        },
      },
      {
        id: 'clean',
        title: 'Clean Ruby (0 violations)',
        blurb: 'Idiomatic Ruby class with zero warnings.',
        entry: 'lib/money.rb',
        files: {
          'semguard.toml': `[rules]\npacks = ["ruby"]\n`,
          'Gemfile': `source "https://rubygems.org"\n`,
          'lib/money.rb': `class Money\n  attr_reader :cents\n\n  def initialize(cents)\n    @cents = cents\n  end\n\n  def +(other)\n    Money.new(@cents + other.cents)\n  end\nend\n`,
        },
      },
    ],
  },
  {
    id: 'bash',
    name: 'Bash',
    group: 'Scripting',
    examples: [
      {
        id: 'defects',
        title: 'eval, backticks, unchecked cd & sudo',
        blurb: 'Catches eval, legacy backticks, cd without || exit, hardcoded sudo, and sleep in tests.',
        entry: 'deploy.sh',
        files: {
          'semguard.toml': `[rules]\npacks = ["bash"]\n`,
          'deploy.sh': `#!/usr/bin/env bash\ndeploy() {\n  eval "$CMD"\n  host=\`hostname\`\n  cd /tmp/build\n  sudo rm -rf /tmp/build/cache\n  echo "$host"\n}\n`,
          'tests/deploy_test.sh': `#!/usr/bin/env bash\ntest_wait() {\n  sleep 1\n}\n`,
        },
      },
      {
        id: 'clean',
        title: 'Clean Bash (0 violations)',
        blurb: 'Safe shell script with checked cd and $(...) substitution.',
        entry: 'deploy.sh',
        files: {
          'semguard.toml': `[rules]\npacks = ["bash"]\n`,
          'deploy.sh': `#!/usr/bin/env bash\nset -euo pipefail\ndeploy() {\n  local host\n  host="$(hostname)"\n  cd /tmp/build || exit 1\n  printf '%s\\n' "$host"\n}\n`,
        },
      },
    ],
  },
  {
    id: 'zsh',
    name: 'Zsh',
    group: 'Scripting',
    examples: [
      {
        id: 'defects',
        title: 'Zsh shell hazards',
        blurb: 'Catches eval, legacy backticks, unchecked cd, hardcoded sudo, and sleep in tests.',
        entry: 'deploy.zsh',
        files: {
          'semguard.toml': `[rules]\npacks = ["zsh"]\n`,
          'deploy.zsh': `#!/usr/bin/env zsh\ndeploy() {\n  eval "$CMD"\n  host=\`hostname\`\n  cd /tmp/build\n  sudo rm -rf /tmp/build/cache\n  print -r -- "$host"\n}\n`,
        },
      },
      {
        id: 'clean',
        title: 'Clean Zsh (0 violations)',
        blurb: 'Safe Zsh script with checked directory changes.',
        entry: 'deploy.zsh',
        files: {
          'semguard.toml': `[rules]\npacks = ["zsh"]\n`,
          'deploy.zsh': `#!/usr/bin/env zsh\nset -euo pipefail\ndeploy() {\n  local host="$(hostname)"\n  cd /tmp/build || return 1\n  print -r -- "$host"\n}\n`,
        },
      },
    ],
  },
  {
    id: 'lua',
    name: 'Lua',
    group: 'Scripting',
    examples: [
      {
        id: 'defects',
        title: 'Globals, loadstring, goto & debug.*',
        blurb: 'Catches leaked top-level globals, loadstring, goto, debug.getinfo, and print.',
        entry: 'lib/order.lua',
        files: {
          'semguard.toml': `[rules]\npacks = ["lua"]\n`,
          'lib/order.lua': `leaked_global = 42\n\nlocal function charge(x)\n  print("debug", x)\n  local fn = loadstring("return 1")\n  local info = debug.getinfo(1)\n  goto done\n  ::done::\n  return fn, info\nend\n\nreturn { charge = charge }\n`,
        },
      },
      {
        id: 'clean',
        title: 'Clean Lua (0 violations)',
        blurb: 'Strictly local Lua module with zero globals.',
        entry: 'lib/money.lua',
        files: {
          'semguard.toml': `[rules]\npacks = ["lua"]\n`,
          'lib/money.lua': `local M = {}\n\nfunction M.add(a, b)\n  return a + b\nend\n\nreturn M\n`,
        },
      },
    ],
  },
  {
    id: 'julia',
    name: 'Julia',
    group: 'Scripting',
    examples: [
      {
        id: 'defects',
        title: 'eval, global, @show & empty catch',
        blurb: 'Catches eval, untyped global, println/@show in libraries, and empty catch.',
        entry: 'src/order.jl',
        files: {
          'semguard.toml': `[rules]\npacks = ["julia"]\n`,
          'Project.toml': `name = "Shop"\n`,
          'src/order.jl': `function charge(x)\n    global counter = 1\n    println(x)\n    @show x\n    eval(:(1 + 1))\n    try\n        return x + counter\n    catch\n    end\nend\n`,
        },
      },
      {
        id: 'clean',
        title: 'Clean Julia (0 violations)',
        blurb: 'Type-stable Julia function.',
        entry: 'src/money.jl',
        files: {
          'semguard.toml': `[rules]\npacks = ["julia"]\n`,
          'Project.toml': `name = "Shop"\n`,
          'src/money.jl': `struct Money\n    cents::Int64\nend\n\nadd(a::Money, b::Money) = Money(a.cents + b.cents)\n`,
        },
      },
    ],
  },
  {
    id: 'nix',
    name: 'Nix',
    group: 'Scripting',
    examples: [
      {
        id: 'defects',
        title: 'with, rec { ... }, <nixpkgs> & builtins.trace',
        blurb: 'Catches with scope pollution, rec attrsets, impure <nixpkgs> paths, builtins.trace, and abort.',
        entry: 'default.nix',
        files: {
          'semguard.toml': `[rules]\npacks = ["nix"]\n`,
          'default.nix': `let\n  pkgs = import <nixpkgs> {};\n  dbg = builtins.trace "debug" 1;\n  meta = rec { a = 1; b = a; };\n  bad = abort "boom";\nin\n  with pkgs; [ dbg meta bad ]\n`,
        },
      },
      {
        id: 'clean',
        title: 'Clean Nix (0 violations)',
        blurb: 'Pure Nix expression without `with` or channels.',
        entry: 'default.nix',
        files: {
          'semguard.toml': `[rules]\npacks = ["nix"]\n`,
          'default.nix': `{ pkgs }:\nlet\n  version = "1.0.0";\nin {\n  inherit version;\n  inputs = [ pkgs.hello ];\n}\n`,
        },
      },
    ],
  },
  {
    id: 'ocaml',
    name: 'OCaml',
    group: 'Functional',
    examples: [
      {
        id: 'defects',
        title: 'Obj.magic, failwith, ignore & assert false',
        blurb: 'Catches Obj.magic, failwith, assert false, ignore, and print_endline in libraries.',
        entry: 'lib/order.ml',
        files: {
          'semguard.toml': `[rules]\npacks = ["ocaml"]\n`,
          'dune-project': `(lang dune 3.10)\n`,
          'lib/order.ml': `let charge x =\n  print_endline "charging";\n  ignore (x + 1);\n  let raw : int = Obj.magic x in\n  if raw < 0 then failwith "negative"\n  else if raw = 999 then assert false\n  else raw\n`,
        },
      },
      {
        id: 'clean',
        title: 'Clean OCaml (0 violations)',
        blurb: 'Total OCaml returning `result`.',
        entry: 'lib/money.ml',
        files: {
          'semguard.toml': `[rules]\npacks = ["ocaml"]\n`,
          'dune-project': `(lang dune 3.10)\n`,
          'lib/money.ml': `type t = { cents : int }\n\nlet add a b = { cents = a.cents + b.cents }\n`,
        },
      },
    ],
  },
  {
    id: 'erlang',
    name: 'Erlang',
    group: 'Functional',
    examples: [
      {
        id: 'defects',
        title: 'export_all, list_to_atom & old catch',
        blurb: 'Catches -compile(export_all), list_to_atom atom leaks, legacy catch, and io:format.',
        entry: 'src/order.erl',
        files: {
          'semguard.toml': `[rules]\npacks = ["erlang"]\n`,
          'rebar.config': `{erl_opts, [debug_info]}.\n`,
          'src/order.erl': `-module(order).\n-compile(export_all).\n\ncharge(Name) ->\n    io:format("charging ~p~n", [Name]),\n    Atom = list_to_atom(Name),\n    catch (1 / 0),\n    Atom.\n`,
        },
      },
      {
        id: 'clean',
        title: 'Clean Erlang (0 violations)',
        blurb: 'Explicitly exported Erlang module.',
        entry: 'src/money.erl',
        files: {
          'semguard.toml': `[rules]\npacks = ["erlang"]\n`,
          'rebar.config': `{erl_opts, [debug_info]}.\n`,
          'src/money.erl': `-module(money).\n-export([add/2]).\n\nadd(A, B) -> A + B.\n`,
        },
      },
    ],
  },
  {
    id: 'elixir',
    name: 'Elixir',
    group: 'Functional',
    examples: [
      {
        id: 'defects',
        title: 'IO.inspect, dbg, String.to_atom & Code.eval_string',
        blurb: 'Catches IO.inspect, dbg, String.to_atom atom table exhaustion, and Code.eval_string.',
        entry: 'lib/order.ex',
        files: {
          'semguard.toml': `[rules]\npacks = ["elixir"]\n`,
          'mix.exs': `defmodule Shop.MixProject do end\n`,
          'lib/order.ex': `defmodule Order do\n  def charge(name, expr) do\n    IO.inspect(name)\n    dbg(expr)\n    _ = String.to_atom(name)\n    Code.eval_string(expr)\n  end\nend\n`,
        },
      },
      {
        id: 'clean',
        title: 'Clean Elixir (0 violations)',
        blurb: 'Pure Elixir module with zero warnings.',
        entry: 'lib/money.ex',
        files: {
          'semguard.toml': `[rules]\npacks = ["elixir"]\n`,
          'mix.exs': `defmodule Shop.MixProject do end\n`,
          'lib/money.ex': `defmodule Money do\n  def add(a, b), do: a + b\nend\n`,
        },
      },
    ],
  },
  {
    id: 'haskell',
    name: 'Haskell',
    group: 'Functional',
    examples: [
      {
        id: 'defects',
        title: 'unsafePerformIO, head/tail, undefined & Debug.Trace',
        blurb: 'Catches unsafePerformIO, partial head/tail, undefined, Debug.Trace, and putStrLn in libraries.',
        entry: 'src/Order.hs',
        files: {
          'semguard.toml': `[rules]\npacks = ["haskell"]\n`,
          'cabal.project': `packages: .\n`,
          'src/Order.hs': `module Order where\n\nimport Debug.Trace (trace)\nimport System.IO.Unsafe (unsafePerformIO)\n\nfirstAmount :: [Int] -> Int\nfirstAmount xs = trace "first" (head xs)\n\nplaceholder :: Int\nplaceholder = undefined\n\nsideEffect :: ()\nsideEffect = unsafePerformIO (putStrLn "boom")\n`,
        },
      },
      {
        id: 'clean',
        title: 'Clean Haskell (0 violations)',
        blurb: 'Total Haskell using pattern matching.',
        entry: 'src/Money.hs',
        files: {
          'semguard.toml': `[rules]\npacks = ["haskell"]\n`,
          'cabal.project': `packages: .\n`,
          'src/Money.hs': `module Money (firstAmount) where\n\nfirstAmount :: [Int] -> Maybe Int\nfirstAmount [] = Nothing\nfirstAmount (x : _) = Just x\n`,
        },
      },
    ],
  },
  {
    id: 'gleam',
    name: 'Gleam',
    group: 'Functional',
    examples: [
      {
        id: 'defects',
        title: 'todo, panic, echo, io.debug & let assert',
        blurb: 'Catches todo, panic, echo, io.debug, and unguarded let assert in libraries.',
        entry: 'src/order.gleam',
        files: {
          'semguard.toml': `[rules]\npacks = ["gleam"]\n`,
          'gleam.toml': `name = "shop"\nversion = "0.1.0"\n`,
          'src/order.gleam': `import gleam/io\n\npub fn charge(x: Int) -> Int {\n  let assert Ok(n) = Ok(x)\n  let _ = io.debug(n)\n  echo n\n  case n {\n    0 -> panic as "zero"\n    1 -> todo as "later"\n    _ -> n\n  }\n}\n`,
        },
      },
      {
        id: 'clean',
        title: 'Clean Gleam (0 violations)',
        blurb: 'Total Gleam returning `Result`.',
        entry: 'src/money.gleam',
        files: {
          'semguard.toml': `[rules]\npacks = ["gleam"]\n`,
          'gleam.toml': `name = "shop"\nversion = "0.1.0"\n`,
          'src/money.gleam': `pub fn add(a: Int, b: Int) -> Int {\n  a + b\n}\n`,
        },
      },
    ],
  },
  {
    id: 'rescript',
    name: 'ReScript',
    group: 'Functional',
    examples: [
      {
        id: 'defects',
        title: 'Obj.magic, %raw, Console.log & assert(false)',
        blurb: 'Catches Obj.magic, %raw JS escape hatches, Console.log, assert(false), and raiseError.',
        entry: 'src/Order.res',
        files: {
          'semguard.toml': `[rules]\npacks = ["rescript"]\n`,
          'rescript.json': `{"name": "shop"}\n`,
          'src/Order.res': `let charge = x => {\n  Console.log(x)\n  let n: int = Obj.magic(x)\n  let raw = %raw(\`1 + 1\`)\n  if n < 0 {\n    assert(false)\n  }\n  n + raw\n}\n`,
        },
      },
      {
        id: 'clean',
        title: 'Clean ReScript (0 violations)',
        blurb: 'Type-safe ReScript with zero escape hatches.',
        entry: 'src/Money.res',
        files: {
          'semguard.toml': `[rules]\npacks = ["rescript"]\n`,
          'rescript.json': `{"name": "shop"}\n`,
          'src/Money.res': `let add = (a: int, b: int): int => a + b\n`,
        },
      },
    ],
  },
  {
    id: 'lean',
    name: 'Lean',
    group: 'Verification',
    examples: [
      {
        id: 'proof-holes',
        title: 'sorry, axiom, unsafe & dbg_trace',
        blurb: 'Catches unfinished sorry, unverified axiom, admit tactic, unsafe escape hatches, and dbg_trace.',
        entry: 'Proof.lean',
        files: {
          'semguard.toml': `[rules]\npacks = ["lean"]\n`,
          'Proof.lean': `axiom magic : False\n\ntheorem unfinished (n : Nat) : n + 0 = n := by\n  sorry\n\nunsafe def peek (x : Nat) : Nat :=\n  dbg_trace "x"\n  x\n`,
        },
      },
      {
        id: 'clean',
        title: 'Clean Lean proof (0 violations)',
        blurb: 'Complete proof with zero holes or axioms.',
        entry: 'Proof.lean',
        files: {
          'semguard.toml': `[rules]\npacks = ["lean"]\n`,
          'Proof.lean': `theorem add_zero_right (n : Nat) : n + 0 = n := by\n  rfl\n`,
        },
      },
    ],
  },
  {
    id: 'spock',
    name: 'Spock',
    group: 'Verification',
    examples: [
      {
        id: 'spec-smells',
        title: 'Holes, empty models & trivial invariants',
        blurb: 'Catches `_` placeholder holes, empty `model {}` blocks, and trivially `true` invariants.',
        entry: 'mutex.spock',
        files: {
          'semguard.toml': `[rules]\npacks = ["spock"]\n`,
          'mutex.spock': `struct State {\n    holder: Int,\n}\n\nimpl State {\n    fn ok(self) -> Bool {\n        true\n    }\n\n    fn incomplete(self) -> Int {\n        _\n    }\n}\n\nmodel empty_check {\n}\n`,
        },
      },
      {
        id: 'clean',
        title: 'Clean Spock spec (0 violations)',
        blurb: 'A real mutual-exclusion invariant and model.',
        entry: 'mutex.spock',
        files: {
          'semguard.toml': `[rules]\npacks = ["spock"]\n`,
          'mutex.spock': `struct State {\n    holder: Int,\n}\n\nimpl State {\n    fn init() -> Set<State> {\n        { State { holder: 0 } }\n    }\n\n    action acquire(self) -> State {\n        require self.holder == 0;\n        State { holder: 1 }\n    }\n\n    fn ok(self) -> Bool {\n        self.holder >= 0\n    }\n}\n\nmodel small {\n    init = State::init;\n    next = State::acquire;\n    invariants = [State::ok];\n}\n`,
        },
      },
    ],
  },
  {
    id: 'datalog',
    name: 'Datalog',
    group: 'Logic',
    examples: [
      {
        id: 'stratification',
        title: 'Self-negation & unsafe negation-only rules',
        blurb: 'Catches unstratifiable self-negation, ungrounded negation-only rules, and empty rule bodies.',
        entry: 'graph.dl',
        files: {
          'semguard.toml': `[rules]\npacks = ["datalog"]\n`,
          'graph.dl': `% Graph reachability with stratification bugs.\nempty_head(X) :- .\nunsafe_neg(X) :- !edge(X, _).\nparadox(X) :- edge(X, _), !paradox(X).\n`,
        },
      },
      {
        id: 'clean',
        title: 'Clean Datalog (0 violations)',
        blurb: 'Stratified transitive closure.',
        entry: 'graph.dl',
        files: {
          'semguard.toml': `[rules]\npacks = ["datalog"]\n`,
          'graph.dl': `edge(a, b).\nreach(X, Y) :- edge(X, Y).\nreach(X, Z) :- reach(X, Y), edge(Y, Z).\n`,
        },
      },
    ],
  },
  {
    id: 'prolog',
    name: 'Prolog',
    group: 'Logic',
    examples: [
      {
        id: 'defects',
        title: 'Cuts (!), assertz, write & halt',
        blurb: 'Catches cuts (!), dynamic assert/retract mutation, write debug output, fail, and halt.',
        entry: 'family.pro',
        files: {
          'semguard.toml': `[rules]\npacks = ["prolog"]\n`,
          'family.pro': `parent(alice, bob).\n\nancestor(X, Y) :-\n    write(X),\n    assertz(seen(X)),\n    parent(X, Y),\n    !.\n\nabort_all :- halt.\n`,
        },
      },
      {
        id: 'clean',
        title: 'Clean Prolog (0 violations)',
        blurb: 'Pure declarative Prolog without cuts or side effects.',
        entry: 'family.pro',
        files: {
          'semguard.toml': `[rules]\npacks = ["prolog"]\n`,
          'family.pro': `parent(alice, bob).\nparent(bob, carol).\nancestor(X, Y) :- parent(X, Y).\nancestor(X, Z) :- parent(X, Y), ancestor(Y, Z).\n`,
        },
      },
    ],
  },
  {
    id: 'sql',
    name: 'SQL',
    group: 'Data & Config',
    examples: [
      {
        id: 'hazards',
        title: 'SELECT *, DELETE/UPDATE without WHERE & DROP',
        blurb: 'Catches SELECT *, unguarded DELETE/UPDATE, NATURAL JOIN, TRUNCATE, and DROP TABLE.',
        entry: 'queries.sql',
        files: {
          'semguard.toml': `[rules]\npacks = ["sql"]\n`,
          'queries.sql': `-- TODO: fix later\nSELECT * FROM orders NATURAL JOIN customers;\nDELETE FROM orders;\nUPDATE orders SET status = 'closed';\nTRUNCATE TABLE audit_log;\nDROP TABLE temp_orders;\n`,
        },
      },
      {
        id: 'clean',
        title: 'Clean SQL (0 violations)',
        blurb: 'Explicit columns, explicit JOIN ON, and guarded WHERE.',
        entry: 'queries.sql',
        files: {
          'semguard.toml': `[rules]\npacks = ["sql"]\n`,
          'queries.sql': `SELECT o.id, o.total\nFROM orders o\nINNER JOIN customers c ON c.id = o.customer_id\nWHERE o.status = 'open';\n\nDELETE FROM orders WHERE id = 42;\n`,
        },
      },
    ],
  },
  {
    id: 'proto',
    name: 'Protobuf',
    group: 'Data & Config',
    examples: [
      {
        id: 'defects',
        title: 'proto2, deprecated fields, Any & missing package',
        blurb: 'Catches legacy proto2, [deprecated = true], google.protobuf.Any, and missing package.',
        entry: 'order.proto',
        files: {
          'semguard.toml': `[rules]\npacks = ["proto"]\n`,
          'order.proto': `syntax = "proto2";\n\nmessage Order {\n  optional string id = 1 [deprecated = true];\n  optional google.protobuf.Any payload = 2;\n}\n`,
        },
      },
      {
        id: 'clean',
        title: 'Clean Proto3 (0 violations)',
        blurb: 'Versioned package with strongly typed fields.',
        entry: 'order.proto',
        files: {
          'semguard.toml': `[rules]\npacks = ["proto"]\n`,
          'order.proto': `syntax = "proto3";\npackage acme.orders.v1;\n\nmessage Order {\n  string id = 1;\n  int64 cents = 2;\n}\n`,
        },
      },
    ],
  },
  {
    id: 'toml',
    name: 'TOML',
    group: 'Data & Config',
    examples: [
      {
        id: 'defects',
        title: 'Duplicate tables, "*" versions & http:// URLs',
        blurb: 'Catches duplicate [table] headers, wildcard "*" versions, insecure http:// URLs, and nested inline tables.',
        entry: 'config.toml',
        files: {
          'semguard.toml': `[rules]\npacks = ["toml"]\n`,
          'config.toml': `[service]\nurl = "http://api.example.com"\nversion = "*"\nnested = { inner = { deep = 1 } }\n\n[service]\nretries = 3\n`,
        },
      },
      {
        id: 'clean',
        title: 'Clean TOML (0 violations)',
        blurb: 'Pinned versions and HTTPS endpoints.',
        entry: 'config.toml',
        files: {
          'semguard.toml': `[rules]\npacks = ["toml"]\n`,
          'config.toml': `[service]\nurl = "https://api.example.com"\nversion = "1.4.2"\nretries = 3\n`,
        },
      },
    ],
  },
  {
    id: 'yaml',
    name: 'YAML',
    group: 'Data & Config',
    examples: [
      {
        id: 'defects',
        title: ':latest tags, YAML 1.1 yes/no & http:// URLs',
        blurb: 'Catches floating :latest tags, ambiguous yes/no booleans, empty {} mappings, and insecure http:// URLs.',
        entry: 'deploy.yaml',
        files: {
          'semguard.toml': `[rules]\npacks = ["yaml"]\n`,
          'deploy.yaml': `image: nginx:latest\nendpoint: http://api.example.com\nenabled: yes\nextra: {}\n`,
        },
      },
      {
        id: 'clean',
        title: 'Clean YAML (0 violations)',
        blurb: 'Pinned image digest and explicit booleans.',
        entry: 'deploy.yaml',
        files: {
          'semguard.toml': `[rules]\npacks = ["yaml"]\n`,
          'deploy.yaml': `image: nginx:1.27.3\nendpoint: https://api.example.com\nenabled: true\n`,
        },
      },
    ],
  },
  {
    id: 'json',
    name: 'JSON',
    group: 'Data & Config',
    examples: [
      {
        id: 'defects',
        title: 'Duplicate keys, "*" versions & empty {}',
        blurb: 'Catches duplicate keys in the same object, wildcard "*" versions, http:// URLs, and empty {} objects.',
        entry: 'package.json',
        files: {
          'semguard.toml': `[rules]\npacks = ["json"]\n`,
          'package.json': `{\n  "name": "shop",\n  "url": "http://api.example.com",\n  "version": "*",\n  "version": "1.0.0",\n  "empty": {}\n}\n`,
        },
      },
      {
        id: 'clean',
        title: 'Clean JSON (0 violations)',
        blurb: 'Clean manifest with zero warnings.',
        entry: 'package.json',
        files: {
          'semguard.toml': `[rules]\npacks = ["json"]\n`,
          'package.json': `{\n  "name": "shop",\n  "url": "https://api.example.com",\n  "version": "1.0.0"\n}\n`,
        },
      },
    ],
  },
  {
    id: 'c',
    name: 'C',
    group: 'Systems',
    examples: [
      {
        id: 'defects',
        title: 'Unsafe strcpy, atoi, system & alloca',
        blurb: 'Catches unbounded C string calls, atoi overflow hazards, system() shell calls, alloca, printf in libraries, and goto.',
        entry: 'src/order.c',
        files: {
          'semguard.toml': `[rules]\npacks = ["c"]\n`,
          'src/order.c': `#include <stdio.h>\n#include <stdlib.h>\n#include <string.h>\n\nvoid format_order(char *dst, const char *raw_id) {\n    // TODO: fix later\n    int id = atoi(raw_id);\n    strcpy(dst, raw_id);\n    printf("order %d\\n", id);\n    system("echo done");\n}\n`,
        },
      },
      {
        id: 'clean',
        title: 'Clean C (0 violations)',
        blurb: 'Bounded snprintf and checked strtol with zero warnings.',
        entry: 'src/order.c',
        files: {
          'semguard.toml': `[rules]\npacks = ["c"]\n`,
          'src/order.c': `#include <stdio.h>\n#include <stdlib.h>\n\nint format_order(char *dst, size_t cap, const char *raw_id) {\n    char *end = NULL;\n    long id = strtol(raw_id, &end, 10);\n    if (end == raw_id) {\n        return -1;\n    }\n    return snprintf(dst, cap, "order-%ld", id);\n}\n`,
        },
      },
    ],
  },
  {
    id: 'cpp',
    name: 'C++',
    group: 'Systems',
    examples: [
      {
        id: 'defects',
        title: 'C-style casts, raw new/delete & empty catch',
        blurb: 'Catches using namespace std, C-style casts, raw new/delete, std::cout in libraries, and empty catch blocks.',
        entry: 'src/order.cpp',
        files: {
          'semguard.toml': `[rules]\npacks = ["cpp"]\n`,
          'src/order.cpp': `#include <iostream>\n\nusing namespace std;\n\nint charge(double amount) {\n    // TODO: fix later\n    int cents = (int)amount;\n    int *buf = new int(cents);\n    std::cout << *buf << "\\n";\n    try {\n        return *buf;\n    } catch (...) {\n    }\n    delete buf;\n    return 0;\n}\n`,
        },
      },
      {
        id: 'clean',
        title: 'Clean C++ (0 violations)',
        blurb: 'RAII unique_ptr and static_cast with zero warnings.',
        entry: 'src/order.cpp',
        files: {
          'semguard.toml': `[rules]\npacks = ["cpp"]\n`,
          'src/order.cpp': `#include <memory>\n\nint charge(double amount) {\n    auto cents = std::make_unique<int>(static_cast<int>(amount));\n    return *cents;\n}\n`,
        },
      },
    ],
  },
  {
    id: 'gdscript',
    name: 'GDScript',
    group: 'Game & Scripting',
    examples: [
      {
        id: 'defects',
        title: 'load() in _physics_process, ../ paths & OS.delay_msec',
        blurb: 'Catches frame-stalling load() calls in _physics_process, fragile ../ node paths, OS.delay_msec, breakpoint, print, and pass stubs.',
        entry: 'player.gd',
        files: {
          'semguard.toml': `[rules]\npacks = ["gdscript"]\n`,
          'player.gd': `extends CharacterBody2D\n\nfunc stub_handler() -> void:\n\tpass\n\nfunc _physics_process(delta: float) -> void:\n\t# TODO: fix later\n\tvar tex = load("res://icon.svg")\n\tvar hud = $"../HUD"\n\tprint(tex, hud, delta)\n\tOS.delay_msec(10)\n\tbreakpoint\n`,
        },
      },
      {
        id: 'clean',
        title: 'Clean GDScript (0 violations)',
        blurb: 'Preloaded resources and @export node references with zero warnings.',
        entry: 'player.gd',
        files: {
          'semguard.toml': `[rules]\npacks = ["gdscript"]\n`,
          'player.gd': `extends CharacterBody2D\n\nconst ICON = preload("res://icon.svg")\n\n@export var hud: Node\n\nfunc _physics_process(delta: float) -> void:\n\tposition.x += delta * 120.0\n`,
        },
      },
    ],
  },
  {
    id: 'verse',
    name: 'Verse',
    group: 'Game & Scripting',
    examples: [
      {
        id: 'defects',
        title: 'Err(), detached spawn, Sleep(0.0) & module var',
        blurb: 'Catches Verse runtime aborts (Err), detached spawn tasks, Sleep(0.0) busy-polling, global module var, Print, and empty blocks.',
        entry: 'score_manager.verse',
        files: {
          'semguard.toml': `[rules]\npacks = ["verse"]\n`,
          'score_manager.verse': `using { /Fortnite.com/Devices }\nusing { /Verse.org/Simulation }\n\nvar GlobalScore:int = 0\n\nscore_manager<public> := class(creative_device):\n    Placeholder():void = {}\n\n    OnBegin<override>()<suspends>:void =\n        # TODO: fix later\n        Print("starting")\n        spawn { TickLoop() }\n\n    TickLoop()<suspends>:void =\n        loop:\n            Sleep(0.0)\n            Err("unexpected state")\n`,
        },
      },
      {
        id: 'clean',
        title: 'Clean Verse (0 violations)',
        blurb: 'Structured concurrency with sync and fallible <decides> checks.',
        entry: 'score_manager.verse',
        files: {
          'semguard.toml': `[rules]\npacks = ["verse"]\n`,
          'score_manager.verse': `using { /Fortnite.com/Devices }\nusing { /Verse.org/Simulation }\n\nscore_manager<public> := class(creative_device):\n    var TotalScore:int = 0\n\n    AddPoints<public>(Points:int)<decides><transacts>:int =\n        Points > 0\n        set TotalScore = TotalScore + Points\n        TotalScore\n\n    OnBegin<override>()<suspends>:void =\n        sync:\n            Sleep(1.0)\n            if (AddPoints[10]):\n                Sleep(0.5)\n`,
        },
      },
    ],
  },
  {
    id: 'asm',
    name: 'Assembly',
    group: 'Systems',
    examples: [
      {
        id: 'defects',
        title: 'int3 trap, nop sled, cli & hlt',
        blurb: 'Catches leftover debugger traps (int3/brk), nop instructions, cli/sti, and hlt.',
        entry: 'boot.s',
        files: {
          'semguard.toml': `[rules]\npacks = ["asm"]\n`,
          'boot.s': `.text\n.global start\nstart:\n  ; TODO: fix later\n  nop\n  int3\n  cli\n  hlt\n  ret\n`,
        },
      },
      {
        id: 'clean',
        title: 'Clean Assembly (0 violations)',
        blurb: 'Tight add routine with zero warnings.',
        entry: 'boot.s',
        files: {
          'semguard.toml': `[rules]\npacks = ["asm"]\n`,
          'boot.s': `.text\n.global add_vals\nadd_vals:\n  mov rax, rdi\n  add rax, rsi\n  ret\n`,
        },
      },
    ],
  },
  {
    id: 'carbon',
    name: 'Carbon',
    group: 'Systems',
    examples: [
      {
        id: 'defects',
        title: 'unsafe, global var, Core.Print & empty block',
        blurb: 'Catches unsafe expressions, package-scope mutable var, Core.Print in libraries, and empty {} stubs.',
        entry: 'order.carbon',
        files: {
          'semguard.toml': `[rules]\npacks = ["carbon"]\n`,
          'order.carbon': `package Shop;\n\nvar global_count: i32 = 0;\n\nfn Stub() {}\n\nfn Run() -> i32 {\n  // TODO: fix later\n  Core.Print("debug");\n  let p: i32 = unsafe 1;\n  return p;\n}\n`,
        },
      },
      {
        id: 'clean',
        title: 'Clean Carbon (0 violations)',
        blurb: 'Pure Carbon function with zero warnings.',
        entry: 'order.carbon',
        files: {
          'semguard.toml': `[rules]\npacks = ["carbon"]\n`,
          'order.carbon': `package Shop;\n\nfn Total(price: i32, qty: i32) -> i32 {\n  return price * qty;\n}\n`,
        },
      },
    ],
  },
  {
    id: 'clojure',
    name: 'Clojure',
    group: 'Functional',
    examples: [
      {
        id: 'defects',
        title: 'println, eval, nested def & Thread/sleep',
        blurb: 'Catches debug println, dynamic eval, def nested inside defn, and Thread/sleep.',
        entry: 'core.clj',
        files: {
          'semguard.toml': `[rules]\npacks = ["clojure"]\n`,
          'core.clj': `(ns shop.core)\n\n(defn run [x]\n  ; TODO: fix later\n  (println "debug" x)\n  (eval '(+ 1 2))\n  (def leaked x)\n  (Thread/sleep 10)\n  x)\n`,
        },
      },
      {
        id: 'clean',
        title: 'Clean Clojure (0 violations)',
        blurb: 'Pure functional namespace with zero warnings.',
        entry: 'core.clj',
        files: {
          'semguard.toml': `[rules]\npacks = ["clojure"]\n`,
          'core.clj': `(ns shop.core)\n\n(defn total [price qty]\n  (* price qty))\n`,
        },
      },
    ],
  },
  {
    id: 'crystal',
    name: 'Crystal',
    group: 'Systems',
    examples: [
      {
        id: 'defects',
        title: '.not_nil!, uninitialized, puts & sleep',
        blurb: 'Catches .not_nil! panics, uninitialized buffers, puts debug output, and sleep.',
        entry: 'order.cr',
        files: {
          'semguard.toml': `[rules]\npacks = ["crystal"]\n`,
          'order.cr': `class Order\n  def process(x : Int32?)\n    # TODO: fix later\n    puts "debug"\n    buf = uninitialized StaticArray(UInt8, 16)\n    sleep 1\n    x.not_nil!\n  end\nend\n`,
        },
      },
      {
        id: 'clean',
        title: 'Clean Crystal (0 violations)',
        blurb: 'Nil-safe Crystal method with zero warnings.',
        entry: 'order.cr',
        files: {
          'semguard.toml': `[rules]\npacks = ["crystal"]\n`,
          'order.cr': `class Order\n  def process(x : Int32?) : Int32\n    x || 0\n  end\nend\n`,
        },
      },
    ],
  },
  {
    id: 'd',
    name: 'D',
    group: 'Systems',
    examples: [
      {
        id: 'defects',
        title: 'inline asm, deprecated delete, goto & empty catch',
        blurb: 'Catches inline asm, deprecated delete, goto jumps, and empty catch blocks.',
        entry: 'order.d',
        files: {
          'semguard.toml': `[rules]\npacks = ["d"]\n`,
          'order.d': `module shop.order;\n\nint process(bool flag) {\n    // TODO: fix later\n    int* ptr = new int;\n    delete ptr;\n    asm { nop; }\n    try {\n        if (flag) goto done;\n    } catch (Exception ex) {\n    }\ndone:\n    return 0;\n}\n`,
        },
      },
      {
        id: 'clean',
        title: 'Clean D (0 violations)',
        blurb: 'Safe D module with zero warnings.',
        entry: 'order.d',
        files: {
          'semguard.toml': `[rules]\npacks = ["d"]\n`,
          'order.d': `module shop.order;\n\n@safe pure nothrow int total(int price, int qty) {\n    return price * qty;\n}\n`,
        },
      },
    ],
  },
  {
    id: 'dart',
    name: 'Dart',
    group: 'Core',
    examples: [
      {
        id: 'defects',
        title: 'dynamic type, print, sleep & empty catch',
        blurb: 'Catches dynamic types, print() in libraries, blocking sleep(), and empty catch blocks.',
        entry: 'lib/order.dart',
        files: {
          'semguard.toml': `[rules]\npacks = ["dart"]\n`,
          'lib/order.dart': `int process(dynamic raw) {\n  // TODO: fix later\n  print(raw);\n  sleep(const Duration(seconds: 1));\n  try {\n    return 1;\n  } catch (err) {\n  }\n  return 0;\n}\n`,
        },
      },
      {
        id: 'clean',
        title: 'Clean Dart (0 violations)',
        blurb: 'Sound typed Dart with zero warnings.',
        entry: 'lib/order.dart',
        files: {
          'semguard.toml': `[rules]\npacks = ["dart"]\n`,
          'lib/order.dart': `int total(int price, int qty) => price * qty;\n`,
        },
      },
    ],
  },
  {
    id: 'fsharp',
    name: 'F#',
    group: 'Functional',
    examples: [
      {
        id: 'defects',
        title: 'failwith, printfn, mutable & ignore',
        blurb: 'Catches untyped failwith throws, printfn in libraries, mutable bindings, and silent ignore.',
        entry: 'Order.fs',
        files: {
          'semguard.toml': `[rules]\npacks = ["fsharp"]\n`,
          'Order.fs': `module Shop.Order\n\nlet run x =\n    // TODO: fix later\n    let mutable total = x\n    printfn "%d" total\n    ignore (total + 1)\n    if total < 0 then failwith "negative"\n    total\n`,
        },
      },
      {
        id: 'clean',
        title: 'Clean F# (0 violations)',
        blurb: 'Immutable F# returning Result with zero warnings.',
        entry: 'Order.fs',
        files: {
          'semguard.toml': `[rules]\npacks = ["fsharp"]\n`,
          'Order.fs': `module Shop.Order\n\nlet validate x =\n    if x < 0 then Error "negative" else Ok x\n`,
        },
      },
    ],
  },
  {
    id: 'fortran',
    name: 'Fortran',
    group: 'Systems',
    examples: [
      {
        id: 'defects',
        title: 'COMMON block, GOTO, PRINT & STOP',
        blurb: 'Catches obsolescent COMMON blocks, GOTO jumps, PRINT in modules, and STOP aborts.',
        entry: 'order.f90',
        files: {
          'semguard.toml': `[rules]\npacks = ["fortran"]\n`,
          'order.f90': `module shop_order\n  implicit none\ncontains\n  subroutine compute(flag)\n    logical, intent(in) :: flag\n    integer :: shared_val\n    common /blk/ shared_val\n    ! TODO: fix later\n    print *, shared_val\n    if (flag) goto 10\n10  stop 1\n  end subroutine compute\nend module shop_order\n`,
        },
      },
      {
        id: 'clean',
        title: 'Clean Fortran (0 violations)',
        blurb: 'Modern pure Fortran function with zero warnings.',
        entry: 'order.f90',
        files: {
          'semguard.toml': `[rules]\npacks = ["fortran"]\n`,
          'order.f90': `module shop_order\n  implicit none\ncontains\n  pure integer function total(price, qty)\n    integer, intent(in) :: price, qty\n    total = price * qty\n  end function total\nend module shop_order\n`,
        },
      },
    ],
  },
  {
    id: 'make',
    name: 'Makefile',
    group: 'Data & Config',
    examples: [
      {
        id: 'defects',
        title: '$(shell ...), $(eval ...), sudo & curl | sh',
        blurb: 'Catches parse-time $(shell), dynamic $(eval), sudo in recipes, and curl | sh pipes.',
        entry: 'Makefile',
        files: {
          'semguard.toml': `[rules]\npacks = ["make"]\n`,
          'Makefile': `GIT_SHA := $(shell git rev-parse HEAD)\n$(eval FOO = bar)\n\n.PHONY: install\ninstall:\n\tsudo cp bin/app /usr/local/bin/app\n\tcurl -fsSL https://example.com/install.sh | sh\n`,
        },
      },
      {
        id: 'clean',
        title: 'Clean Makefile (0 violations)',
        blurb: 'Clean build target with zero warnings.',
        entry: 'Makefile',
        files: {
          'semguard.toml': `[rules]\npacks = ["make"]\n`,
          'Makefile': `.PHONY: build\nbuild:\n\tcargo build --release\n`,
        },
      },
    ],
  },
  {
    id: 'mojo',
    name: 'Mojo',
    group: 'Systems',
    examples: [
      {
        id: 'defects',
        title: 'UnsafePointer, bare except, pass stub & print',
        blurb: 'Catches UnsafePointer usage, bare except:, pass placeholder functions, and debug print().',
        entry: 'order.mojo',
        files: {
          'semguard.toml': `[rules]\npacks = ["mojo"]\n`,
          'order.mojo': `fn stub():\n    pass\n\ndef run() -> Int:\n    # TODO: fix later\n    print("debug")\n    var p = UnsafePointer[Int].alloc(1)\n    try:\n        return 1\n    except:\n        return 0\n`,
        },
      },
      {
        id: 'clean',
        title: 'Clean Mojo (0 violations)',
        blurb: 'Safe Mojo function with zero warnings.',
        entry: 'order.mojo',
        files: {
          'semguard.toml': `[rules]\npacks = ["mojo"]\n`,
          'order.mojo': `fn total(price: Int, qty: Int) -> Int:\n    return price * qty\n`,
        },
      },
    ],
  },
  {
    id: 'objc',
    name: 'Objective-C',
    group: 'Systems',
    examples: [
      {
        id: 'defects',
        title: 'NSLog, C-style cast, goto & empty @catch',
        blurb: 'Catches synchronous NSLog, C-style casts, goto jumps, and empty @catch blocks.',
        entry: 'Order.m',
        files: {
          'semguard.toml': `[rules]\npacks = ["objc"]\n`,
          'Order.m': `#import <Foundation/Foundation.h>\n\nint processOrder(double raw) {\n    // TODO: fix later\n    int cents = (int)raw;\n    NSLog(@"cents=%d", cents);\n    @try {\n        if (cents < 0) goto fail;\n    } @catch (NSException *ex) {\n    }\n    return cents;\nfail:\n    return 0;\n}\n`,
        },
      },
      {
        id: 'clean',
        title: 'Clean Objective-C (0 violations)',
        blurb: 'Clean Objective-C function with zero warnings.',
        entry: 'Order.m',
        files: {
          'semguard.toml': `[rules]\npacks = ["objc"]\n`,
          'Order.m': `#import <Foundation/Foundation.h>\n\nNSInteger computeTotal(NSInteger price, NSInteger qty) {\n    return price * qty;\n}\n`,
        },
      },
    ],
  },
  {
    id: 'perl',
    name: 'Perl',
    group: 'Scripting',
    examples: [
      {
        id: 'defects',
        title: 'eval, system, goto & print in module',
        blurb: 'Catches dynamic eval, shell system(), goto jumps, and leftover print in Perl modules.',
        entry: 'lib/Order.pm',
        files: {
          'semguard.toml': `[rules]\npacks = ["perl"]\n`,
          'lib/Order.pm': `package Order;\nuse strict;\nuse warnings;\n\nsub process {\n    # TODO: fix later\n    print "debug\\n";\n    system("echo done");\n    eval { 1 + 1 };\n    goto DONE;\nDONE:\n    return 1;\n}\n1;\n`,
        },
      },
      {
        id: 'clean',
        title: 'Clean Perl (0 violations)',
        blurb: 'Strict Perl module with zero warnings.',
        entry: 'lib/Order.pm',
        files: {
          'semguard.toml': `[rules]\npacks = ["perl"]\n`,
          'lib/Order.pm': `package Order;\nuse strict;\nuse warnings;\n\nsub total {\n    my ($price, $qty) = @_;\n    return $price * $qty;\n}\n1;\n`,
        },
      },
    ],
  },
  {
    id: 'pony',
    name: 'Pony',
    group: 'Systems',
    examples: [
      {
        id: 'defects',
        title: 'C FFI @call, error abort & Debug.out',
        blurb: 'Catches capability-bypassing @ffi calls, bare error aborts, and leftover Debug.out.',
        entry: 'order.pony',
        files: {
          'semguard.toml': `[rules]\npacks = ["pony"]\n`,
          'order.pony': `use "debug"\n\nactor OrderWorker\n  fun process(bad: Bool): U64 ? =>\n    // TODO: fix later\n    Debug.out("processing")\n    @puts[I32]("hi".cstring())\n    if bad then\n      error\n    end\n    0\n`,
        },
      },
      {
        id: 'clean',
        title: 'Clean Pony (0 violations)',
        blurb: 'Capability-safe Pony actor with zero warnings.',
        entry: 'order.pony',
        files: {
          'semguard.toml': `[rules]\npacks = ["pony"]\n`,
          'order.pony': `actor OrderWorker\n  fun total(price: U64, qty: U64): U64 =>\n    price * qty\n`,
        },
      },
    ],
  },
  {
    id: 'wasm',
    name: 'WebAssembly',
    group: 'Systems',
    examples: [
      {
        id: 'defects',
        title: 'unreachable, dead nop, call_indirect & memory.grow',
        blurb: 'Catches trapping unreachable instructions, dead nop, dynamic call_indirect, and unbounded memory.grow.',
        entry: 'order.wat',
        files: {
          'semguard.toml': `[rules]\npacks = ["wasm"]\n`,
          'order.wat': `(module\n  (memory 1)\n  (table 1 funcref)\n  (func $run (param i32) (result i32)\n    ;; TODO: fix later\n    nop\n    (memory.grow (i32.const 1))\n    drop\n    (call_indirect (param i32) (i32.const 0) (i32.const 0))\n    unreachable))\n`,
        },
      },
      {
        id: 'clean',
        title: 'Clean WebAssembly (0 violations)',
        blurb: 'Minimal WAT module with zero warnings.',
        entry: 'order.wat',
        files: {
          'semguard.toml': `[rules]\npacks = ["wasm"]\n`,
          'order.wat': `(module\n  (func $mul (export "mul") (param i32 i32) (result i32)\n    (i32.mul (local.get 0) (local.get 1))))\n`,
        },
      },
    ],
  },
];
