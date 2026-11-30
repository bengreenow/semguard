; Java's constructs, each a kind of `java:syntax` with its parts in `java:syntax_part`
; (RFD0018): what's written, never a verdict on it. A pattern constrains the tree's
; shape, never its text; the Java pack's rules judge it. Calls are `java:call`'s.

; A method: its name, and each of its modifiers (`public`, `static`, its annotations).
(method_declaration
  name: (identifier) @method.name) @site.method

(method_declaration
  (modifiers
    _ @method.modifier)) @site.method

; `catch (IOException | Error e) { ... }`: each type it catches, its variable, its body
; by its size, and each comment in it.
(catch_clause
  (catch_formal_parameter
    (catch_type
      (_) @catch.type)
    name: (identifier) @catch.name)
  body: (block) @catch.body) @site.catch

(catch_clause
  body: (block
    [(line_comment) (block_comment)] @catch.comment)) @site.catch

; `throws Exception, IOException`: each type a method says it throws.
(throws
  (_) @throws.type) @site.throws

; `@Override`, `@SuppressWarnings("all")`: its name, and its arguments as written.
(marker_annotation
  name: (_) @annotation.name) @site.annotation

(annotation
  name: (_) @annotation.name
  arguments: (annotation_argument_list) @annotation.arguments) @site.annotation

; `throw new UnsupportedOperationException("Not implemented")`: the type it makes, and
; each string it's given.
(throw_statement
  (object_creation_expression
    type: (_) @throw.type)) @site.throw

(throw_statement
  (object_creation_expression
    arguments: (argument_list
      (string_literal) @throw.message))) @site.throw

; Control flow: each statement that holds others, by its kind. An `else if` is an `if`
; written after another's `else`, which is its part.
(if_statement) @site.if

(if_statement
  "else" @if.else
  alternative: (if_statement) @site.if)

(for_statement) @site.for

(enhanced_for_statement) @site.enhanced_for

(while_statement) @site.while

(do_statement) @site.do

(switch_expression) @site.switch

(try_statement) @site.try

(try_with_resources_statement) @site.try_with_resources
