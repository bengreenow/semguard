; Zig declarations and calls (RFD0016).
(function_declaration name: (identifier) @name) @definition.function
(variable_declaration (identifier) @name (struct_declaration)) @definition.struct
(variable_declaration (identifier) @name (enum_declaration)) @definition.enum
(variable_declaration (identifier) @name (union_declaration)) @definition.type
(call_expression
  function: (field_expression object: (_) @receiver member: (identifier) @name)) @reference.call
(call_expression
  function: (identifier) @name) @reference.call
