; Go's constructs, each a kind of `go:syntax` with its parts in `go:syntax_part`
; (RFD0018): what's written, never a verdict on it. A pattern constrains the tree's
; shape, never its text; the Go pack's rules judge it. Calls are `go:call`'s.

; `package main`: the package a file is of.
(package_clause
  (package_identifier) @package.name) @site.package

; `if err != nil { ... }`: its condition, its body by its size, and each comment in it.
(if_statement
  condition: (_) @if.condition
  consequence: (block) @if.body) @site.if

(if_statement
  consequence: (block
    (comment) @if.comment)) @site.if

; `interface{ ... }`: its body by its size, and each comment in it.
(interface_type) @site.interface @interface.body

(interface_type
  (comment) @interface.comment) @site.interface

; A type named: `any`, `Store`, but not a package's (`http.Client`).
(type_identifier) @site.type_name @type_name.name

; Control flow: each statement that holds others, by its kind. An `else if` is an `if`
; written after another's `else`, which is its part.
(if_statement) @site.if

(if_statement
  "else" @if.else
  alternative: (if_statement) @site.if)

(for_statement) @site.for

(expression_switch_statement) @site.switch

(type_switch_statement) @site.type_switch

(select_statement) @site.select
