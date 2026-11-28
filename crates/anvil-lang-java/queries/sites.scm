; The patterns the Java pack's rules name, each a kind of `java:syntax` (RFD0016).

; `public static void main(String[] args)`: a program, where printing and exiting are
; its job.
(method_declaration
  (modifiers) @_modifiers
  name: (identifier) @_name
  (#eq? @_name "main")
  (#match? @_modifiers "static")) @site.main_method

; `System.out.println(...)`, `System.err.print(...)`.
(method_invocation
  object: (field_access
    object: (identifier) @_system
    field: (identifier) @_stream)
  name: (identifier) @_print
  (#eq? @_system "System")
  (#match? @_stream "^(out|err)$")
  (#match? @_print "^print")) @site.print

; `e.printStackTrace()`.
(method_invocation
  name: (identifier) @_name
  arguments: (argument_list) @_args
  (#eq? @_name "printStackTrace")
  (#eq? @_args "()")) @site.print_stack_trace

; `catch (E e) {}`: an exception caught and dropped, without a word of why, or a
; variable named `ignored` or `expected` that says so (PMD's EmptyCatchBlock allows
; those names too).
(catch_clause
  (catch_formal_parameter
    name: (identifier) @_name)
  body: (block) @_body
  (#match? @_body "^\\{\\s*\\}$")
  (#not-match? @_name "^(ignored|expected)$")) @site.empty_catch

; `catch (Exception e)`, `Throwable`, `RuntimeException`, `Error` and
; `NullPointerException` (PMD's AvoidCatchingGenericException and
; AvoidCatchingThrowable), also among a multi-catch's.
(catch_clause
  (catch_formal_parameter
    (catch_type
      (type_identifier) @_type))
  (#match? @_type "^(Exception|Throwable|RuntimeException|Error|NullPointerException)$")) @site.catch_generic

; `throws Exception`, `throws Throwable`, at the `throws`.
(method_declaration
  (throws (type_identifier) @_type) @site.throws_generic
  (#match? @_type "^(Exception|Throwable)$"))

; `@Override`: a method whose signature, and what it throws, its supertype says.
(method_declaration
  (modifiers
    (marker_annotation
      name: (identifier) @_name) @site.override)
  (#eq? @_name "Override"))

; `System.exit(...)` and `Runtime.getRuntime().halt(...)`.
(method_invocation
  object: (identifier) @_system
  name: (identifier) @_exit
  (#eq? @_system "System")
  (#eq? @_exit "exit")) @site.exit

(method_invocation
  object: (method_invocation
    object: (identifier) @_runtime
    name: (identifier) @_get)
  name: (identifier) @_halt
  (#eq? @_runtime "Runtime")
  (#eq? @_get "getRuntime")
  (#match? @_halt "^(halt|exit)$")) @site.exit

; `Thread.sleep(...)`.
(method_invocation
  object: (identifier) @_thread
  name: (identifier) @_sleep
  (#eq? @_thread "Thread")
  (#eq? @_sleep "sleep")) @site.sleep

; `throw new UnsupportedOperationException("Not implemented")`: a body left to write.
(throw_statement
  (object_creation_expression
    type: (type_identifier) @_type
    arguments: (argument_list (string_literal) @_message))
  (#match? @_type "^(UnsupportedOperationException|RuntimeException|IllegalStateException)$")
  (#match? @_message "(?i)(not (yet )?implemented|todo|implement me)")) @site.placeholder

; `@SuppressWarnings("all")`: every warning, including the next one, silenced.
(annotation
  name: (identifier) @_name
  arguments: (annotation_argument_list
    (string_literal) @_what)
  (#eq? @_name "SuppressWarnings")
  (#eq? @_what "\"all\"")) @site.suppress_all
