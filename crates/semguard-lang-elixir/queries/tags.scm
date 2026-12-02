; Elixir's declarations and calls, with tags' captures (RFD0016).

(call
  target: (identifier) @_defmod
  (arguments (alias) @name)
  (#any-of? @_defmod "defmodule" "defprotocol")) @definition.module

(call
  target: (identifier) @_def
  (arguments
    [
      (identifier) @name
      (call target: (identifier) @name)
      (binary_operator
        left: (call target: (identifier) @name)
        operator: "when")
    ])
  (#any-of? @_def "def" "defp" "defdelegate" "defguard" "defguardp" "defmacro" "defmacrop" "defn" "defnp")) @definition.function

; Remote call: `Prices.total(lines)`
(call
  target: (dot
    left: (_) @receiver
    right: (identifier) @name)) @reference.call

; Local call (excluding definition / directive keywords)
(call
  target: (identifier) @name
  (#not-any-of? @name "def" "defp" "defdelegate" "defguard" "defguardp" "defmacro" "defmacrop" "defn" "defnp" "defmodule" "defprotocol" "defimpl" "defstruct" "defexception" "defoverridable" "alias" "case" "cond" "for" "if" "import" "quote" "raise" "receive" "require" "reraise" "super" "throw" "try" "unless" "unquote" "unquote_splicing" "use" "with")) @reference.call

; Pipe into function call
(binary_operator
  operator: "|>"
  right: (identifier) @name) @reference.call

(alias) @name @reference.type
