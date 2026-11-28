; Java's declarations and the names it writes, with tags' captures (RFD0016). From
; tree-sitter-java's own tags.scm, with what rules need that it doesn't mark: enums,
; records, annotation types, constructors, fields and constants are declared, a call on
; a value says what it's called on (`@receiver`), and a class's superclass and interfaces
; are what it inherits.

(class_declaration name: (identifier) @name) @definition.class

(record_declaration name: (identifier) @name) @definition.class

(interface_declaration name: (identifier) @name) @definition.interface

(annotation_type_declaration name: (identifier) @name) @definition.interface

(enum_declaration name: (identifier) @name) @definition.enum

(method_declaration name: (identifier) @name) @definition.method

(annotation_type_element_declaration name: (identifier) @name) @definition.method

(constructor_declaration name: (identifier) @name) @definition.constructor

(compact_constructor_declaration name: (identifier) @name) @definition.constructor

(field_declaration
  declarator: (variable_declarator name: (identifier) @name)) @definition.field

(constant_declaration
  declarator: (variable_declarator name: (identifier) @name)) @definition.constant

(enum_constant name: (identifier) @name) @definition.constant

; `user.save()`, `Prices.total(lines)`: a call on a value, or a class's static.
(method_invocation
  object: (_) @receiver
  name: (identifier) @name) @reference.call

; `save()`: a method of the class it's written in, or one imported statically.
(method_invocation
  !object
  name: (identifier) @name) @reference.call

(superclass
  [
    (type_identifier) @name
    (scoped_type_identifier) @name
    (generic_type [(type_identifier) (scoped_type_identifier)] @name)
  ]) @reference.implementation

(super_interfaces
  (type_list
    [
      (type_identifier) @name
      (scoped_type_identifier) @name
      (generic_type [(type_identifier) (scoped_type_identifier)] @name)
    ])) @reference.implementation

(extends_interfaces
  (type_list
    [
      (type_identifier) @name
      (scoped_type_identifier) @name
      (generic_type [(type_identifier) (scoped_type_identifier)] @name)
    ])) @reference.implementation

(scoped_type_identifier) @name @reference.type

(type_identifier) @name @reference.type
