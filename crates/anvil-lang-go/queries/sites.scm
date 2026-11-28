; The patterns the Go pack's rules name, each a kind of `go:syntax` (RFD0016).

; `package main`: a command, where exiting and printing are its job.
(package_clause
  (package_identifier) @_name
  (#eq? @_name "main")) @site.package_main

; `panic(...)`.
(call_expression
  function: (identifier) @_f
  (#eq? @_f "panic")) @site.panic

; `fmt.Print*`, `print` and `println`.
(call_expression
  function: (selector_expression
    operand: (identifier) @_pkg
    field: (field_identifier) @_f)
  (#eq? @_pkg "fmt")
  (#match? @_f "^Print")) @site.print

(call_expression
  function: (identifier) @_f
  (#match? @_f "^print(ln)?$")) @site.print

; `os.Exit` and `log.Fatal*`.
(call_expression
  function: (selector_expression
    operand: (identifier) @_pkg
    field: (field_identifier) @_f)
  (#eq? @_pkg "os")
  (#eq? @_f "Exit")) @site.exit

(call_expression
  function: (selector_expression
    operand: (identifier) @_pkg
    field: (field_identifier) @_f)
  (#eq? @_pkg "log")
  (#match? @_f "^Fatal")) @site.exit

; `if err != nil {}`: an error checked and dropped.
(if_statement
  condition: (binary_expression
    left: (identifier)
    right: (nil))
  consequence: (block) @_body
  (#match? @_body "^\\{\\s*\\}$")) @site.empty_error_check

; `context.TODO()`.
(call_expression
  function: (selector_expression
    operand: (identifier) @_pkg
    field: (field_identifier) @_f)
  (#eq? @_pkg "context")
  (#eq? @_f "TODO")) @site.context_todo

; `time.Sleep(...)`.
(call_expression
  function: (selector_expression
    operand: (identifier) @_pkg
    field: (field_identifier) @_f)
  (#eq? @_pkg "time")
  (#eq? @_f "Sleep")) @site.sleep

; `interface{}` and `any`.
((interface_type) @site.empty_interface
  (#match? @site.empty_interface "^interface\\s*\\{\\s*\\}$"))

((type_identifier) @site.empty_interface
  (#eq? @site.empty_interface "any"))
