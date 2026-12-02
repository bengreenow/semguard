; ReScript declarations and calls (RFD0016).
(module_binding name: (module_identifier) @name) @definition.module
(type_binding name: (type_identifier) @name) @definition.type
(let_binding pattern: (value_identifier) @name) @definition.function
(external_declaration (value_identifier) @name) @definition.function
(call_expression
  function: (value_identifier_path
    (module_primary_expression) @receiver
    (value_identifier) @name)) @reference.call
(call_expression
  function: (value_identifier) @name) @reference.call
