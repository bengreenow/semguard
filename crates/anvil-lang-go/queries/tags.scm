; Go's declarations and the names it writes, with tags' captures (RFD0016). From
; tree-sitter-go's own tags.scm, with what rules need that it doesn't mark: a method is
; its receiver's (`@receiver`), structs, interfaces, fields and package-level values are
; declared, and a qualified type (`store.Item`) is one name.

(function_declaration
  name: (identifier) @name) @definition.function

(method_declaration
  receiver: (parameter_list
    (parameter_declaration
      type: [
        (type_identifier) @receiver
        (pointer_type (type_identifier) @receiver)
        (generic_type type: (type_identifier) @receiver)
        (pointer_type (generic_type type: (type_identifier) @receiver))
      ]))
  name: (field_identifier) @name) @definition.method

(type_spec
  name: (type_identifier) @name
  type: (struct_type)) @definition.struct

(type_spec
  name: (type_identifier) @name
  type: (interface_type)) @definition.interface

(type_spec
  name: (type_identifier) @name
  type: [
    (type_identifier)
    (qualified_type)
    (generic_type)
    (pointer_type)
    (slice_type)
    (array_type)
    (map_type)
    (channel_type)
    (function_type)
  ]) @definition.type

(type_alias
  name: (type_identifier) @name) @definition.type

(field_declaration
  name: (field_identifier) @name) @definition.field

(method_elem
  name: (field_identifier) @name) @definition.method

(source_file
  (var_declaration
    (var_spec
      name: (identifier) @name) @definition.variable))

(source_file
  (var_declaration
    (var_spec_list
      (var_spec
        name: (identifier) @name) @definition.variable)))

(source_file
  (const_declaration
    (const_spec
      name: (identifier) @name) @definition.constant))

(call_expression
  function: [
    (identifier) @name
    (parenthesized_expression (identifier) @name)
    (selector_expression field: (field_identifier) @name)
    (parenthesized_expression (selector_expression field: (field_identifier) @name))
  ]) @reference.call

(qualified_type) @name @reference.type

(type_identifier) @name @reference.type

; An embedded type: its methods are the struct's.
(field_declaration
  !name
  type: [
    (type_identifier) @name
    (qualified_type) @name
    (pointer_type (type_identifier) @name)
  ]) @reference.implementation
