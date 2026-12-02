; Lua declarations and calls (RFD0016).
(function_declaration
  name: [
    (identifier) @name
    (dot_index_expression field: (identifier) @name)
    (method_index_expression method: (identifier) @name)
  ]) @definition.function
(function_call
  name: (dot_index_expression table: (_) @receiver field: (identifier) @name)) @reference.call
(function_call
  name: (method_index_expression table: (_) @receiver method: (identifier) @name)) @reference.call
(function_call
  name: (identifier) @name) @reference.call
