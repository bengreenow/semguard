; C#'s constructs, each a kind of `cs:syntax` with its parts in `cs:syntax_part`
; (RFD0018): what's written, never a verdict on it. A pattern constrains the tree's
; shape, never its text; the C# pack's rules judge it. Calls are `cs:call`'s.

; `x!`, `i++`: the expression as written.
(postfix_unary_expression) @site.postfix_unary @postfix_unary.expression

; `#pragma warning disable CS0168`, `#nullable disable`, `#region`, `#if false`.
(preproc_pragma) @site.pragma @pragma.directive

(preproc_nullable) @site.nullable @nullable.directive

(preproc_if
  condition: (_) @preproc_if.condition) @site.preproc_if

; `x == null`, `null != x`: a binary expression with `null` for an operand.
(binary_expression
  left: (_) @null_comparison.subject
  operator: _ @null_comparison.operator
  right: (null_literal)) @site.null_comparison

(binary_expression
  left: (null_literal)
  operator: _ @null_comparison.operator
  right: (_) @null_comparison.subject) @site.null_comparison

; `catch (Exception e) when (...) { ... }`: the type it catches, its variable, its
; filter, and its body by its size.
(catch_clause
  body: (block) @catch.body) @site.catch

(catch_clause
  (catch_declaration
    type: (_) @catch.type)) @site.catch

(catch_clause
  (catch_declaration
    name: (_) @catch.name)) @site.catch

(catch_clause
  (catch_filter_clause) @catch.filter) @site.catch

; `throw e;`: what it throws, if it says.
(throw_statement) @site.throw

(throw_statement
  (_) @throw.expression) @site.throw

; A lambda or a local function: code that runs on its own, later.
(lambda_expression) @site.function

(local_function_statement) @site.function

; `lock (this) { ... }`: what it locks.
(lock_statement
  "("
  _ @lock.expression
  ")") @site.lock

(goto_statement) @site.goto

; `Fetch().Result`: a member read off what a call returns.
(member_access_expression
  expression: (invocation_expression)
  name: (_) @member_of_call.name) @site.member_of_call

; A type named by one name: `dynamic`, `User`, in a declaration, a type's arguments,
; its bases and constraints, a cast.
(_
  type: (identifier) @site.type_name @type_name.name)

(_
  returns: (identifier) @site.type_name @type_name.name)

(type_argument_list
  (identifier) @site.type_name @type_name.name)

(base_list
  (identifier) @site.type_name @type_name.name)

(type_parameter_constraint
  (identifier) @site.type_name @type_name.name)

(as_expression
  right: (identifier) @site.type_name @type_name.name)

(is_expression
  right: (identifier) @site.type_name @type_name.name)

; Control flow: each statement that holds others, by its kind, and a lambda or an
; anonymous method. An `else if` is an `if` written after another's `else`, which is its
; part.
(if_statement) @site.if

(if_statement
  "else" @if.else
  alternative: (if_statement) @site.if)

(for_statement) @site.for

(foreach_statement) @site.foreach

(while_statement) @site.while

(do_statement) @site.do

(switch_statement) @site.switch

(switch_expression) @site.switch_expression

(try_statement) @site.try

(using_statement) @site.using

(lambda_expression) @site.lambda

(anonymous_method_expression) @site.anonymous_method
