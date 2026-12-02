; OCaml's declarations and the names it writes, with tags' captures (RFD0016).

(module_binding (module_name) @name) @definition.module

(module_type_definition (module_type_name) @name) @definition.interface

(class_binding (class_name) @name) @definition.class

(type_binding
  name: (type_constructor) @name) @definition.type

(field_declaration (field_name) @name) @definition.field

(value_definition
  (let_binding
    pattern: (value_name) @name
    (parameter)) @definition.function)

(value_definition
  (let_binding
    pattern: (value_name) @name
    body: [(fun_expression) (function_expression)]) @definition.function)

(external (value_name) @name) @definition.function

(application_expression
  function: (value_path
    (module_path) @receiver
    (value_name) @name)) @reference.call

(application_expression
  function: (value_path
    (value_name) @name)) @reference.call

(type_constructor_path (type_constructor) @name) @reference.type
