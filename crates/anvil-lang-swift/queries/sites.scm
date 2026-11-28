; Swift's constructs, each a kind of `swift:syntax` with its parts in `swift:syntax_part`
; (RFD0018): what's written, never a verdict on it. A pattern constrains the tree's
; shape, never its text; the Swift pack's rules judge it.

; `x!`: a value unwrapped by force.
(postfix_expression
  operation: (bang)) @site.force_unwrap

; `try`, `try?`, `try!`: its operator as written.
(try_operator) @site.try @try.operator

; `as`, `as?`, `as!`: its operator as written.
(as_operator) @site.cast @cast.operator

; `: String!`: a declared type, as written.
(type_annotation) @site.type_annotation @type_annotation.type

; `catch { ... }`: its statements, if it has any.
(catch_block) @site.catch

(catch_block
  (statements) @catch.statements) @site.catch

; `class C: @unchecked Sendable`: an attribute on a conformance, and the type it's on.
(class_declaration
  (attribute) @site.conformance @conformance.attribute
  .
  (inheritance_specifier) @conformance.type)

; A call, by the name it calls: `Task { ... }`, `.onAppear { ... }`.
(call_expression
  .
  (simple_identifier) @call.name) @site.call

(call_expression
  .
  (navigation_expression
    suffix: (navigation_suffix
      suffix: (simple_identifier) @call.name))) @site.call
