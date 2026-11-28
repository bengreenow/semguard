; Go's constructs, each a kind of `go:syntax` with its parts in `go:syntax_part`
; (RFD0018): what's written, never a verdict on it. A pattern constrains the tree's
; shape, never its text; the Go pack's rules judge it. Calls are `go:call`'s.

; `package main`: the package a file is of.
(package_clause
  (package_identifier) @package.name) @site.package

; `if err != nil { ... }`: its condition, and its body by its size.
(if_statement
  condition: (_) @if.condition
  consequence: (block) @if.body) @site.if

; `interface{ ... }`: its body by its size.
(interface_type) @site.interface @interface.body

; A type named: `any`, `Store`, but not a package's (`http.Client`).
(type_identifier) @site.type_name @type_name.name
